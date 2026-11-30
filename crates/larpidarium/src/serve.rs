//! `larpidarium serve`: a local server that shows the game and lets the browser edit it.
//!
//! The server only listens on 127.0.0.1. Every page is generated from the game folder on each
//! request, so edits made in a text editor show up too: the viewer polls `/api/version` and
//! reloads when the files change. Write requests must carry the `X-Larpidarium` header, which a
//! foreign web page cannot send without a CORS preflight this server never answers, and a
//! `Host` of `localhost` or `127.0.0.1`, which stops DNS rebinding.
//!
//! The print page (`/print.html`) can also make the PDFs (`POST /api/pdf`, the same as
//! `larpidarium pdf`) into `dist/pdf/<game>-<hash>` of the folder `serve` started in, served
//! under `/pdf/`.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;

use larp_model::{Checked, Game, Severity, SourceFile};
use miette::{IntoDiagnostic, Result, WrapErr, miette};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::build::{ASSETS, open_in_browser, read_template};
use crate::check::read_game_dir;
use crate::{ai, drafts, edit, writers};

/// Pages that only `serve` has, because they write files: the writing page.
const SERVE_ASSETS: &[(&str, &str)] = &[
    ("writing.html", include_str!("../../../web/writing.html")),
    ("assets/writing.js", include_str!("../../../web/writing.js")),
];

/// The AI backend found when `serve` started; [`ai::Backend::None`] when it was never set (tests).
static BACKEND: std::sync::OnceLock<ai::Backend> = std::sync::OnceLock::new();

fn backend() -> ai::Backend {
    BACKEND.get().cloned().unwrap_or(ai::Backend::None)
}

/// Held while a request changes files, so two requests never write over each other. Asking a
/// writer holds it only while the answer is saved, not while the AI writes.
static WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// One file as it was before a write from the browser, so the write can be undone.
struct Step {
    /// The game folder.
    dir: PathBuf,
    /// Writes of one gesture share a group (`?group=` on the request) and are undone together.
    group: String,
    path: PathBuf,
    /// `None`: the file did not exist.
    before: Option<String>,
    /// What the write left (`None`: removed); undo refuses when the file no longer holds it.
    after: Option<String>,
}

/// What [`undo`] can take back, newest last, and the group of the request being handled.
struct History {
    steps: Vec<Step>,
    group: String,
    next: u64,
}

/// How many file writes undo remembers.
const UNDO_STEPS: usize = 300;

static HISTORY: std::sync::Mutex<History> = std::sync::Mutex::new(History {
    steps: Vec::new(),
    group: String::new(),
    next: 0,
});

fn history() -> std::sync::MutexGuard<'static, History> {
    HISTORY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Starts the undo group of a write request: the `group` query value, or a new one.
fn begin_group(url: &str) {
    let given = url
        .split_once('?')
        .and_then(|(_, q)| q.split('&').find_map(|kv| kv.strip_prefix("group=")))
        .filter(|g| !g.is_empty() && g.len() <= 64)
        .map(str::to_owned);
    let mut h = history();
    h.next += 1;
    h.group = given.unwrap_or_else(|| format!("auto-{}", h.next));
}

/// Writes `text` to `path` (or removes it, for `None`) and remembers the change for [`undo`]. Only
/// a successful write that changes the file is remembered.
fn change_file(dir: &Path, path: &Path, text: Option<&str>) -> std::io::Result<()> {
    let before = fs::read_to_string(path).ok();
    match text {
        Some(text) => fs::write(path, text)?,
        None => fs::remove_file(path)?,
    }
    if before.as_deref() == text {
        return Ok(());
    }
    let mut h = history();
    let group = h.group.clone();
    h.steps.push(Step {
        dir: dir.to_path_buf(),
        group,
        path: path.to_path_buf(),
        before,
        after: text.map(str::to_owned),
    });
    if h.steps.len() > UNDO_STEPS {
        h.steps.remove(0);
    }
    Ok(())
}

/// Takes back the newest write group of this game: files get their old text, new files go away.
/// It stops, changing nothing, when a file changed since (a draft applied, a text editor), so undo
/// never overwrites newer work.
fn undo(dir: &Path) -> Response {
    let mut h = history();
    // The newest run of steps of this game that share a group.
    let mine: Vec<usize> = (0..h.steps.len())
        .filter(|&i| h.steps[i].dir == dir)
        .collect();
    let Some(&last) = mine.last() else {
        return Response::refused("nothing to undo");
    };
    let group = h.steps[last].group.clone();
    let run: Vec<usize> = mine
        .iter()
        .rev()
        .take_while(|&&i| h.steps[i].group == group)
        .copied()
        .collect();
    for &i in &run {
        let step = &h.steps[i];
        if fs::read_to_string(&step.path).ok() != step.after {
            let file = step
                .path
                .strip_prefix(dir)
                .unwrap_or(&step.path)
                .display()
                .to_string();
            return Response::refused(format!(
                "{file} changed since (a draft or a text editor); undo would overwrite it"
            ));
        }
    }
    // Newest first, so a file written twice ends as it was before the first write.
    for (done, &i) in run.iter().enumerate() {
        let step = &h.steps[i];
        let result = match &step.before {
            Some(text) => fs::write(&step.path, text),
            None => fs::remove_file(&step.path),
        };
        if let Err(e) = result {
            // What was restored is gone from the history; the rest stays for another try.
            let path = step.path.display().to_string();
            for &k in run.iter().take(done) {
                h.steps.remove(k);
            }
            return Response::text(500, format!("cannot undo {path}: {e}"));
        }
    }
    for &i in &run {
        h.steps.remove(i);
    }
    drop(h);
    saved(dir)
}

fn write_lock() -> std::sync::MutexGuard<'static, ()> {
    // A panic while holding the lock leaves nothing half-done that the next writer must avoid.
    WRITE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Where the print page writes PDFs: `dist/pdf/<game folder name>-<hash of its path>` in the
/// folder `serve` was started from, so each game keeps its own files. `run` always sets the base; only tests leave
/// it unset.
static PDF_OUT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Held while PDFs are made, so two clicks never compile into the same folder at once.
static PDF: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn pdf_out(dir: &Path) -> PathBuf {
    // Tests: a folder next to the temporary game.
    PDF_OUT.get().map_or_else(
        || dir.with_extension("pdf-out"),
        |base| {
            let path = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
            let name = path
                .file_name()
                .map_or_else(|| "game".to_owned(), |n| n.to_string_lossy().into_owned());
            base.join(name)
        },
    )
}

/// Largest accepted request body.
const MAX_BODY: u64 = 1 << 20;

/// Largest picture the newspaper editor may upload.
const MAX_IMAGE: u64 = 10 << 20;

/// Runs the `serve` command until interrupted.
pub(crate) fn run(dir: &Path, port: u16, open: bool) -> Result<()> {
    if !dir.join("game.toml").is_file() {
        return Err(miette!("{} has no game.toml", dir.display()));
    }
    let server = tiny_http::Server::http(("127.0.0.1", port))
        .map_err(|e| miette!("cannot listen on 127.0.0.1:{port}: {e}"))?;
    let url = format!("http://localhost:{port}/");
    println!("✔ serving {} at {url}  (Ctrl+C to stop)", dir.display());
    println!(
        "  edits in the browser are written into the TOML files in {}",
        dir.display()
    );
    let backend = ai::detect();
    let _ = BACKEND.set(backend.clone());
    let here = std::env::current_dir()
        .into_diagnostic()
        .wrap_err("cannot find the current folder (for dist/pdf)")?;
    let _ = PDF_OUT.set(here.join("dist/pdf"));
    println!(
        "  PDFs from the print page ({url}print.html) go to {}",
        pdf_out(dir).display()
    );
    match &backend {
        ai::Backend::Claude(p) => println!(
            "  writers ({url}writing) ask Claude through {}",
            p.display()
        ),
        ai::Backend::Api(_) => {
            println!("  writers ({url}writing) ask the Claude API (ANTHROPIC_API_KEY)");
        }
        ai::Backend::None => println!(
            "  writers ({url}writing): copy and paste; install Claude Code or set ANTHROPIC_API_KEY to ask directly"
        ),
    }
    if open {
        open_in_browser(url.as_ref())?;
    }
    // One thread per request: asking an AI writer takes minutes, and the page keeps polling
    // `/api/version` meanwhile.
    for request in server.incoming_requests() {
        let dir = dir.to_path_buf();
        if let Err(e) = std::thread::Builder::new().spawn(move || answer(&dir, request)) {
            eprintln!("  cannot start a thread for a request: {e}");
        }
    }
    Ok(())
}

/// Reads one request, answers it and logs writes.
fn answer(dir: &Path, mut request: tiny_http::Request) {
    let header = |name: &'static str| {
        request
            .headers()
            .iter()
            .find(|h| h.field.equiv(name))
            .map(|h| h.value.as_str().to_owned())
    };
    let foreign = |name: &'static str| header(name).is_some_and(|v| !is_local_url(&v));
    let cross_site = header("Sec-Fetch-Site").is_some_and(|v| v == "cross-site")
        || foreign("Origin")
        || foreign("Referer");
    let host = header("Host");
    let token = header("X-Larpidarium").is_some();
    // Pictures come as raw bytes, and only from our own page are they allowed to be large;
    // everything else is UTF-8 JSON.
    let upload = request.url().starts_with("/api/image");
    let trusted = token && !cross_site && host.as_deref().is_some_and(is_local_host);
    let limit = if upload && trusted {
        MAX_IMAGE
    } else {
        MAX_BODY
    };
    let read = read_body(request.as_reader(), limit).and_then(|bytes| {
        if upload {
            Ok((String::new(), bytes))
        } else {
            String::from_utf8(bytes)
                .map(|text| (text, Vec::new()))
                .map_err(|_| "the request body is not UTF-8".to_owned())
        }
    });
    let (body, data, read) = match read {
        Ok((body, data)) => (body, data, Ok(())),
        Err(e) => (String::new(), Vec::new(), Err(e)),
    };
    let req = Request {
        cross_site,
        method: request.method().as_str().to_owned(),
        url: request.url().to_owned(),
        host,
        token,
        body,
        data,
    };
    let response = if let Err(e) = read {
        Response::text(400, format!("cannot read the request body: {e}"))
    } else {
        handle(dir, &req)
    };
    if req.method == "POST" {
        println!("  {} {} → {}", req.method, req.url, response.status);
    }
    let content_type = tiny_http::Header::from_bytes("Content-Type", response.content_type);
    let no_cache = tiny_http::Header::from_bytes("Cache-Control", "no-store");
    // `.tex` files hold game text; never let a browser guess they are HTML.
    let nosniff = tiny_http::Header::from_bytes("X-Content-Type-Options", "nosniff");
    let mut reply = tiny_http::Response::from_data(response.body).with_status_code(response.status);
    for h in [content_type, no_cache, nosniff].into_iter().flatten() {
        reply.add_header(h);
    }
    if let Err(e) = request.respond(reply) {
        eprintln!("  cannot send a response: {e}");
    }
}

/// Reads at most `limit` bytes; a longer body is refused rather than cut off.
fn read_body(reader: impl Read, limit: u64) -> std::result::Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    reader
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit {
        return Err(format!(
            "the request is larger than {} MB",
            (limit >> 20).max(1)
        ));
    }
    Ok(bytes)
}

/// Whether a `Host` header names this machine (`localhost` or `127.0.0.1`, any port).
fn is_local_host(h: &str) -> bool {
    let name = h.rsplit_once(':').map_or(h, |(name, _)| name);
    name == "localhost" || name == "127.0.0.1"
}

/// One HTTP request, reduced to what the handler needs.
#[derive(Debug, Default)]
pub(crate) struct Request {
    pub(crate) method: String,
    pub(crate) url: String,
    pub(crate) host: Option<String>,
    pub(crate) token: bool,
    /// The browser says the request comes from another site (`Sec-Fetch-Site`, `Origin` or
    /// `Referer`).
    pub(crate) cross_site: bool,
    pub(crate) body: String,
    /// The raw body of a picture upload (`/api/image`); empty otherwise.
    pub(crate) data: Vec<u8>,
}

/// One HTTP response.
#[derive(Debug)]
pub(crate) struct Response {
    pub(crate) status: u16,
    pub(crate) content_type: &'static str,
    pub(crate) body: Vec<u8>,
}

impl Response {
    fn new(status: u16, content_type: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            content_type,
            body: body.into(),
        }
    }

    fn text(status: u16, body: impl Into<String>) -> Self {
        Self::new(status, "text/plain; charset=utf-8", body.into())
    }

    fn json(status: u16, value: &serde_json::Value) -> Self {
        Self::new(status, "application/json", value.to_string())
    }

    fn refused(message: impl std::fmt::Display) -> Self {
        Self::json(
            400,
            &serde_json::json!({ "ok": false, "error": message.to_string() }),
        )
    }
}

/// Answers one request. Pure apart from reading and writing files in `dir`.
pub(crate) fn handle(dir: &Path, req: &Request) -> Response {
    let local = req.host.as_deref().is_some_and(is_local_host);
    if !local {
        return Response::text(403, "only http://localhost is allowed");
    }
    // Other web pages could otherwise include /graph-data.js as a script and read the game.
    if req.cross_site {
        return Response::text(403, "requests from other sites are not allowed");
    }
    let path = req.url.split(['?', '#']).next().unwrap_or("/");
    // Every write but asking a writer (which locks only to save) happens under the write lock.
    let guard = (req.method == "POST" && !matches!(path, "/api/ask" | "/api/prompt" | "/api/pdf"))
        .then(write_lock);
    if guard.is_some() {
        begin_group(&req.url);
    }
    match (req.method.as_str(), path) {
        ("GET", "/" | "/index.html") => asset("index.html"),
        ("GET", "/print.html") => asset("print.html"),
        ("GET", "/guide.html") => asset("guide.html"),
        ("GET", "/writing") => asset("writing.html"),
        ("GET", "/graph-data.js") => graph_data(dir),
        ("GET", "/api/version") => version(dir),
        ("GET", p) if p.starts_with("/api/person/") => {
            person_details(dir, &p["/api/person/".len()..])
        }
        ("GET", p) if p.starts_with("/assets/") => asset(&p[1..]),
        ("GET", p) if p.starts_with("/players/") => sheet(dir, p),
        ("GET", p) if p.starts_with("/organizers/") => organizer_sheet(dir, p),
        ("GET", p) if p.starts_with("/profiles/") => profile_page(dir, p),
        ("GET", "/packing.html") => packing_page(dir, larp_render::Page::Packing),
        ("GET", "/handouts.html") => packing_page(dir, larp_render::Page::Handouts),
        ("GET", "/newspaper.html") => newspaper_page(dir),
        ("GET", p) if p.starts_with("/pdf/") => pdf_file(dir, &p[5..]),
        ("GET", "/api/pdfs") => pdf_list(dir),
        ("GET", p) if p.starts_with("/images/") => image_file(dir, &p[1..]),
        ("GET", "/api/drafts") => draft_list(dir),
        ("GET", "/api/issues") => issue_list(dir),
        ("GET", "/api/writers") => writer_list(dir),
        ("GET", p) if p.starts_with("/api/drafts/") => {
            draft_report(dir, &p["/api/drafts/".len()..])
        }
        ("POST", _) if !req.token => Response::text(403, "missing X-Larpidarium header"),
        ("POST", "/api/node") => write_node(dir, &req.body),
        ("POST", "/api/node/delete") => delete_node(dir, &req.body),
        ("POST", "/api/link") => write_link(dir, &req.body),
        ("POST", "/api/link/forget") => forget_link(dir, &req.body),
        ("POST", "/api/link/arrow") => info_as_link(dir, &req.body),
        ("POST", "/api/undo") => undo(dir),
        ("POST", "/api/thing") => write_thing(dir, &req.body),
        ("POST", "/api/segment") => write_segment(dir, &req.body),
        ("POST", "/api/cycle") => write_cycle(dir, &req.body),
        ("POST", "/api/cycle/delete") => delete_cycle(dir, &req.body, "cycle"),
        ("POST", "/api/cycle/needs") => write_cycle_needs(dir, &req.body),
        ("POST", "/api/cycle-kind") => write_cycle_kind(dir, &req.body),
        ("POST", "/api/cycle-kind/delete") => delete_cycle(dir, &req.body, "kind"),
        ("POST", "/api/person") => write_person(dir, &req.body),
        ("POST", "/api/person/delete") => delete_person(dir, &req.body),
        ("POST", "/api/room") => write_room(dir, &req.body),
        ("POST", "/api/room/delete") => delete_room(dir, &req.body),
        ("POST", "/api/layout") => write_layout(dir, &req.body),
        ("POST", "/api/map") => write_map(dir, &req.body),
        ("POST", "/api/map-preset") => write_preset(dir, &req.body),
        ("POST", "/api/pdf") => make_pdfs(dir, &req.body),
        ("POST", "/api/issue") => write_issue(dir, &req.body),
        ("POST", "/api/issue/delete") => delete_issue(dir, &req.body),
        ("POST", "/api/image") => upload_image(dir, &req.url, &req.data),
        ("POST", "/api/prompt") => writer_prompt(dir, &req.body),
        ("POST", "/api/ask") => ask_writer(dir, &req.body, &backend()),
        ("POST", "/api/drafts") => draft_new(dir, &req.body),
        ("POST", p) if p.starts_with("/api/drafts/") => {
            draft_action(dir, &p["/api/drafts/".len()..], &req.body)
        }
        _ => Response::text(404, "not found"),
    }
}

/// `http://localhost[:port]/…` or `http://127.0.0.1[:port]/…`.
fn is_local_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let host = rest.split(['/', ':']).next().unwrap_or("");
    host == "localhost" || host == "127.0.0.1"
}

fn asset(path: &str) -> Response {
    let Some((_, text)) = ASSETS.iter().chain(SERVE_ASSETS).find(|(p, _)| *p == path) else {
        return Response::text(404, "not found");
    };
    let content_type = match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        _ => "text/plain; charset=utf-8",
    };
    Response::new(200, content_type, *text)
}

fn read(dir: &Path) -> std::result::Result<(Vec<SourceFile>, Checked), Response> {
    let files = read_game_dir(dir).map_err(|e| Response::text(500, format!("{e:?}")))?;
    let checked = crate::check::load_with_images(dir, &files);
    Ok((files, checked))
}

/// The game, or the draft when it has errors.
fn shown(checked: &Checked) -> Option<&Game> {
    checked.game.as_ref().or(checked.draft.as_ref())
}

fn graph_data(dir: &Path) -> Response {
    let (_, checked) = match read(dir) {
        Ok(r) => r,
        Err(response) => return response,
    };
    let script = if let Some(game) = shown(&checked) {
        let graph = larp_graph::build(game, &checked.diagnostics, checked.playthroughs.as_ref());
        match serde_json::to_string(&graph) {
            Ok(json) => format!("window.LARP_GRAPH = {json};\nwindow.LARP_EDIT = true;\n"),
            Err(e) => return Response::text(500, e.to_string()),
        }
    } else {
        let problems: Vec<String> = checked
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| format!("{}: {}", d.file, d.message))
            .collect();
        format!(
            "window.LARP_GRAPH = null;\nwindow.LARP_EDIT = true;\nwindow.LARP_PROBLEMS = {};\n",
            serde_json::Value::from(problems)
        )
    };
    Response::new(200, "text/javascript; charset=utf-8", script)
}

fn version(dir: &Path) -> Response {
    let (files, _) = match read(dir) {
        Ok(r) => r,
        Err(response) => return response,
    };
    let mut hasher = DefaultHasher::new();
    for f in &files {
        f.path.hash(&mut hasher);
        f.text.hash(&mut hasher);
    }
    if let Ok(Some(template)) = read_template(dir) {
        template.hash(&mut hasher);
    }
    Response::json(
        200,
        &serde_json::json!({ "version": format!("{:016x}", hasher.finish()) }),
    )
}

/// What the person form edits but the graph data does not carry: goals, secrets and sheet sections.
fn person_details(dir: &Path, raw: &str) -> Response {
    let Ok(id) = edit::id(raw) else {
        return Response::refused(format!("invalid id `{raw}`"));
    };
    let (_, checked) = match read(dir) {
        Ok(r) => r,
        Err(response) => return response,
    };
    let Some(person) = shown(&checked).and_then(|game| game.people.get(&id)) else {
        return Response::json(
            404,
            &serde_json::json!({ "error": format!("`{id}` not found") }),
        );
    };
    Response::json(
        200,
        &serde_json::json!({
            "goals": person.goals,
            "secrets": person.secrets,
            "sheet": person.sheet,
        }),
    )
}

fn sheet(dir: &Path, path: &str) -> Response {
    let Some(raw) = path
        .strip_prefix("/players/")
        .and_then(|p| p.strip_suffix(".html"))
    else {
        return Response::text(404, "not found");
    };
    let Ok(id) = edit::id(raw) else {
        return Response::text(404, "not found");
    };
    let (_, checked) = match read(dir) {
        Ok(r) => r,
        Err(response) => return response,
    };
    // Sheets are for players: never render them from a draft with errors.
    let Some(raw) = checked.game.as_ref() else {
        return Response::text(
            409,
            "the game has errors; fix them (see Game health on the graph page) to see the sheet",
        );
    };
    // Sheets show texts with `[[links]]` replaced, without graph-only links.
    let shown = larp_model::text::for_sheets(raw);
    let game = &shown;
    let template = match read_template(dir) {
        Ok(t) => t,
        Err(e) => return Response::text(500, format!("{e:?}")),
    };
    let graph = larp_graph::build(raw, &checked.diagnostics, checked.playthroughs.as_ref());
    let destiny = larp_graph::destiny(game, &graph, &id);
    match larp_render::player_sheet_html(game, &id, &destiny, template.as_deref()) {
        Ok(html) => Response::new(200, "text/html; charset=utf-8", html),
        Err(larp_render::RenderError::UnknownPerson(_)) => Response::text(404, "no such person"),
        Err(e) => Response::text(500, e.to_string()),
    }
}

fn organizer_sheet(dir: &Path, path: &str) -> Response {
    let Some(id) = path
        .strip_prefix("/organizers/")
        .and_then(|p| p.strip_suffix(".html"))
        .and_then(|raw| edit::id(raw).ok())
    else {
        return Response::text(404, "not found");
    };
    let (_, checked) = match read(dir) {
        Ok(r) => r,
        Err(response) => return response,
    };
    let Some(raw) = checked.game.as_ref() else {
        return Response::text(
            409,
            "the game has errors; fix them (see Game health on the graph page) to see the sheet",
        );
    };
    // Sheets show texts with `[[links]]` replaced, without graph-only links.
    let shown = larp_model::text::for_sheets(raw);
    let game = &shown;
    if !larp_graph::schedule_owners(game).contains(&&id) {
        return Response::text(404, "no organizer sheet for this id");
    }
    let template = match crate::build::read_named_template(dir, crate::build::ORGANIZER_TEMPLATE) {
        Ok(t) => t,
        Err(e) => return Response::text(500, format!("{e:?}")),
    };
    let schedule = larp_graph::schedule(game, &id);
    match larp_render::organizer_sheet_html(game, &schedule, template.as_deref()) {
        Ok(html) => Response::new(200, "text/html; charset=utf-8", html),
        Err(e) => Response::text(500, e.to_string()),
    }
}

/// A character's profile, rendered from the game as it is on disk now.
fn profile_page(dir: &Path, path: &str) -> Response {
    let Some(id) = path
        .strip_prefix("/profiles/")
        .and_then(|p| p.strip_suffix(".html"))
        .and_then(|raw| edit::id(raw).ok())
    else {
        return Response::text(404, "not found");
    };
    let (_, checked) = match read(dir) {
        Ok(r) => r,
        Err(response) => return response,
    };
    let Some(raw) = checked.game.as_ref() else {
        return Response::text(
            409,
            "the game has errors; fix them (see Game health on the graph page) to see the profile",
        );
    };
    let game = larp_model::text::for_sheets(raw);
    let Some(profile) = larp_graph::profile(&game, &id) else {
        return Response::text(404, "no such person");
    };
    let template = match crate::build::read_named_template(dir, "templates/profile.html.j2") {
        Ok(t) => t,
        Err(e) => return Response::text(500, format!("{e:?}")),
    };
    match larp_render::profile_html(&game, &profile, template.as_deref()) {
        Ok(html) => Response::new(200, "text/html; charset=utf-8", html),
        Err(e) => Response::text(500, e.to_string()),
    }
}

/// The packing list or the handout cards, rendered from the game as it is on disk now.
fn packing_page(dir: &Path, page: larp_render::Page) -> Response {
    let (_, checked) = match read(dir) {
        Ok(r) => r,
        Err(response) => return response,
    };
    let Some(raw) = checked.game.as_ref() else {
        return Response::text(
            409,
            "the game has errors; fix them (see Game health on the graph page) to see this page",
        );
    };
    let game = larp_model::text::for_sheets(raw);
    let name = match page {
        larp_render::Page::Packing => "templates/packing.html.j2",
        larp_render::Page::Handouts => "templates/handouts.html.j2",
    };
    let template = match crate::build::read_named_template(dir, name) {
        Ok(t) => t,
        Err(e) => return Response::text(500, format!("{e:?}")),
    };
    let packing = larp_graph::packing(&game);
    match larp_render::packing_html(&game, &packing, page, template.as_deref()) {
        Ok(html) => Response::new(200, "text/html; charset=utf-8", html),
        Err(e) => Response::text(500, e.to_string()),
    }
}

/// The newspaper, rendered from the game as it is on disk now.
fn newspaper_page(dir: &Path) -> Response {
    let (_, checked) = match read(dir) {
        Ok(r) => r,
        Err(response) => return response,
    };
    // A game with errors shows its draft, so the editor on this page can fix what it broke.
    let Some(raw) = shown(&checked) else {
        return Response::text(409, "the game cannot be read; fix game.toml first");
    };
    let game = larp_model::text::for_sheets(raw);
    let template = match crate::build::read_named_template(dir, "templates/newspaper.html.j2") {
        Ok(t) => t,
        Err(e) => return Response::text(500, format!("{e:?}")),
    };
    match larp_render::newspaper_html(&game, &larp_graph::newspaper(&game), template.as_deref()) {
        Ok(html) => Response::new(200, "text/html; charset=utf-8", html),
        Err(e) => Response::text(500, e.to_string()),
    }
}

// ---------- newspaper editor ----------

/// The issues as written (links not expanded), with what the editor offers to choose from.
fn issue_list(dir: &Path) -> Response {
    let (files, checked) = match read(dir) {
        Ok(r) => r,
        Err(response) => return response,
    };
    let Some(game) = shown(&checked) else {
        return Response::refused("the game cannot be read; fix game.toml first");
    };
    let issues: Vec<serde_json::Value> = game
        .issues()
        .into_iter()
        .map(|(id, i)| {
            let path = format!("newspaper/{id}.toml");
            let version = files
                .iter()
                .find(|f| f.path == path)
                .map(|f| edit::text_version(&f.text))
                .unwrap_or_default();
            serde_json::json!({
                "id": id.as_str(), "version": version, "title": i.title, "header": i.header, "date": i.date,
                "number": i.number,
                "segment": i.segment.as_ref().map(|s| s.get_ref().to_string()).unwrap_or_default(),
                "location": i.location, "slogan": i.slogan, "price": i.price,
                "articles": i.articles.iter().map(|a| serde_json::json!({
                    "headline": a.headline, "text": a.text, "kind": a.kind, "author": a.author,
                    "lead": a.lead, "image": a.image.clone().unwrap_or_default(), "caption": a.caption,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let segments: Vec<serde_json::Value> = game
        .segments
        .iter()
        .map(|s| serde_json::json!({ "id": s.id.get_ref().as_str(), "name": s.name }))
        .collect();
    let language = match game.meta.language {
        larp_model::model::Language::Cs => "cs",
        larp_model::model::Language::En => "en",
    };
    Response::json(
        200,
        &serde_json::json!({
            "ok": true, "language": language, "issues": issues, "segments": segments,
            "images": crate::check::images(dir),
        }),
    )
}

fn write_issue(dir: &Path, raw: &str) -> Response {
    let e: edit::IssueEdit = match body(raw) {
        Ok(e) => e,
        Err(response) => return response,
    };
    let Ok(id) = edit::id(&e.id) else {
        return Response::refused(format!("invalid id `{}`", e.id));
    };
    let file = dir.join("newspaper").join(format!("{id}.toml"));
    update(dir, &file, |text| edit::issue(text, &e))
}

fn delete_issue(dir: &Path, raw: &str) -> Response {
    let d: Delete = match body(raw) {
        Ok(d) => d,
        Err(response) => return response,
    };
    let Ok(id) = edit::id(&d.id) else {
        return Response::refused(format!("invalid id `{}`", d.id));
    };
    let file = dir.join("newspaper").join(format!("{id}.toml"));
    if let Err(e) = change_file(dir, &file, None) {
        return Response::refused(format!("cannot delete {}: {e}", file.display()));
    }
    saved(dir)
}

/// Saves an uploaded picture as `images/<name>` (`?name=` in the URL). A name already taken
/// gets `-2`, `-3`, … so no picture is overwritten. Answers with the path to use.
fn upload_image(dir: &Path, url: &str, data: &[u8]) -> Response {
    let name = url
        .split_once("?name=")
        .map(|(_, n)| n.split('&').next().unwrap_or_default())
        .unwrap_or_default();
    let path = format!("images/{name}");
    if !larp_model::model::is_image_path(&path) {
        return Response::refused(
            "a picture name is lowercase letters, digits and `-`, ending in .png, .jpg or .jpeg",
        );
    }
    // The signature and the first chunk, so a cut-off file is not taken for a picture
    // (tectonic would fail on it and with it the whole newspaper PDF).
    let png =
        data.starts_with(b"\x89PNG\r\n\x1a\n") && data.get(12..16) == Some(b"IHDR".as_slice());
    let jpeg = data.starts_with(&[0xFF, 0xD8, 0xFF]) && data.len() >= 128;
    // `is_image_path` allows only lowercase extensions.
    let named_png = Path::new(&path).extension().is_some_and(|e| e == "png");
    if !(png && named_png || jpeg && !named_png) {
        return Response::refused("the file is not a PNG or JPEG picture matching its name");
    }
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return Response::refused("the picture name has no extension");
    };
    let folder = dir.join("images");
    if let Err(e) = fs::create_dir_all(&folder) {
        return Response::text(500, format!("cannot create {}: {e}", folder.display()));
    }
    for n in 1..1000 {
        let file = if n == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem}-{n}.{ext}")
        };
        let target = folder.join(&file);
        // `create_new` so two uploads of the same name never overwrite each other.
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(mut f) => {
                use std::io::Write as _;
                if let Err(e) = f.write_all(data) {
                    let _ = fs::remove_file(&target);
                    return Response::text(500, format!("cannot write {}: {e}", target.display()));
                }
                return Response::json(
                    200,
                    &serde_json::json!({ "ok": true, "path": format!("images/{file}") }),
                );
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => {
                return Response::text(500, format!("cannot write {}: {e}", target.display()));
            }
        }
    }
    Response::refused("too many pictures with this name")
}

// ---------- print ----------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PdfBody {
    /// Only write the `.tex` files (no tectonic).
    #[serde(default)]
    tex_only: bool,
}

/// Runs what `larpidarium pdf` runs and lists the files, as paths under `/pdf/`.
fn make_pdfs(dir: &Path, raw: &str) -> Response {
    let b: PdfBody = match body(raw) {
        Ok(b) => b,
        Err(response) => return response,
    };
    let _held = PDF
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let out = pdf_out(dir);
    match crate::pdf::generate(dir, &out, b.tex_only, &|line| println!("{line}")) {
        Ok(report) => {
            let files: Vec<String> = report
                .files
                .iter()
                .filter_map(|f| f.strip_prefix(&out).ok())
                .map(|f| f.to_string_lossy().replace('\\', "/"))
                .collect();
            println!(
                "  ✔ print page: {} file(s) in {}",
                files.len(),
                out.display()
            );
            Response::json(
                200,
                &serde_json::json!({
                    "ok": true, "out": out.display().to_string(), "files": files, "notes": report.notes,
                }),
            )
        }
        Err(e) => Response::refused(format!("{e:?}")),
    }
}

/// Seconds since 1970 when `path` was last changed.
fn modified(path: &Path) -> Option<u64> {
    let time = fs::metadata(path).ok()?.modified().ok()?;
    Some(time.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs())
}

/// Game files every sheet is made from: a change in them outdates every file.
const SHARED: [&str; 8] = [
    "game.toml",
    "segments.toml",
    "rooms.toml",
    "rules.toml",
    "factions.toml",
    "cycles.toml",
    "counters.toml",
    "blocks.toml",
];

/// Whether `text` names `id` as a TOML string.
fn names(text: &str, id: &str) -> bool {
    text.contains(&format!("\"{id}\"")) || text.contains(&format!("'{id}'"))
}

/// Whether a printed file is made from something that changed between `then` (the sources of
/// the run, see [`crate::pdf::snapshot`]) and `now`. A document with everything (`_…`) depends on
/// every file. A sheet of one person, place or faction (`<id>.pdf`, `organizers/<id>.pdf`)
/// depends on the shared files and LaTeX templates, its own file, files that name it (then or
/// now: removing it from an action counts) and files its own file names (a relation shows the
/// other person's name).
fn outdated(
    then: &std::collections::BTreeMap<String, String>,
    now: &std::collections::BTreeMap<String, String>,
    rel: &str,
) -> bool {
    let id = Path::new(rel)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    let stem = |p: &str| {
        Path::new(p)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    let mine: Vec<&String> = then
        .iter()
        .chain(now)
        .filter(|(p, _)| stem(p) == id && p.contains('/'))
        .map(|(_, text)| text)
        .collect();
    then.keys()
        .chain(now.keys())
        .filter(|p| then.get(*p) != now.get(*p))
        .any(|p| {
            id.starts_with('_')
                || SHARED.contains(&p.as_str())
                || p.starts_with("templates/")
                || stem(p) == id
                || [then.get(p), now.get(p)]
                    .into_iter()
                    .flatten()
                    .any(|t| names(t, &id))
                || (p.contains('/') && mine.iter().any(|t| names(t, &stem(p))))
        })
}

/// The `.pdf` and `.tex` files made earlier for this game (a `.tex` only without a newer `.pdf`),
/// with when, and whether they still fit: `current` is false when the game changed since; a file
/// is `stale` when something it is made from changed after it (see [`outdated`]) or it is left
/// over from an earlier run. Files of another game in the same folder are not listed
/// (`other_game`).
fn pdf_list(dir: &Path) -> Response {
    let out = pdf_out(dir);
    let stamp = crate::pdf::Stamp::read(&out);
    let other_game = stamp
        .as_ref()
        .is_some_and(|s| s.game != crate::pdf::game_path(dir));
    let current = match (&stamp, crate::pdf::game_version(dir)) {
        (Some(s), Ok(now)) => !other_game && s.version == now,
        _ => false,
    };
    let since = stamp.as_ref().map(|s| s.started);
    let then: Option<std::collections::BTreeMap<String, String>> =
        fs::read_to_string(out.join(crate::pdf::SOURCES))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok());
    let now = crate::pdf::snapshot(dir);
    let mut files = Vec::new();
    for sub in ["", "organizers"].iter().filter(|_| !other_game) {
        let Ok(entries) = fs::read_dir(out.join(sub)) else {
            continue;
        };
        for path in entries.filter_map(|e| Some(e.ok()?.path())) {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let pdf = path.extension().is_some_and(|e| e == "pdf");
            // A `.tex` shows unless a `.pdf` made from it (as new or newer) is there.
            let tex_alone = path.extension().is_some_and(|e| e == "tex")
                && modified(&path.with_extension("pdf")) < modified(&path);
            if !path.is_file() || !(pdf || tex_alone) || name.starts_with('.') {
                continue;
            }
            let made = modified(&path).unwrap_or_default();
            let rel = if sub.is_empty() {
                name
            } else {
                format!("{sub}/{name}")
            };
            // Without the run's sources (an older larpidarium) only the whole game can tell.
            let changed = then
                .as_ref()
                .map_or(!current, |then| outdated(then, &now, &rel));
            let stale = since.is_none_or(|s| made < s) || changed;
            files.push(serde_json::json!({ "path": rel, "made": made, "stale": stale }));
        }
    }
    files.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    // Files made before stamps existed: as old as the newest of them.
    let made = since.or_else(|| files.iter().filter_map(|f| f["made"].as_u64()).max());
    Response::json(
        200,
        &serde_json::json!({
            "out": out.display().to_string(), "made": made, "current": current,
            "other_game": other_game, "files": files,
        }),
    )
}

/// A picture from the game's `images/` folder (`rel` is `images/<name>`).
fn image_file(dir: &Path, rel: &str) -> Response {
    if !larp_model::model::is_image_path(rel) {
        return Response::text(404, "not found");
    }
    let kind = if Path::new(rel).extension().is_some_and(|e| e == "png") {
        "image/png"
    } else {
        "image/jpeg"
    };
    match fs::read(dir.join(rel)) {
        Ok(bytes) => Response::new(200, kind, bytes),
        Err(_) => Response::text(404, "not found"),
    }
}

/// A `.pdf` or `.tex` file the print page made (`rel` is relative to the PDF folder).
fn pdf_file(dir: &Path, rel: &str) -> Response {
    let parts: Vec<&str> = rel.split('/').collect();
    let plain = parts.iter().all(|p| {
        !p.is_empty()
            && !p.starts_with('.')
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    });
    let kind = match Path::new(rel).extension().and_then(|e| e.to_str()) {
        Some("pdf") => "application/pdf",
        Some("tex") => "text/plain; charset=utf-8",
        _ => return Response::text(404, "not found"),
    };
    if !plain || parts.len() > 2 {
        return Response::text(404, "not found");
    }
    match fs::read(pdf_out(dir).join(rel)) {
        Ok(bytes) => Response::new(200, kind, bytes),
        Err(_) => Response::text(404, "not found; make the PDFs on the print page first"),
    }
}

// ---------- writing ----------

fn body<T: DeserializeOwned>(raw: &str) -> std::result::Result<T, Response> {
    serde_json::from_str(raw).map_err(|e| Response::refused(format!("bad request: {e}")))
}

fn current(path: &Path) -> std::result::Result<Option<String>, Response> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Response::text(
            500,
            format!("cannot read {}: {e}", path.display()),
        )),
    }
}

fn save(dir: &Path, path: &Path, text: &str) -> Response {
    if let Some(parent) = path.parent()
        && let Err(e) = fs::create_dir_all(parent)
    {
        return Response::text(500, format!("cannot create {}: {e}", parent.display()));
    }
    if let Err(e) = change_file(dir, path, Some(text)) {
        return Response::text(500, format!("cannot write {}: {e}", path.display()));
    }
    saved(dir)
}

/// Success response with the game's state after the change.
fn saved(dir: &Path) -> Response {
    match read(dir) {
        Ok((_, checked)) => Response::json(
            200,
            &serde_json::json!({
                "ok": true,
                "errors": checked.count(Severity::Error),
                "warnings": checked.count(Severity::Warning),
            }),
        ),
        Err(response) => response,
    }
}

/// Runs `change` on the current text of `file` and writes the result.
fn update(
    dir: &Path,
    file: &Path,
    change: impl FnOnce(Option<&str>) -> std::result::Result<String, edit::EditError>,
) -> Response {
    let before = match current(file) {
        Ok(text) => text,
        Err(response) => return response,
    };
    match change(before.as_deref()) {
        Ok(text) => save(dir, file, &text),
        Err(e) => Response::refused(e),
    }
}

fn write_node(dir: &Path, raw: &str) -> Response {
    let e: edit::NodeEdit = match body(raw) {
        Ok(e) => e,
        Err(response) => return response,
    };
    let Ok(id) = edit::id(&e.id) else {
        return Response::refused(format!("invalid id `{}`", e.id));
    };
    let file = dir.join("actions").join(format!("{id}.toml"));
    update(dir, &file, |text| edit::node(text, &e))
}

/// Adds a thing to `gives` or `needs` of a node or one of its options (a link drawn in the graph).
fn write_link(dir: &Path, raw: &str) -> Response {
    let e: edit::LinkEdit = match body(raw) {
        Ok(e) => e,
        Err(response) => return response,
    };
    let Ok(id) = edit::id(&e.node) else {
        return Response::refused(format!("invalid id `{}`", e.node));
    };
    let file = dir.join("actions").join(format!("{id}.toml"));
    update(dir, &file, |text| edit::link(text, &e))
}

#[derive(Deserialize)]
struct Delete {
    id: String,
}

fn delete_node(dir: &Path, raw: &str) -> Response {
    let d: Delete = match body(raw) {
        Ok(d) => d,
        Err(response) => return response,
    };
    let Ok(id) = edit::id(&d.id) else {
        return Response::refused(format!("invalid id `{}`", d.id));
    };
    let file = dir.join("actions").join(format!("{id}.toml"));
    if let Err(e) = change_file(dir, &file, None) {
        return Response::refused(format!("cannot delete {}: {e}", file.display()));
    }
    let layout = dir.join("layout.toml");
    match current(&layout) {
        Ok(Some(text)) => match edit::layout_without(&text, &id) {
            Ok(new) => {
                let r = save(dir, &layout, &new);
                if r.status == 200 {
                    r
                } else {
                    Response::text(
                        r.status,
                        format!("`{id}` was deleted, but layout.toml was not updated"),
                    )
                }
            }
            // The node is gone; a broken layout.toml is reported by the next check.
            Err(_) => saved(dir),
        },
        Ok(None) => saved(dir),
        Err(response) => response,
    }
}

fn write_thing(dir: &Path, raw: &str) -> Response {
    let e: edit::ThingEdit = match body(raw) {
        Ok(e) => e,
        Err(response) => return response,
    };
    update(dir, &dir.join(e.kind.file()), |text| edit::thing(text, &e))
}

fn write_person(dir: &Path, raw: &str) -> Response {
    let e: edit::PersonEdit = match body(raw) {
        Ok(e) => e,
        Err(response) => return response,
    };
    let Ok(id) = edit::id(&e.id) else {
        return Response::refused(format!("invalid id `{}`", e.id));
    };
    let file = dir.join("people").join(format!("{id}.toml"));
    update(dir, &file, |text| edit::person(text, &e))
}

/// Adds or changes a place in `rooms.toml`.
fn write_room(dir: &Path, raw: &str) -> Response {
    let e: edit::RoomEdit = match body(raw) {
        Ok(e) => e,
        Err(response) => return response,
    };
    update(dir, &dir.join("rooms.toml"), |text| edit::room(text, &e))
}

/// What in the game still uses the place `id`: actions (owners, where they happen), items and info
/// (owners, location) and
/// people standing in it. Subplaces are checked by [`edit::room_without`].
fn room_users(dir: &Path, id: &larp_model::Id) -> Vec<String> {
    // A game with errors still counts: deleting must not break it further.
    let Some(game) = read_game_dir(dir).ok().and_then(|f| {
        let checked = larp_model::load(&f);
        checked.game.or(checked.draft)
    }) else {
        return Vec::new();
    };
    let is = |r: &larp_model::model::Ref| r.get_ref() == id;
    let nodes = game
        .nodes
        .values()
        .filter(|n| n.owners().iter().any(is) || n.room().is_some_and(is))
        .map(|n| n.title().to_owned());
    let things = (game.items.iter().chain(&game.info))
        .filter(|t| t.owners.iter().any(is) || t.location.as_ref().is_some_and(is))
        .map(|t| t.name.clone());
    let people = game
        .people
        .values()
        .filter(|p| p.room.as_ref().is_some_and(is))
        .map(|p| p.name.clone());
    nodes.chain(things).chain(people).collect()
}

/// Deletes a place from `rooms.toml`, unless something still uses it.
fn delete_room(dir: &Path, raw: &str) -> Response {
    let d: Delete = match body(raw) {
        Ok(d) => d,
        Err(response) => return response,
    };
    let Ok(id) = edit::id(&d.id) else {
        return Response::refused(format!("invalid id `{}`", d.id));
    };
    let users = room_users(dir, &id);
    if !users.is_empty() {
        return Response::refused(format!(
            "the place is still used by “{}”",
            users.join("”, “")
        ));
    }
    update(dir, &dir.join("rooms.toml"), |text| {
        edit::room_without(text.unwrap_or_default(), &id)
    })
}

/// What starts a cycle, from the browser: `{cycle, thing, remove}`.
#[derive(Deserialize)]
struct CycleNeeds {
    cycle: String,
    thing: String,
    #[serde(default)]
    remove: bool,
}

/// Adds a thing to (or takes it from) what starts a cycle.
fn write_cycle_needs(dir: &Path, raw: &str) -> Response {
    let n: CycleNeeds = match body(raw) {
        Ok(n) => n,
        Err(response) => return response,
    };
    let (Ok(cycle), Ok(thing)) = (edit::id(&n.cycle), edit::id(&n.thing)) else {
        return Response::refused("invalid id");
    };
    update(dir, &dir.join("cycles.toml"), |text| {
        edit::cycle_needs(text.unwrap_or_default(), &cycle, &thing, n.remove)
    })
}

/// Makes an info only a connection (`link = true`).
fn info_as_link(dir: &Path, raw: &str) -> Response {
    let d: Delete = match body(raw) {
        Ok(d) => d,
        Err(response) => return response,
    };
    let Ok(id) = edit::id(&d.id) else {
        return Response::refused(format!("invalid id `{}`", d.id));
    };
    update(dir, &dir.join("info.toml"), |text| {
        edit::info_as_link(text.unwrap_or_default(), &id)
    })
}

/// Deletes a connection (`link = true` info) that no action uses any more.
fn forget_link(dir: &Path, raw: &str) -> Response {
    let d: Delete = match body(raw) {
        Ok(d) => d,
        Err(response) => return response,
    };
    let Ok(id) = edit::id(&d.id) else {
        return Response::refused(format!("invalid id `{}`", d.id));
    };
    let used = read_game_dir(dir).is_ok_and(|files| {
        let checked = larp_model::load(&files);
        checked.game.or(checked.draft).is_some_and(|g| {
            g.cycles
                .iter()
                .any(|c| c.needs.iter().any(|r| *r.get_ref() == id))
                || g.nodes.values().any(|n| match n {
                    larp_model::model::Node::Action(a) => a
                        .needs
                        .iter()
                        .chain(&a.uses)
                        .chain(&a.gives)
                        .any(|r| *r.get_ref() == id),
                    larp_model::model::Node::Decision(d) => d.options.iter().any(|o| {
                        o.needs
                            .iter()
                            .chain(&o.uses)
                            .chain(&o.gives)
                            .any(|r| *r.get_ref() == id)
                    }),
                })
        })
    });
    if used {
        return Response::refused(format!("`{id}` is still used by an action"));
    }
    update(dir, &dir.join("info.toml"), |text| {
        edit::link_info_without(text.unwrap_or_default(), &id)
    })
}

/// Deletes `people/<id>.toml`. What still refers to the person shows up in the next check.
fn delete_person(dir: &Path, raw: &str) -> Response {
    let d: Delete = match body(raw) {
        Ok(d) => d,
        Err(response) => return response,
    };
    let Ok(id) = edit::id(&d.id) else {
        return Response::refused(format!("invalid id `{}`", d.id));
    };
    let file = dir.join("people").join(format!("{id}.toml"));
    match change_file(dir, &file, None) {
        Ok(()) => saved(dir),
        Err(e) => Response::refused(format!("cannot delete {}: {e}", file.display())),
    }
}

fn write_segment(dir: &Path, raw: &str) -> Response {
    let e: edit::SegmentEdit = match body(raw) {
        Ok(e) => e,
        Err(response) => return response,
    };
    update(dir, &dir.join("segments.toml"), |text| {
        edit::segment(text, &e)
    })
}

fn write_cycle(dir: &Path, raw: &str) -> Response {
    let e: edit::CycleEdit = match body(raw) {
        Ok(e) => e,
        Err(response) => return response,
    };
    update(dir, &dir.join("cycles.toml"), |text| edit::cycle(text, &e))
}

fn write_cycle_kind(dir: &Path, raw: &str) -> Response {
    let e: edit::CycleKindEdit = match body(raw) {
        Ok(e) => e,
        Err(response) => return response,
    };
    update(dir, &dir.join("cycles.toml"), |text| {
        edit::cycle_kind(text, &e)
    })
}

/// Deletes a `[[cycle]]` (refused while actions are in it) or a `[[kind]]` (refused while a
/// cycle is of that kind) from `cycles.toml`.
fn delete_cycle(dir: &Path, raw: &str, table: &str) -> Response {
    let d: Delete = match body(raw) {
        Ok(d) => d,
        Err(response) => return response,
    };
    let Ok(id) = edit::id(&d.id) else {
        return Response::refused(format!("invalid id `{}`", d.id));
    };
    if table == "cycle" {
        let users = cycle_users(dir, &id);
        if !users.is_empty() {
            return Response::refused(format!(
                "the cycle still has “{}”; move them out first",
                users.join("”, “")
            ));
        }
    }
    update(dir, &dir.join("cycles.toml"), |text| {
        edit::cycles_without(text.unwrap_or_default(), table, &id)
    })
}

/// What depends on cycle `id`: the actions and decisions in it, and its hero when they die or
/// change at one of its steps. A game that cannot be read counts as in use.
fn cycle_users(dir: &Path, id: &larp_model::Id) -> Vec<String> {
    let Some(game) = read_game_dir(dir).ok().and_then(|f| {
        let checked = larp_model::load(&f);
        checked.game.or(checked.draft)
    }) else {
        return vec!["the game files (they cannot be read)".to_owned()];
    };
    let nodes = game
        .nodes
        .values()
        .filter(|n| n.cycle().is_some_and(|(c, _)| c.get_ref() == id))
        .map(|n| n.title().to_owned());
    let hero = larp_model::time::find_cycle(&game, id)
        .and_then(|c| game.people.get(c.hero.get_ref()))
        .filter(|p| {
            matches!(p.death(), Some(larp_model::model::Death::Step(_)))
                || p.phases.iter().any(|ph| ph.step.is_some())
        })
        .map(|p| p.name.clone());
    nodes.chain(hero).collect()
}

#[derive(Deserialize)]
struct LayoutBody {
    text: String,
}

fn write_layout(dir: &Path, raw: &str) -> Response {
    let l: LayoutBody = match body(raw) {
        Ok(l) => l,
        Err(response) => return response,
    };
    update(dir, &dir.join("layout.toml"), |current| {
        edit::layout(current, &l.text)
    })
}

fn write_map(dir: &Path, raw: &str) -> Response {
    let m: edit::MapEdit = match body(raw) {
        Ok(m) => m,
        Err(response) => return response,
    };
    update(dir, &dir.join("map.toml"), |_| edit::map(&m))
}

fn write_preset(dir: &Path, raw: &str) -> Response {
    let p: edit::PresetEdit = match body(raw) {
        Ok(p) => p,
        Err(response) => return response,
    };
    let file = match p.file() {
        Ok(f) => f,
        Err(e) => return Response::refused(e),
    };
    if let Err(e) = fs::create_dir_all(dir.join("map-presets")) {
        return Response::text(500, format!("cannot create map-presets: {e}"));
    }
    update(dir, &dir.join(file), |_| edit::preset(&p))
}

/// The world canon folder (`world/` with a `README.md`) in the game folder or a folder above it.
fn world_dir(dir: &Path) -> Option<PathBuf> {
    let dir = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    dir.ancestors()
        .map(|d| d.join("world"))
        .find(|w| w.join("README.md").is_file())
}

/// The writers for this game. Those that read the world canon only when there is one and the
/// `claude` command can read it: the API and copy and paste cannot.
fn offered(dir: &Path, backend: &ai::Backend) -> Vec<writers::Writer> {
    let readable = world_dir(dir).is_some() && matches!(backend, ai::Backend::Claude(_));
    writers::all(dir, readable)
}

fn writer_list(dir: &Path) -> Response {
    let game = read_game_dir(dir)
        .ok()
        .map(|files| larp_model::load(&files));
    let meta = game.as_ref().and_then(|c| shown(c)).map(|g| &g.meta);
    let title = meta.map(|m| m.title.clone()).unwrap_or_default();
    let language = match meta.map(|m| m.language) {
        Some(larp_model::model::Language::Cs) => "cs",
        _ => "en",
    };
    Response::json(
        200,
        &serde_json::json!({
            "ok": true,
            "title": title,
            "language": language,
            "writers": offered(dir, &backend()),
            "ai": ai::info(&backend()),
            "round_note": writers::ROUND_NOTE,
        }),
    )
}

/// What the author asks a writer, from the writing page.
#[derive(Debug, Deserialize)]
struct AskBody {
    writer: String,
    #[serde(default)]
    topic: Option<String>,
    /// Title of a new draft (when `topic` is empty).
    #[serde(default)]
    title: String,
    request: String,
    #[serde(default)]
    model: Option<String>,
}

/// A prompt ready to send.
struct Prepared {
    writer: writers::Writer,
    topic: Option<String>,
    prefix: String,
    suffix: String,
}

/// Builds the prompt for `b`: the writer, the game, and the draft and its chat when continuing.
fn prepare(
    dir: &Path,
    b: &AskBody,
    backend: &ai::Backend,
) -> std::result::Result<Prepared, Response> {
    if b.request.trim().is_empty() {
        return Err(Response::refused("write what the writer should do"));
    }
    let all = offered(dir, backend);
    let Some(writer) = all.into_iter().find(|w| w.id == b.writer) else {
        return Err(Response::refused(format!("unknown writer `{}`", b.writer)));
    };
    let game = read_game_dir(dir).map_err(|e| Response::text(500, format!("{e:?}")))?;
    let topic = b.topic.clone().filter(|t| !t.is_empty());
    // Refuse now what saving the answer would refuse, before an AI spends minutes on it.
    if let Some(t) = topic.as_deref() {
        match drafts::meta(dir, t) {
            Ok(m) if m.status != drafts::Status::Idea => {
                return Err(Response::refused(format!(
                    "draft `{t}` is not an open idea"
                )));
            }
            Err(e) => return Err(Response::refused(e)),
            Ok(_) => {}
        }
    }
    let (draft, chat) = match topic.as_deref() {
        None => (Vec::new(), String::new()),
        Some(t) => drafts::files(dir, t)
            .and_then(|files| Ok((files, drafts::chat(dir, t)?)))
            .map_err(Response::refused)?,
    };
    let (prefix, suffix) = writers::prompt_parts(&writers::PromptInput {
        writer: &writer,
        game: &game,
        draft: &draft,
        chat: &chat,
        request: &b.request,
        // A game that does not load (say, a TOML error being fixed) gets the LARP rules.
        kind: shown(&larp_model::load(&game))
            .map(|g| g.meta.kind)
            .unwrap_or_default(),
    });
    Ok(Prepared {
        writer,
        topic,
        prefix,
        suffix,
    })
}

/// The prompt for one turn, for the author to copy into any chatbot.
fn writer_prompt(dir: &Path, raw: &str) -> Response {
    let prepared = body::<AskBody>(raw).and_then(|b| prepare(dir, &b, &backend()));
    match prepared {
        Ok(p) => Response::json(
            200,
            &serde_json::json!({ "ok": true, "prompt": format!("{}\n{}", p.prefix, p.suffix) }),
        ),
        Err(response) => response,
    }
}

/// Asks the writer through `backend` (the one found at startup) and saves the answer as a draft.
fn ask_writer(dir: &Path, raw: &str, backend: &ai::Backend) -> Response {
    let b: AskBody = match body(raw) {
        Ok(b) => b,
        Err(response) => return response,
    };
    if b.topic.as_deref().is_none_or(str::is_empty) && b.title.trim().is_empty() {
        return Response::refused("a new draft needs a title");
    }
    let p = match prepare(dir, &b, backend) {
        Ok(p) => p,
        Err(response) => return response,
    };
    let world = world_dir(dir);
    let question = ai::Ask {
        prefix: &p.prefix,
        suffix: &p.suffix,
        model: b.model.as_deref().unwrap_or(ai::MODELS[0].0),
        // Every writer may look things up in the canon; only `claude` can (read-only).
        world: world.as_deref(),
    };
    let answer = match ai::ask(backend, &question) {
        Ok(a) => a,
        Err(e) => return Response::refused(e),
    };
    let saved = {
        let _guard = write_lock();
        keep_reply(
            dir,
            p.topic.as_deref(),
            &b.title,
            &p.writer,
            &b.request,
            &answer,
        )
    };
    match saved {
        Ok(topic) => Response::json(200, &serde_json::json!({ "ok": true, "result": topic })),
        // The answer is not lost: the page puts it into the paste box to fix by hand.
        Err(e) => Response::json(
            400,
            &serde_json::json!({ "ok": false, "error": e.to_string(), "answer": answer }),
        ),
    }
}

/// Parses an answer and saves it. Critics only review: an answer of theirs with files is refused.
fn keep_reply(
    dir: &Path,
    topic: Option<&str>,
    title: &str,
    writer: &writers::Writer,
    question: &str,
    answer: &str,
) -> drafts::DraftResult<String> {
    let reply = drafts::parse_reply(answer)?;
    if writer.kind == writers::Kind::Critic && !reply.files.is_empty() {
        return Err(drafts::DraftError(format!(
            "{} only reviews; its answer must not contain files",
            writer.name
        )));
    }
    drafts::save_reply(dir, topic, title, &writer.id, question, &reply)
}

/// Turns a draft result into a JSON response.
fn draft_response<T: serde::Serialize>(result: drafts::DraftResult<T>) -> Response {
    match result.map(|v| serde_json::to_value(v)) {
        Ok(Ok(value)) => Response::json(200, &serde_json::json!({ "ok": true, "result": value })),
        Ok(Err(e)) => Response::text(500, e.to_string()),
        Err(e) => Response::refused(e),
    }
}

fn draft_list(dir: &Path) -> Response {
    draft_response(drafts::list(dir))
}

fn draft_report(dir: &Path, topic: &str) -> Response {
    draft_response(drafts::report(dir, topic))
}

/// A writer's answer pasted for a new or an existing draft.
#[derive(Debug, Deserialize)]
struct ReplyBody {
    #[serde(default)]
    title: String,
    /// The writer the prompt was made for; empty or unknown means `pasted`.
    #[serde(default)]
    writer: String,
    /// The author's message that the reply answers, saved to the chat first.
    #[serde(default)]
    question: String,
    reply: String,
}

fn save_reply(dir: &Path, topic: Option<&str>, raw: &str) -> Response {
    let b: ReplyBody = match body(raw) {
        Ok(b) => b,
        Err(response) => return response,
    };
    let writer = offered(dir, &backend())
        .into_iter()
        .find(|w| w.id == b.writer.trim())
        .unwrap_or_else(writers::pasted);
    draft_response(keep_reply(
        dir,
        topic,
        &b.title,
        &writer,
        &b.question,
        &b.reply,
    ))
}

fn draft_new(dir: &Path, raw: &str) -> Response {
    save_reply(dir, None, raw)
}

#[derive(Debug, Deserialize)]
struct ApplyBody {
    #[serde(default)]
    accept_warnings: bool,
}

#[derive(Debug, Deserialize)]
struct StatusBody {
    status: drafts::Status,
}

/// `POST /api/drafts/<topic>/reply|apply|status`.
fn draft_action(dir: &Path, rest: &str, raw: &str) -> Response {
    let Some((topic, action)) = rest.split_once('/') else {
        return Response::text(404, "not found");
    };
    match action {
        "reply" => save_reply(dir, Some(topic), raw),
        "apply" => match body::<ApplyBody>(raw) {
            Ok(b) => draft_response(drafts::apply(dir, topic, b.accept_warnings)),
            Err(response) => response,
        },
        // Only the author's own choice; `applied` is set by `apply`.
        "status" => match body::<StatusBody>(raw) {
            Ok(StatusBody {
                status: status @ (drafts::Status::Idea | drafts::Status::Rejected),
            }) => draft_response(drafts::set_status(dir, topic, status)),
            Ok(_) => Response::refused("a draft becomes applied only by applying it"),
            Err(response) => response,
        },
        _ => Response::text(404, "not found"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A copy of the example game in a fresh temporary folder.
    fn game_dir(name: &str) -> PathBuf {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lost-abbey");
        let dir =
            std::env::temp_dir().join(format!("larpidarium-serve-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for sub in ["", "actions", "people"] {
            fs::create_dir_all(dir.join(sub)).unwrap();
            for entry in fs::read_dir(src.join(sub)).unwrap() {
                let path = entry.unwrap().path();
                if path.is_file() {
                    fs::copy(&path, dir.join(sub).join(path.file_name().unwrap())).unwrap();
                }
            }
        }
        dir
    }

    fn get(dir: &Path, url: &str) -> Response {
        handle(
            dir,
            &Request {
                method: "GET".into(),
                url: url.into(),
                host: Some("localhost:7878".into()),
                ..Request::default()
            },
        )
    }

    fn post(dir: &Path, url: &str, body: &str) -> Response {
        handle(
            dir,
            &Request {
                method: "POST".into(),
                url: url.into(),
                host: Some("127.0.0.1:7878".into()),
                token: true,
                body: body.into(),
                ..Request::default()
            },
        )
    }

    fn text(r: &Response) -> &str {
        std::str::from_utf8(&r.body).unwrap()
    }

    #[test]
    fn serves_the_viewer_and_editable_data() {
        let dir = game_dir("viewer");
        assert_eq!(get(&dir, "/").status, 200);
        assert_eq!(get(&dir, "/assets/graph.js?v=1").status, 200);
        let data = get(&dir, "/graph-data.js");
        assert!(text(&data).contains("window.LARP_EDIT = true"));
        assert!(text(&data).contains("\"segments\""));
        assert_eq!(get(&dir, "/players/inspector-hugo.html").status, 200);
        assert_eq!(get(&dir, "/players/nobody.html").status, 404);
        assert_eq!(get(&dir, "/players/../game.toml").status, 404);
        assert_eq!(get(&dir, "/organizers/org-petra.html").status, 200);
        assert_eq!(get(&dir, "/organizers/crypt.html").status, 200);
        assert_eq!(get(&dir, "/organizers/inspector-hugo.html").status, 404);
        assert_eq!(get(&dir, "/organizers/../game.toml").status, 404);
        assert_eq!(get(&dir, "/nope").status, 404);
        let profile = get(&dir, "/profiles/brother-anselm.html");
        assert_eq!(profile.status, 200);
        assert!(text(&profile).contains("Bratr Anselm"));
        assert_eq!(get(&dir, "/profiles/nobody.html").status, 404);
        assert_eq!(get(&dir, "/profiles/../game.toml").status, 404);
        let packing = get(&dir, "/packing.html");
        assert_eq!(packing.status, 200);
        assert!(text(&packing).contains("Rezavý klíč"));
        let handouts = get(&dir, "/handouts.html");
        assert_eq!(handouts.status, 200);
        // Links are expanded on the cards.
        assert!(text(&handouts).contains("Bratr Anselm"));
        // The newspaper, with links expanded too.
        assert!(text(&get(&dir, "/newspaper.html")).contains("nemá noviny"));
        fs::create_dir_all(dir.join("newspaper")).unwrap();
        fs::write(
            dir.join("newspaper/uvod.toml"),
            "[issue]\ntitle = \"The Abbey: Times:\"\n\n[[issue.article]]\nheadline = \"Hlas z krypty\"\ntext = \"Mluví [[brother-anselm]].\"\n",
        )
        .unwrap();
        let paper = get(&dir, "/newspaper.html");
        assert_eq!(paper.status, 200);
        assert!(text(&paper).contains("Hlas z krypty"), "{}", text(&paper));
        assert!(text(&paper).contains("Mluví Bratr Anselm."));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refuses_foreign_hosts_and_posts_without_header() {
        let dir = game_dir("security");
        let foreign = handle(
            &dir,
            &Request {
                method: "GET".into(),
                url: "/".into(),
                host: Some("evil.example:7878".into()),
                ..Request::default()
            },
        );
        assert_eq!(foreign.status, 403);
        let no_token = handle(
            &dir,
            &Request {
                method: "POST".into(),
                url: "/api/segment".into(),
                host: Some("localhost".into()),
                body: "{}".into(),
                ..Request::default()
            },
        );
        assert_eq!(no_token.status, 403);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn created_node_is_written_and_changes_the_version() {
        let dir = game_dir("create");
        let before = text(&get(&dir, "/api/version")).to_owned();
        let r = post(
            &dir,
            "/api/node",
            r#"{"create":true,"kind":"action","id":"pray","title":"Modlit se","segment":"verdict"}"#,
        );
        assert_eq!(r.status, 200, "{}", text(&r));
        assert!(text(&r).contains("\"errors\":0"));
        let file = fs::read_to_string(dir.join("actions/pray.toml")).unwrap();
        assert!(file.contains("title = \"Modlit se\""));
        assert_ne!(text(&get(&dir, "/api/version")), before);

        let again = post(
            &dir,
            "/api/node",
            r#"{"create":true,"kind":"action","id":"pray","title":"x"}"#,
        );
        assert_eq!(again.status, 400);
        assert!(text(&again).contains("already exists"));

        let deleted = post(&dir, "/api/node/delete", r#"{"id":"pray"}"#);
        assert_eq!(deleted.status, 200);
        assert!(!dir.join("actions/pray.toml").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn games_with_errors_are_still_shown() {
        let dir = game_dir("draft");
        let r = post(
            &dir,
            "/api/thing",
            r#"{"create":true,"kind":"info","id":"ending-lost","name":"Konec","ending":true}"#,
        );
        assert!(text(&r).contains("\"errors\":1"), "{}", text(&r));
        let data = get(&dir, "/graph-data.js");
        assert!(text(&data).contains("cannot be reached"));

        // A broken file is skipped and reported, the rest of the game is still shown.
        fs::write(dir.join("items.toml"), "[[item]\n").unwrap();
        let skipped = get(&dir, "/graph-data.js");
        assert!(text(&skipped).contains("window.LARP_EDIT = true"));
        assert!(text(&skipped).contains("items.toml"));

        // Without a readable game.toml there is nothing to show but the problems.
        fs::write(dir.join("game.toml"), "[game\n").unwrap();
        let broken = get(&dir, "/graph-data.js");
        assert!(text(&broken).contains("window.LARP_GRAPH = null"));
        assert!(text(&broken).contains("LARP_PROBLEMS"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn other_sites_cannot_read_the_game() {
        let dir = game_dir("cross");
        let r = handle(
            &dir,
            &Request {
                method: "GET".into(),
                url: "/graph-data.js".into(),
                host: Some("localhost:7878".into()),
                cross_site: true,
                ..Request::default()
            },
        );
        assert_eq!(r.status, 403);
        assert!(is_local_url("http://localhost:7878/"));
        assert!(is_local_url("http://127.0.0.1/x"));
        assert!(!is_local_url("http://localhost.evil.example/"));
        assert!(!is_local_url("https://evil.example/?http://localhost"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn editing_an_item_keeps_keys_the_form_sends_back() {
        let dir = game_dir("item");
        // What the viewer sends for an unchanged rusty-key: everything it got from graph-data.
        let data = text(&get(&dir, "/graph-data.js")).to_owned();
        assert!(
            data.contains("\"category\":\"key\""),
            "graph data carries the category"
        );
        let r = post(
            &dir,
            "/api/thing",
            r#"{"kind":"item","id":"rusty-key","name":"Rezavý klíč","category":"key","owners":["brother-anselm"],"starting":true,"text":"x"}"#,
        );
        assert_eq!(r.status, 200, "{}", text(&r));
        let items = fs::read_to_string(dir.join("items.toml")).unwrap();
        assert!(items.contains("category = \"key\""), "{items}");
        assert!(items.contains("owners = [\"brother-anselm\"]"), "{items}");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sheets_are_not_rendered_from_drafts() {
        let dir = game_dir("sheet-draft");
        let r = post(
            &dir,
            "/api/thing",
            r#"{"create":true,"kind":"info","id":"ending-lost","name":"Konec","ending":true}"#,
        );
        assert!(text(&r).contains("\"errors\":1"));
        assert_eq!(get(&dir, "/players/inspector-hugo.html").status, 409);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn bad_requests_are_refused_with_a_message() {
        let dir = game_dir("bad");
        let r = post(&dir, "/api/node", "not json");
        assert_eq!(r.status, 400);
        assert!(text(&r).contains("bad request"));
        let r = post(&dir, "/api/layout", r#"{"text":"x = "}"#);
        assert_eq!(r.status, 400);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn map_is_saved_and_checked() {
        let dir = game_dir("map");
        let ok = r#"{"cells":["=..","=.."],"walls":[[0,0,0,2]],"rooms":{"crypt":{"x":1,"y":0,"w":2,"h":2}}}"#;
        let r = post(&dir, "/api/map", ok);
        assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
        let text = fs::read_to_string(dir.join("map.toml")).unwrap();
        assert!(
            text.contains("crypt = { x = 1, y = 0, w = 2, h = 2 }"),
            "{text}"
        );
        let bad = r##"{"cells":["#x"],"rooms":{}}"##;
        assert_eq!(post(&dir, "/api/map", bad).status, 400);
        let preset = r#"{"name":"sal","cells":["="],"walls":[[0,0,1,0]]}"#;
        let r = post(&dir, "/api/map-preset", preset);
        assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
        assert!(dir.join("map-presets/sal.toml").is_file());
        assert_eq!(post(&dir, "/api/map", bad).status, 400);
        let _ = fs::remove_dir_all(&dir);
    }

    // ---------- writers' drafts ----------

    fn json(r: &Response) -> serde_json::Value {
        serde_json::from_slice(&r.body).unwrap_or_else(|e| panic!("{e}: {}", text(r)))
    }

    /// A pasted reply that adds the action `pray`, as the body of a draft request.
    fn pray_reply(title: &str, question: &str, writer: &str) -> String {
        let reply = "Přidal jsem modlitbu.\n\n```toml file=actions/pray.toml\n[action]\n\
                     segment = \"night\"\ntitle = \"Modlitba za úsvit\"\nowners = [\"brother-anselm\"]\n\
                     text = \"Bratr se modlí v kůru.\"\n```\n";
        serde_json::json!({ "title": title, "writer": writer, "question": question, "reply": reply })
            .to_string()
    }

    #[test]
    fn serves_the_print_page_and_the_site_menu() {
        let dir = game_dir("print");
        for page in [
            "/index.html",
            "/print.html",
            "/guide.html",
            "/assets/nav.js",
            "/assets/print.js",
        ] {
            assert_eq!(get(&dir, page).status, 200, "{page}");
        }
        assert!(text(&get(&dir, "/print.html")).contains("assets/nav.js"));
        assert!(text(&get(&dir, "/writing")).contains("assets/nav.js"));
        assert!(text(&get(&dir, "/players/inspector-hugo.html")).contains("../assets/nav.js"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_print_page_makes_tex_files_and_serves_them() {
        let dir = game_dir("pdf");
        let out = pdf_out(&dir);
        let _ = fs::remove_dir_all(&out);
        assert_eq!(
            get(&dir, "/pdf/_all-players.tex").status,
            404,
            "nothing made yet"
        );
        let made = post(&dir, "/api/pdf", r#"{"tex_only":true}"#);
        assert_eq!(made.status, 200, "{}", text(&made));
        let answer: serde_json::Value = serde_json::from_slice(&made.body).unwrap();
        let files: Vec<&str> = answer["files"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|f| f.as_str())
            .collect();
        assert!(files.contains(&"_all-players.tex"), "{files:?}");
        assert!(files.contains(&"organizers/crypt.tex"), "{files:?}");
        assert_eq!(answer["out"], out.display().to_string());
        let tex = get(&dir, "/pdf/organizers/crypt.tex");
        assert_eq!(tex.status, 200);
        assert!(text(&tex).contains(r"\begin{document}"));
        for bad in [
            "/pdf/../game.toml",
            "/pdf/_all-players.toml",
            "/pdf/.hidden.pdf",
            "/pdf/a/b/c.pdf",
            "/pdf//x.pdf",
        ] {
            assert_eq!(get(&dir, bad).status, 404, "{bad}");
        }
        assert_eq!(post(&dir, "/api/pdf", r#"{"nope":1}"#).status, 400);
        // Without the header that only the page sends, nothing is made.
        let anonymous = handle(
            &dir,
            &Request {
                method: "POST".into(),
                url: "/api/pdf".into(),
                host: Some("localhost:7878".into()),
                body: "{}".into(),
                ..Request::default()
            },
        );
        assert_eq!(anonymous.status, 403);
        fs::remove_dir_all(dir).unwrap();
        fs::remove_dir_all(out).unwrap();
    }

    /// What `/api/pdfs` answers.
    fn listed(dir: &Path) -> serde_json::Value {
        serde_json::from_slice(&get(dir, "/api/pdfs").body).unwrap()
    }

    /// Whether the listed file `path` is marked outdated.
    fn stale_of(known: &serde_json::Value, path: &str) -> Option<serde_json::Value> {
        known["files"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["path"] == path)
            .map(|f| f["stale"].clone())
    }

    #[test]
    fn only_sheets_made_from_a_changed_file_are_outdated() {
        let dir = game_dir("pdf-one");
        let out = pdf_out(&dir);
        let _ = fs::remove_dir_all(&out);
        // One character changes: their sheets and the whole documents are
        // outdated, sheets that do not name them are not.
        assert_eq!(post(&dir, "/api/pdf", r#"{"tex_only":true}"#).status, 200);
        assert_eq!(listed(&dir)["current"], true);
        let marta = dir.join("people/novice-marta.toml");
        let text = fs::read_to_string(&marta).unwrap();
        fs::write(&marta, format!("{text}\n# changed\n")).unwrap();
        let known = listed(&dir);
        assert_eq!(
            stale_of(&known, "novice-marta.tex"),
            Some(true.into()),
            "{known}"
        );
        assert_eq!(
            stale_of(&known, "_all-players.tex"),
            Some(true.into()),
            "{known}"
        );
        assert_eq!(
            stale_of(&known, "organizers/org-petra.tex"),
            Some(false.into()),
            "{known}"
        );
        // Made again (same second as the edit above: the run's sources tell, not the clock); then
        // an action naming Hugo is deleted: his sheet is outdated, Petra's still is not.
        assert_eq!(post(&dir, "/api/pdf", r#"{"tex_only":true}"#).status, 200);
        assert_eq!(
            stale_of(&listed(&dir), "novice-marta.tex"),
            Some(false.into())
        );
        let hugo = fs::read_dir(dir.join("actions"))
            .unwrap()
            .filter_map(|e| Some(e.ok()?.path()))
            .find(|p| {
                let text = fs::read_to_string(p).unwrap();
                text.contains("\"inspector-hugo\"") && !text.contains("\"org-petra\"")
            })
            .unwrap();
        fs::remove_file(hugo).unwrap();
        let known = listed(&dir);
        assert_eq!(
            stale_of(&known, "inspector-hugo.tex"),
            Some(true.into()),
            "{known}"
        );
        assert_eq!(
            stale_of(&known, "organizers/org-petra.tex"),
            Some(false.into()),
            "{known}"
        );
        fs::remove_dir_all(dir).unwrap();
        fs::remove_dir_all(out).unwrap();
    }

    #[test]
    fn made_pdfs_stay_listed_and_are_marked_outdated() {
        let dir = game_dir("pdf-list");
        let out = pdf_out(&dir);
        let _ = fs::remove_dir_all(&out);
        assert_eq!(post(&dir, "/api/pdf", r#"{"tex_only":true}"#).status, 200);
        // The page lists what was made, and says when the game changed since.
        let known = listed(&dir);
        assert_eq!(known["current"], true, "{known}");
        let paths: Vec<&str> = known["files"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|f| f["path"].as_str())
            .collect();
        assert!(paths.contains(&"organizers/crypt.tex"), "{paths:?}");
        assert!(
            known["files"]
                .as_array()
                .unwrap()
                .iter()
                .all(|f| f["stale"] == false),
            "{known}"
        );
        // A sheet left over from an earlier run (an organizer since deleted) is stale on its own.
        let gone = out.join("organizers/gone.tex");
        fs::write(&gone, "old").unwrap();
        fs::File::options()
            .write(true)
            .open(&gone)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1000))
            .unwrap();
        let known = listed(&dir);
        assert_eq!(known["current"], true, "{known}");
        assert_eq!(stale_of(&known, "organizers/gone.tex"), Some(true.into()));
        assert_eq!(stale_of(&known, "organizers/crypt.tex"), Some(false.into()));
        fs::write(dir.join("layout.toml"), "[node.x]\nx = 1\ny = 2\n").unwrap();
        assert_eq!(
            listed(&dir)["current"],
            true,
            "moving nodes does not change the sheets"
        );
        fs::create_dir_all(dir.join("templates")).unwrap();
        fs::write(dir.join("templates/player.html.j2"), "web").unwrap();
        assert_eq!(
            listed(&dir)["current"],
            true,
            "a web template does not change the PDFs"
        );
        fs::write(dir.join("templates/player.tex.j2"), "tex").unwrap();
        assert_eq!(listed(&dir)["current"], false, "a LaTeX template does");
        fs::remove_dir_all(dir.join("templates")).unwrap();
        assert_eq!(listed(&dir)["current"], true);
        // Another game's files in the shared folder.
        let stamp = fs::read_to_string(out.join(crate::pdf::STAMP)).unwrap();
        let mine = crate::pdf::game_path(&dir);
        fs::write(
            out.join(crate::pdf::STAMP),
            stamp.replace(&mine, "/elsewhere"),
        )
        .unwrap();
        let known = listed(&dir);
        assert_eq!(
            (known["current"].clone(), known["other_game"].clone()),
            (false.into(), true.into())
        );
        assert_eq!(
            known["files"],
            serde_json::json!([]),
            "only this game's files"
        );
        // No stamp at all (files from before stamps): as old as the newest file, and outdated.
        fs::remove_file(out.join(crate::pdf::STAMP)).unwrap();
        let known = listed(&dir);
        assert!(known["made"].as_u64().is_some_and(|t| t > 1000), "{known}");
        assert_eq!(known["current"], false);
        // Made again, then a shared file changes: everything is outdated.
        assert_eq!(post(&dir, "/api/pdf", r#"{"tex_only":true}"#).status, 200);
        let game = fs::read_to_string(dir.join("game.toml")).unwrap();
        fs::write(dir.join("game.toml"), format!("{game}\n# changed\n")).unwrap();
        let known = listed(&dir);
        assert_eq!(known["current"], false, "{known}");
        assert!(
            known["files"]
                .as_array()
                .unwrap()
                .iter()
                .all(|f| f["stale"] == true),
            "{known}"
        );
        fs::remove_dir_all(dir).unwrap();
        fs::remove_dir_all(out).unwrap();
    }

    #[test]
    fn making_pdfs_of_a_broken_game_answers_with_the_error() {
        let dir = game_dir("pdf-broken");
        fs::write(dir.join("game.toml"), "[game\n").unwrap();
        let made = post(&dir, "/api/pdf", r#"{"tex_only":true}"#);
        assert_eq!(made.status, 400);
        assert!(
            !pdf_out(&dir).join(crate::pdf::STAMP).exists(),
            "a failed run does not claim to be current"
        );
        let answer: serde_json::Value = serde_json::from_slice(&made.body).unwrap();
        assert_eq!(answer["ok"], false);
        assert!(answer["error"].as_str().is_some_and(|e| !e.is_empty()));
        let _ = fs::remove_dir_all(pdf_out(&dir));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn edits_go_on_while_pdfs_are_made() {
        let dir = game_dir("pdf-lock");
        let _making = PDF
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let saved = post(&dir, "/api/layout", r#"{"text":""}"#);
        assert_eq!(saved.status, 200, "{}", text(&saved));
        fs::remove_dir_all(dir).unwrap();
    }

    fn upload(dir: &Path, name: &str, data: &[u8]) -> Response {
        handle(
            dir,
            &Request {
                method: "POST".into(),
                url: format!("/api/image?name={name}"),
                host: Some("localhost:7878".into()),
                token: true,
                data: data.to_vec(),
                ..Request::default()
            },
        )
    }

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDRrest";

    #[test]
    fn undo_takes_back_one_gesture_at_a_time() {
        let dir = game_dir("undo");
        let action = dir.join("actions/read-letter.toml");
        let before = fs::read_to_string(&action).unwrap();
        // A link: a new info and two node files, in one group.
        let thing = r#"{"kind":"info","id":"dusledek","name":"Důsledek","create":true}"#;
        assert_eq!(post(&dir, "/api/thing?group=g1", thing).status, 200);
        let give = r#"{"node":"read-letter","key":"gives","thing":"dusledek"}"#;
        assert_eq!(post(&dir, "/api/link?group=g1", give).status, 200);
        // Then a delete on its own.
        assert_eq!(
            post(&dir, "/api/node/delete", r#"{"id":"confession"}"#).status,
            200
        );
        assert!(!dir.join("actions/confession.toml").exists());
        assert_eq!(post(&dir, "/api/undo", "").status, 200);
        assert!(
            dir.join("actions/confession.toml").exists(),
            "the delete is undone"
        );
        assert!(
            fs::read_to_string(&action).unwrap().contains("dusledek"),
            "only the delete"
        );
        assert_eq!(post(&dir, "/api/undo", "").status, 200);
        assert_eq!(
            fs::read_to_string(&action).unwrap(),
            before,
            "the whole link is undone"
        );
        assert!(
            !fs::read_to_string(dir.join("info.toml"))
                .unwrap()
                .contains("dusledek")
        );
        let nothing = post(&dir, "/api/undo", "");
        assert_eq!(nothing.status, 400, "{}", text(&nothing));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_starts_a_cycle_is_added_and_taken_away() {
        let dir = game_dir("cycle-needs");
        fs::write(
            dir.join("cycles.toml"),
            "[[cycle]]\nid = \"c1\"\nname = \"C\"\nhero = \"brother-anselm\"\nfrom = \"x\" # hand\n",
        )
        .unwrap();
        let add = r#"{"cycle":"c1","thing":"rumor-ghost"}"#;
        assert_eq!(post(&dir, "/api/cycle/needs", add).status, 200);
        assert_eq!(post(&dir, "/api/cycle/needs", add).status, 200);
        let file = fs::read_to_string(dir.join("cycles.toml")).unwrap();
        assert!(
            file.contains(r#"needs = ["rumor-ghost"]"#) && file.contains("# hand"),
            "{file}"
        );
        let remove = r#"{"cycle":"c1","thing":"rumor-ghost","remove":true}"#;
        assert_eq!(post(&dir, "/api/cycle/needs", remove).status, 200);
        let file = fs::read_to_string(dir.join("cycles.toml")).unwrap();
        assert!(!file.contains("needs"), "{file}");
        // A connection a cycle still needs is not forgotten.
        assert_eq!(post(&dir, "/api/cycle/needs", add).status, 200);
        let kept = post(&dir, "/api/link/forget", r#"{"id":"rumor-ghost"}"#);
        assert_eq!(kept.status, 400, "{}", text(&kept));
        let unknown = r#"{"cycle":"nic","thing":"rumor-ghost"}"#;
        assert_eq!(post(&dir, "/api/cycle/needs", unknown).status, 400);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_info_is_made_only_a_connection() {
        let dir = game_dir("link-arrow");
        let ok = post(&dir, "/api/link/arrow", r#"{"id":"rumor-ghost"}"#);
        assert_eq!(ok.status, 200, "{}", text(&ok));
        let info = fs::read_to_string(dir.join("info.toml")).unwrap();
        assert_eq!(info.matches("link = true").count(), 1, "{info}");
        assert_eq!(
            post(&dir, "/api/link/arrow", r#"{"id":"nikde"}"#).status,
            400
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn undo_never_overwrites_newer_work_and_keeps_games_apart() {
        let dir = game_dir("undo-safe");
        let other = game_dir("undo-other");
        let file = dir.join("actions/read-letter.toml");
        let give = r#"{"node":"read-letter","key":"gives","thing":"letter"}"#;
        assert_eq!(post(&dir, "/api/link", give).status, 200);
        // The other game's history is its own.
        assert_eq!(post(&other, "/api/undo", "").status, 400);
        // A text editor changes the file after the browser did: undo refuses and changes nothing.
        let edited = format!("{}\n# edited by hand\n", fs::read_to_string(&file).unwrap());
        fs::write(&file, &edited).unwrap();
        let refused = post(&dir, "/api/undo", "");
        assert_eq!(refused.status, 400, "{}", text(&refused));
        assert!(
            text(&refused).contains("changed since"),
            "{}",
            text(&refused)
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), edited);
        // A write that changes nothing is not remembered.
        let before = fs::read_to_string(&file).unwrap();
        let same = r#"{"node":"read-letter","key":"gives","thing":"nothing-here","remove":true}"#;
        assert_eq!(post(&other, "/api/link", same).status, 200);
        assert_eq!(post(&other, "/api/undo", "").status, 400, "nothing changed");
        assert_eq!(fs::read_to_string(&file).unwrap(), before);
        fs::remove_dir_all(dir).unwrap();
        fs::remove_dir_all(other).unwrap();
    }

    #[test]
    fn cycles_and_kinds_are_deleted_only_when_nothing_depends_on_them() {
        let dir = game_dir("cycles");
        let kind = r#"{"create":true,"id":"cesta","name":"Cesta","steps":["Ty","Potřeba"]}"#;
        assert_eq!(post(&dir, "/api/cycle-kind", kind).status, 200);
        let cycle = r#"{"create":true,"id":"c-marta","name":"Martin cyklus","kind":"cesta","hero":"novice-marta","from":"arrival","to":"night"}"#;
        assert_eq!(post(&dir, "/api/cycle", cycle).status, 200);
        let file = fs::read_to_string(dir.join("cycles.toml")).unwrap();
        assert!(
            file.contains("[[kind]]") && file.contains("kind = \"cesta\""),
            "{file}"
        );
        let kind_used = post(&dir, "/api/cycle-kind/delete", r#"{"id":"cesta"}"#);
        assert_eq!(kind_used.status, 400, "{}", text(&kind_used));
        fs::write(
            dir.join("actions/odchod.toml"),
            "[action]\ntitle = \"Odchod\"\ncycle = \"c-marta\"\nstep = 2\n",
        )
        .unwrap();
        let in_use = post(&dir, "/api/cycle/delete", r#"{"id":"c-marta"}"#);
        assert_eq!(in_use.status, 400);
        assert!(text(&in_use).contains("Odchod"), "{}", text(&in_use));
        fs::remove_file(dir.join("actions/odchod.toml")).unwrap();
        assert_eq!(
            post(&dir, "/api/cycle/delete", r#"{"id":"c-marta"}"#).status,
            200
        );
        assert_eq!(
            post(&dir, "/api/cycle-kind/delete", r#"{"id":"cesta"}"#).status,
            200
        );
        let file = fs::read_to_string(dir.join("cycles.toml")).unwrap();
        assert!(
            !file.contains("cesta") && !file.contains("c-marta"),
            "{file}"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn places_are_created_nested_and_deleted_only_when_unused() {
        let dir = game_dir("rooms");
        let tower = r#"{"create":true,"id":"tower","name":"Věž","opened_by":"crypt-key"}"#;
        assert_eq!(post(&dir, "/api/room", tower).status, 200);
        assert_eq!(post(&dir, "/api/room", tower).status, 400, "exists");
        let bell = r#"{"create":true,"id":"belfry","name":"Zvonice","parent":"tower"}"#;
        assert_eq!(post(&dir, "/api/room", bell).status, 200);
        let rooms = fs::read_to_string(dir.join("rooms.toml")).unwrap();
        assert!(
            rooms.contains("parent = \"tower\"") && rooms.contains("Věž"),
            "{rooms}"
        );
        let renamed = r#"{"id":"belfry","name":"Zvonička","parent":"tower"}"#;
        assert_eq!(post(&dir, "/api/room", renamed).status, 200);
        let inside = post(&dir, "/api/room/delete", r#"{"id":"tower"}"#);
        assert_eq!(inside.status, 400, "a subplace is inside it");
        assert!(text(&inside).contains("Zvonička"), "{}", text(&inside));
        // An action happening in the belfry keeps it too.
        fs::write(
            dir.join("actions/ring.toml"),
            "[action]\ntitle = \"Zvonit\"\nroom = \"belfry\"\n",
        )
        .unwrap();
        let rung = post(&dir, "/api/room/delete", r#"{"id":"belfry"}"#);
        assert_eq!(rung.status, 400, "{}", text(&rung));
        fs::remove_file(dir.join("actions/ring.toml")).unwrap();
        for id in ["belfry", "tower"] {
            let body = format!(r#"{{"id":"{id}"}}"#);
            assert_eq!(post(&dir, "/api/room/delete", &body).status, 200, "{id}");
        }
        // The crypt is still where an item lies.
        let used = post(&dir, "/api/room/delete", r#"{"id":"crypt"}"#);
        assert_eq!(used.status, 400);
        assert!(text(&used).contains("still used"), "{}", text(&used));
        assert!(
            fs::read_to_string(dir.join("rooms.toml"))
                .unwrap()
                .contains("crypt")
        );
    }

    #[test]
    fn the_person_form_reads_and_writes_the_sheet() {
        let dir = game_dir("person-sheet");
        let new = r#"{"create":true,"id":"nova","name":"Nová","role":"npc"}"#;
        assert_eq!(post(&dir, "/api/person", new).status, 200);
        let body = r#"{"id":"nova","name":"Nová","role":"npc","goals":["Utéct"],"secrets":["Lže"],
            "sheet":{"backstory":"Narodila se v \"pekle\".\nPak utekla.","appearance":"Vysoká","":""}}"#;
        let saved = post(&dir, "/api/person", body);
        assert_eq!(saved.status, 200, "{}", text(&saved));
        let file = fs::read_to_string(dir.join("people/nova.toml")).unwrap();
        assert!(
            file.contains("backstory = \"\"\""),
            "a multi-line section: {file}"
        );
        let read = json(&get(&dir, "/api/person/nova"));
        assert_eq!(read["goals"][0], "Utéct");
        assert_eq!(read["secrets"][0], "Lže");
        assert_eq!(
            read["sheet"]["backstory"],
            "Narodila se v \"pekle\".\nPak utekla."
        );
        assert_eq!(read["sheet"]["appearance"], "Vysoká");
        // A section left out is removed; without any, so is the table.
        let fewer = r#"{"id":"nova","name":"Nová","role":"npc","sheet":{"appearance":"Malá"}}"#;
        assert_eq!(post(&dir, "/api/person", fewer).status, 200);
        let read = json(&get(&dir, "/api/person/nova"));
        assert!(read["sheet"].get("backstory").is_none(), "{read}");
        assert_eq!(read["goals"][0], "Utéct", "goals left out are kept");
        let none = r#"{"id":"nova","name":"Nová","role":"npc","sheet":{"appearance":" "}}"#;
        assert_eq!(post(&dir, "/api/person", none).status, 200);
        let file = fs::read_to_string(dir.join("people/nova.toml")).unwrap();
        assert!(!file.contains("sheet"), "{file}");
        let unnamed = r#"{"id":"nova","name":"Nová","role":"npc","sheet":{"":"text"}}"#;
        assert_eq!(post(&dir, "/api/person", unnamed).status, 400);
        assert_eq!(get(&dir, "/api/person/nikdo").status, 404);
        assert_eq!(get(&dir, "/api/person/..%2Fx").status, 400);
    }

    #[test]
    fn people_are_created_edited_and_deleted() {
        let dir = game_dir("people");
        let new = r#"{"create":true,"id":"nova","name":"Nová","role":"npc","played_by":"org-petra","goals":["Cíl"]}"#;
        let made = post(&dir, "/api/person", new);
        assert_eq!(made.status, 200, "{}", text(&made));
        let file = fs::read_to_string(dir.join("people/nova.toml")).unwrap();
        assert!(file.contains("played_by = \"org-petra\""), "{file}");
        assert_eq!(post(&dir, "/api/person", new).status, 400, "exists");
        let changed = r#"{"id":"nova","name":"Nová jinak","role":"npc"}"#;
        assert_eq!(post(&dir, "/api/person", changed).status, 200);
        let file = fs::read_to_string(dir.join("people/nova.toml")).unwrap();
        assert!(
            file.contains("Nová jinak") && file.contains("Cíl") && !file.contains("played_by"),
            "{file}"
        );
        assert_eq!(
            post(
                &dir,
                "/api/person",
                r#"{"create":true,"id":"../x","name":"X","role":"npc"}"#
            )
            .status,
            400
        );
        assert_eq!(
            post(&dir, "/api/person/delete", r#"{"id":"nova"}"#).status,
            200
        );
        assert!(!dir.join("people/nova.toml").exists());
        assert_eq!(
            post(&dir, "/api/person/delete", r#"{"id":"nova"}"#).status,
            400
        );
        assert_eq!(
            post(&dir, "/api/person/delete", r#"{"id":"../game"}"#).status,
            400
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_newspaper_editor_creates_edits_and_deletes_issues() {
        let dir = game_dir("issues");
        let list: serde_json::Value =
            serde_json::from_slice(&get(&dir, "/api/issues").body).unwrap();
        assert_eq!(list["issues"], serde_json::json!([]));
        assert_eq!(list["language"], "cs");
        assert_eq!(list["segments"][0]["id"], "arrival");
        let issue = serde_json::json!({
            "id": "uvod", "create": true, "title": "Hlas: Podhradi", "segment": "night",
            "articles": [{ "from": null, "from_headline": null, "headline": "Mluví [[brother-anselm]]",
                "text": "Odstavec.\n\nDruhý.", "kind": "rumor", "lead": true }],
        });
        let made = post(&dir, "/api/issue", &issue.to_string());
        assert_eq!(made.status, 200, "{}", text(&made));
        assert_eq!(
            post(&dir, "/api/issue", &issue.to_string()).status,
            400,
            "exists"
        );
        let list: serde_json::Value =
            serde_json::from_slice(&get(&dir, "/api/issues").body).unwrap();
        let first = &list["issues"][0];
        assert_eq!(first["segment"], "night");
        // The editor gets the text as written, links not expanded.
        assert_eq!(first["articles"][0]["headline"], "Mluví [[brother-anselm]]");
        assert_eq!(first["articles"][0]["kind"], "rumor");
        assert!(text(&get(&dir, "/newspaper.html")).contains("assets/newspaper-edit.js"));

        let changed = serde_json::json!({
            "id": "uvod", "version": first["version"], "title": "Hlas: Podhradi", "price": "dva groše",
            "articles": [{ "from": 0, "from_headline": "Mluví [[brother-anselm]]", "headline": "Nový titulek" }],
        });
        assert_eq!(post(&dir, "/api/issue", &changed.to_string()).status, 200);
        let file = fs::read_to_string(dir.join("newspaper/uvod.toml")).unwrap();
        assert!(
            file.contains("price = \"dva groše\"") && file.contains("Nový titulek"),
            "{file}"
        );
        assert!(!file.contains("segment"), "{file}");
        // The same form again: the file changed since, so it is refused.
        assert_eq!(post(&dir, "/api/issue", &changed.to_string()).status, 400);
        assert_eq!(
            post(&dir, "/api/issue", r#"{"id":"../x","title":"T"}"#).status,
            400
        );
        assert_eq!(
            post(&dir, "/api/issue/delete", r#"{"id":"../x"}"#).status,
            400
        );

        // An issue with an unknown link breaks the game; the page still shows it for fixing.
        let broken = serde_json::json!({
            "id": "zle", "create": true, "title": "Hlas",
            "articles": [{ "from": null, "headline": "H", "text": "[[nikdo]]" }],
        });
        assert_eq!(post(&dir, "/api/issue", &broken.to_string()).status, 200);
        let page = get(&dir, "/newspaper.html");
        assert_eq!(page.status, 200, "{}", text(&page));
        assert!(text(&page).contains("newspaper-edit.js"));
        assert_eq!(
            post(&dir, "/api/issue/delete", r#"{"id":"zle"}"#).status,
            200
        );

        assert_eq!(
            post(&dir, "/api/issue/delete", r#"{"id":"uvod"}"#).status,
            200
        );
        assert!(!dir.join("newspaper/uvod.toml").exists());
        assert_eq!(
            post(&dir, "/api/issue/delete", r#"{"id":"uvod"}"#).status,
            400
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pictures_are_uploaded_without_overwriting_and_served() {
        let dir = game_dir("images");
        let first = upload(&dir, "krypta.png", PNG);
        assert_eq!(first.status, 200, "{}", text(&first));
        assert!(text(&first).contains("\"images/krypta.png\""));
        let again = upload(&dir, "krypta.png", PNG);
        assert!(
            text(&again).contains("\"images/krypta-2.png\""),
            "{}",
            text(&again)
        );
        assert_eq!(fs::read(dir.join("images/krypta.png")).unwrap(), PNG);
        let mut jpeg_bytes = vec![0xFF, 0xD8, 0xFF, 0xE0];
        jpeg_bytes.resize(200, 0);
        let jpeg = upload(&dir, "snimek.jpg", &jpeg_bytes);
        assert_eq!(jpeg.status, 200, "{}", text(&jpeg));
        assert_eq!(
            upload(&dir, "kratky.jpg", &jpeg_bytes[..20]).status,
            400,
            "too short"
        );
        assert_eq!(
            upload(&dir, "hlava.png", &PNG[..8]).status,
            400,
            "signature only"
        );
        for (name, data) in [
            ("../x.png", PNG),
            ("Krypta.png", PNG),
            ("krypta.gif", PNG),
            ("krypta.jpg", PNG),
            ("text.png", b"<svg>".as_slice()),
            ("", PNG),
        ] {
            assert_eq!(upload(&dir, name, data).status, 400, "{name}");
        }
        let served = get(&dir, "/images/krypta.png");
        assert_eq!((served.status, served.content_type), (200, "image/png"));
        assert_eq!(get(&dir, "/images/snimek.jpg").content_type, "image/jpeg");
        assert_eq!(get(&dir, "/images/../game.toml").status, 404);
        assert_eq!(get(&dir, "/images/nic.png").status, 404);
        let list: serde_json::Value =
            serde_json::from_slice(&get(&dir, "/api/issues").body).unwrap();
        assert_eq!(
            list["images"],
            serde_json::json!([
                "images/krypta-2.png",
                "images/krypta.png",
                "images/snimek.jpg"
            ])
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_body_over_the_limit_is_refused_not_cut() {
        assert_eq!(read_body(&b"abcd"[..], 4).unwrap(), b"abcd");
        assert!(read_body(&b"abcde"[..], 4).is_err());
        assert_eq!(read_body(&[0u8; 0][..], 4).unwrap(), Vec::<u8>::new());
        assert!(is_local_host("localhost:7878") && is_local_host("127.0.0.1"));
        assert!(!is_local_host("evil.example:7878") && !is_local_host("localhost.evil"));
    }

    #[test]
    fn serves_the_writing_page() {
        let dir = game_dir("writing-page");
        let r = get(&dir, "/writing");
        assert_eq!(r.status, 200);
        assert!(
            r.content_type.starts_with("text/html"),
            "{}",
            r.content_type
        );
        assert_eq!(get(&dir, "/assets/writing.js").status, 200);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lists_no_drafts_for_a_game_without_any() {
        let dir = game_dir("drafts-empty");
        let r = get(&dir, "/api/drafts");
        assert_eq!(r.status, 200, "{}", text(&r));
        assert_eq!(json(&r), serde_json::json!({ "ok": true, "result": [] }));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn creates_a_draft_from_a_pasted_reply_and_reports_it() {
        let dir = game_dir("drafts-new");
        let r = post(
            &dir,
            "/api/drafts",
            &pray_reply("Ranní modlitba", "Přidej modlitbu.", ""),
        );
        assert_eq!(r.status, 200, "{}", text(&r));
        assert_eq!(
            json(&r),
            serde_json::json!({ "ok": true, "result": "ranni-modlitba" })
        );
        assert!(
            !dir.join("actions/pray.toml").exists(),
            "the game is untouched"
        );

        let list = json(&get(&dir, "/api/drafts"));
        assert_eq!(list["result"][0]["topic"], "ranni-modlitba");
        assert_eq!(list["result"][0]["title"], "Ranní modlitba");
        assert_eq!(list["result"][0]["status"], "idea");
        // An empty writer is saved as a pasted answer.
        assert_eq!(list["result"][0]["writer"], "pasted");

        let report = get(&dir, "/api/drafts/ranni-modlitba");
        assert_eq!(report.status, 200, "{}", text(&report));
        let report = json(&report)["result"].clone();
        assert_eq!(report["changes"][0]["path"], "actions/pray.toml");
        assert_eq!(report["changes"][0]["kind"], "new");
        assert_eq!(report["changes"][0]["stale"], false);
        assert_eq!(report["outcome"]["errors"], 0);
        let chat = report["chat"].as_str().unwrap();
        assert!(
            chat.starts_with("<!-- turn: author -->\nPřidej modlitbu."),
            "{chat}"
        );
        assert!(
            chat.contains("<!-- turn: pasted -->\nPřidal jsem modlitbu."),
            "{chat}"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refuses_replies_that_cannot_be_drafts() {
        let dir = game_dir("drafts-bad");
        let escape = serde_json::json!({ "title": "x", "reply": "```toml file=../x.toml\n```" });
        let r = post(&dir, "/api/drafts", &escape.to_string());
        assert_eq!(r.status, 400);
        assert_eq!(json(&r)["ok"], false);
        let no_title = serde_json::json!({ "reply": "jen text" });
        assert_eq!(post(&dir, "/api/drafts", &no_title.to_string()).status, 400);
        assert_eq!(post(&dir, "/api/drafts", r#"{"title":"x"}"#).status, 400);
        assert_eq!(post(&dir, "/api/drafts", "not json").status, 400);
        assert!(!dir.join("drafts").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refuses_unknown_or_badly_named_drafts() {
        let dir = game_dir("drafts-unknown");
        assert_eq!(get(&dir, "/api/drafts/nothing-here").status, 400);
        assert_eq!(get(&dir, "/api/drafts/..%2Fgame").status, 400);
        assert_eq!(get(&dir, "/api/drafts/../game.toml").status, 400);
        let reply = pray_reply("", "", "plot");
        assert_eq!(
            post(&dir, "/api/drafts/nothing-here/reply", &reply).status,
            400
        );
        assert_eq!(
            post(&dir, "/api/drafts/nothing-here/apply", "{}").status,
            400
        );
        assert_eq!(post(&dir, "/api/drafts/../x/reply", &reply).status, 404);
        assert_eq!(post(&dir, "/api/drafts/nothing-here", "{}").status, 404);
        assert_eq!(
            post(&dir, "/api/drafts/nothing-here/delete", "{}").status,
            404
        );
        assert!(!dir.join("drafts").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn revises_a_draft_with_a_reply() {
        let dir = game_dir("drafts-reply");
        post(&dir, "/api/drafts", &pray_reply("Modlitba", "", "plot"));
        let r = post(
            &dir,
            "/api/drafts/modlitba/reply",
            &pray_reply("", "Ještě jednou?", "voice"),
        );
        assert_eq!(r.status, 200, "{}", text(&r));
        assert_eq!(json(&r)["result"], "modlitba");
        let list = json(&get(&dir, "/api/drafts"));
        assert_eq!(list["result"].as_array().unwrap().len(), 1);
        let chat = json(&get(&dir, "/api/drafts/modlitba"))["result"]["chat"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            chat.contains("<!-- turn: author -->\nJeště jednou?\n\n<!-- turn: voice -->"),
            "{chat}"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn applies_a_draft_into_the_game() {
        let dir = game_dir("drafts-apply");
        post(&dir, "/api/drafts", &pray_reply("Modlitba", "", "plot"));
        let r = post(&dir, "/api/drafts/modlitba/apply", "{}");
        assert_eq!(r.status, 200, "{}", text(&r));
        assert_eq!(json(&r)["result"]["errors"], 0);
        let file = fs::read_to_string(dir.join("actions/pray.toml")).unwrap();
        assert!(file.contains("Modlitba za úsvit"), "{file}");
        assert_eq!(
            json(&get(&dir, "/api/drafts"))["result"][0]["status"],
            "applied"
        );
        // Applying again is refused.
        assert_eq!(post(&dir, "/api/drafts/modlitba/apply", "{}").status, 400);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn applies_new_warnings_only_when_accepted() {
        let dir = game_dir("drafts-warn");
        let body = serde_json::json!({
            "title": "Poznámky",
            "reply": "Poznámky.\n```toml file=notes.toml\na = 1\n```\n",
        });
        post(&dir, "/api/drafts", &body.to_string());
        let r = post(
            &dir,
            "/api/drafts/poznamky/apply",
            r#"{"accept_warnings":false}"#,
        );
        assert_eq!(r.status, 400, "{}", text(&r));
        assert!(json(&r)["error"].as_str().unwrap().contains("warning"));
        assert!(!dir.join("notes.toml").exists());
        let r = post(
            &dir,
            "/api/drafts/poznamky/apply",
            r#"{"accept_warnings":true}"#,
        );
        assert_eq!(r.status, 200, "{}", text(&r));
        assert!(dir.join("notes.toml").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn changes_the_status_of_a_draft() {
        let dir = game_dir("drafts-status");
        post(&dir, "/api/drafts", &pray_reply("Modlitba", "", "plot"));
        let r = post(
            &dir,
            "/api/drafts/modlitba/status",
            r#"{"status":"rejected"}"#,
        );
        assert_eq!(r.status, 200, "{}", text(&r));
        assert_eq!(
            json(&get(&dir, "/api/drafts"))["result"][0]["status"],
            "rejected"
        );
        // A rejected draft takes no replies and cannot be applied.
        assert_eq!(
            post(
                &dir,
                "/api/drafts/modlitba/reply",
                &pray_reply("", "", "plot")
            )
            .status,
            400
        );
        assert_eq!(post(&dir, "/api/drafts/modlitba/apply", "{}").status, 400);
        assert_eq!(
            post(&dir, "/api/drafts/modlitba/status", r#"{"status":"idea"}"#).status,
            200
        );
        assert_eq!(
            json(&get(&dir, "/api/drafts"))["result"][0]["status"],
            "idea"
        );
        assert_eq!(
            post(&dir, "/api/drafts/modlitba/status", r#"{"status":"done"}"#).status,
            400
        );
        assert_eq!(post(&dir, "/api/drafts/modlitba/status", "{}").status, 400);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refuses_draft_posts_without_the_header() {
        let dir = game_dir("drafts-token");
        let without = |url: &str, body: &str| {
            handle(
                &dir,
                &Request {
                    method: "POST".into(),
                    url: url.into(),
                    host: Some("localhost:7878".into()),
                    body: body.into(),
                    ..Request::default()
                },
            )
        };
        assert_eq!(
            without("/api/drafts", &pray_reply("Modlitba", "", "plot")).status,
            403
        );
        assert!(!dir.join("drafts").exists());
        post(&dir, "/api/drafts", &pray_reply("Modlitba", "", "plot"));
        let reply = pray_reply("", "", "plot");
        assert_eq!(without("/api/drafts/modlitba/reply", &reply).status, 403);
        assert_eq!(
            without("/api/drafts/modlitba/apply", r#"{"accept_warnings":true}"#).status,
            403
        );
        assert_eq!(
            without("/api/drafts/modlitba/status", r#"{"status":"rejected"}"#).status,
            403
        );
        assert!(!dir.join("actions/pray.toml").exists());
        assert_eq!(
            json(&get(&dir, "/api/drafts"))["result"][0]["status"],
            "idea"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    // ---------- writers and asking them ----------

    #[test]
    fn lists_writers_language_and_ai_for_a_game_without_world() {
        let dir = game_dir("writers-list");
        assert_eq!(world_dir(&dir), None, "a world/ above the temp folder");
        let r = get(&dir, "/api/writers");
        assert_eq!(r.status, 200, "{}", text(&r));
        let v = json(&r);
        assert_eq!(v["ok"], true);
        assert_eq!(v["title"], "Ztracené opatství");
        assert_eq!(v["language"], "cs");
        // The page sends this as the request for the later turns of a round.
        assert_eq!(v["round_note"], writers::ROUND_NOTE);
        let ids: Vec<&str> = v["writers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["id"].as_str().unwrap())
            .collect();
        assert!(ids.contains(&"plot") && ids.contains(&"balance"), "{ids:?}");
        assert!(!ids.contains(&"lore"), "{ids:?}");
        let balance = v["writers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["id"] == "balance")
            .unwrap();
        assert_eq!(balance["kind"], "critic");
        assert_eq!(balance["name"], "Vyváženost");
        assert!(
            ["claude", "api", "none"].contains(&v["ai"]["backend"].as_str().unwrap()),
            "{v}"
        );
        assert_eq!(v["ai"]["models"][0][0], ai::MODELS[0].0);
        assert_eq!(
            v["ai"]["models"].as_array().unwrap().len(),
            ai::MODELS.len()
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lists_english_and_no_title_when_the_game_cannot_be_read() {
        let dir = game_dir("writers-broken");
        fs::write(dir.join("game.toml"), "[game\n").unwrap();
        let v = json(&get(&dir, "/api/writers"));
        assert_eq!(v["title"], "");
        assert_eq!(v["language"], "en");
        assert_ne!(v["writers"].as_array().unwrap().len(), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn finds_the_world_canon_in_a_folder_above_the_game() {
        let root =
            std::env::temp_dir().join(format!("larpidarium-serve-world-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let game = root.join("games/abbey");
        fs::create_dir_all(&game).unwrap();
        fs::create_dir_all(root.join("world")).unwrap();
        // A world/ without README.md does not count.
        assert_eq!(world_dir(&game), None);
        fs::write(root.join("world/README.md"), "# Svět\n").unwrap();
        let found = world_dir(&game).unwrap();
        assert_eq!(
            fs::canonicalize(found).unwrap(),
            fs::canonicalize(root.join("world")).unwrap()
        );
        // Only the `claude` command can read the canon, so only then is the lore critic offered.
        let ids = |b: &ai::Backend| -> Vec<String> {
            offered(&game, b).into_iter().map(|w| w.id).collect()
        };
        assert!(ids(&ai::Backend::Claude("/bin/claude".into())).contains(&"lore".to_owned()));
        assert!(!ids(&ai::Backend::Api("k".into())).contains(&"lore".to_owned()));
        assert!(!ids(&ai::Backend::None).contains(&"lore".to_owned()));
        let v = json(&get(&game, "/api/writers"));
        assert!(
            !v["writers"]
                .as_array()
                .unwrap()
                .iter()
                .any(|w| w["id"] == "lore"),
            "tests run without a backend: {v}"
        );
        fs::remove_dir_all(root).unwrap();
    }

    fn prompt_of(r: &Response) -> String {
        assert_eq!(r.status, 200, "{}", text(r));
        json(r)["prompt"].as_str().unwrap().to_owned()
    }

    #[test]
    fn the_prompt_carries_the_rules_of_the_games_kind() {
        let dir = game_dir("prompt-kind");
        let body = serde_json::json!({ "writer": "plot", "request": "Ahoj" }).to_string();
        assert!(!prompt_of(&post(&dir, "/api/prompt", &body)).contains("## This game is"));
        let game = fs::read_to_string(dir.join("game.toml")).unwrap();
        let game = game.replacen("[game]\n", "[game]\nkind = \"evzentura\"\n", 1);
        fs::write(dir.join("game.toml"), game).unwrap();
        let p = prompt_of(&post(&dir, "/api/prompt", &body));
        assert!(p.contains("## This game is an Evžentura"), "{}", &p[..400]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn makes_a_prompt_for_a_new_draft() {
        let dir = game_dir("prompt-new");
        let body = serde_json::json!({ "writer": "plot", "topic": "", "request": "Přidej tajemství řádu." });
        let p = prompt_of(&post(&dir, "/api/prompt", &body.to_string()));
        assert!(p.starts_with("# You are: Plot"), "{}", &p[..80]);
        assert!(p.contains("````toml file=game.toml\n"));
        assert!(p.contains("Ztracené opatství"));
        assert!(p.trim_end().ends_with("Přidej tajemství řádu."));
        assert!(!p.contains("## The draft so far"));
        assert!(!p.contains("<chat>"));
        assert!(!dir.join("drafts").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn makes_a_prompt_with_the_draft_files_and_chat_of_a_topic() {
        let dir = game_dir("prompt-topic");
        post(
            &dir,
            "/api/drafts",
            &pray_reply("Modlitba", "Přidej modlitbu v kůru.", "plot"),
        );
        let body =
            serde_json::json!({ "writer": "voice", "topic": "modlitba", "request": "Zkrať ji." });
        let p = prompt_of(&post(&dir, "/api/prompt", &body.to_string()));
        let order = [
            "## The draft so far",
            "````toml file=actions/pray.toml\n[action]",
            "Modlitba za úsvit",
            "<chat>\n<!-- turn: author -->\nPřidej modlitbu v kůru.",
            "<!-- turn: plot -->\nPřidal jsem modlitbu.",
            "## The author's request\n\nZkrať ji.",
        ];
        let mut at = 0;
        for part in order {
            let found = p[at..]
                .find(part)
                .unwrap_or_else(|| panic!("{part} after {at}"));
            at += found + part.len();
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refuses_a_prompt_with_an_empty_request() {
        let dir = game_dir("prompt-empty");
        let body = serde_json::json!({ "writer": "plot", "request": "  \n " });
        let r = post(&dir, "/api/prompt", &body.to_string());
        assert_eq!(r.status, 400, "{}", text(&r));
        assert_eq!(json(&r)["ok"], false);
        assert_eq!(
            post(&dir, "/api/prompt", r#"{"writer":"plot"}"#).status,
            400
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refuses_a_prompt_for_an_unknown_writer() {
        let dir = game_dir("prompt-writer");
        // `lore` exists, but only with the world canon, which this game has not.
        for writer in ["nobody", "lore", "", "author"] {
            let body = serde_json::json!({ "writer": writer, "request": "Ahoj" });
            let r = post(&dir, "/api/prompt", &body.to_string());
            assert_eq!(r.status, 400, "{writer}: {}", text(&r));
            assert!(
                json(&r)["error"]
                    .as_str()
                    .unwrap()
                    .contains("unknown writer"),
                "{writer}"
            );
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refuses_a_prompt_for_an_unknown_or_invalid_topic() {
        let dir = game_dir("prompt-topic-bad");
        for topic in ["nothing-here", "../game", "Velký", "a/b"] {
            let body = serde_json::json!({ "writer": "plot", "topic": topic, "request": "Ahoj" });
            let r = post(&dir, "/api/prompt", &body.to_string());
            assert_eq!(r.status, 400, "{topic}: {}", text(&r));
            assert_eq!(json(&r)["ok"], false, "{topic}");
        }
        assert!(!dir.join("drafts").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refuses_prompts_and_asks_without_the_header() {
        let dir = game_dir("prompt-token");
        let body = serde_json::json!({ "writer": "plot", "request": "Ahoj" }).to_string();
        for url in ["/api/prompt", "/api/ask"] {
            let r = handle(
                &dir,
                &Request {
                    method: "POST".into(),
                    url: url.into(),
                    host: Some("localhost:7878".into()),
                    body: body.clone(),
                    ..Request::default()
                },
            );
            assert_eq!(r.status, 403, "{url}");
        }
        fs::remove_dir_all(dir).unwrap();
    }

    /// A stand-in for `claude` that saves its stdin next to itself and answers `answer` as
    /// `claude -p --output-format json` would.
    #[cfg(unix)]
    fn fake_claude(dir: &Path, answer: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt as _;
        let bin = dir.with_extension("bin");
        let _ = fs::remove_dir_all(&bin);
        fs::create_dir_all(&bin).unwrap();
        let out = serde_json::json!({ "type": "result", "is_error": false, "result": answer });
        fs::write(bin.join("out"), out.to_string()).unwrap();
        let script = bin.join("claude");
        fs::write(
            &script,
            format!(
                "#!/bin/sh\ncat > \"{d}/stdin\"\ncat \"{d}/out\"\n",
                d = bin.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        script
    }

    /// What the fake `claude` got on stdin, if it ran.
    #[cfg(unix)]
    fn fake_stdin(script: &Path) -> Option<String> {
        fs::read_to_string(script.with_file_name("stdin")).ok()
    }

    #[cfg(unix)]
    fn cleanup(dir: &Path, script: &Path) {
        let _ = fs::remove_dir_all(script.parent().unwrap());
        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    const PRAY_ANSWER: &str = "Přidal jsem modlitbu.\n\n```toml file=actions/pray.toml\n[action]\n\
                               segment = \"night\"\ntitle = \"Modlitba za úsvit\"\nowners = [\"brother-anselm\"]\n\
                               text = \"Bratr se modlí v kůru.\"\n```\n";

    #[cfg(unix)]
    fn ask_body(writer: &str, topic: &str, title: &str, request: &str) -> String {
        serde_json::json!({ "writer": writer, "topic": topic, "title": title, "request": request })
            .to_string()
    }

    #[cfg(unix)]
    #[test]
    fn saves_a_writers_answer_as_a_new_draft() {
        let dir = game_dir("ask-new");
        let script = fake_claude(&dir, PRAY_ANSWER);
        let r = ask_writer(
            &dir,
            &ask_body("plot", "", "Ranní modlitba", "Přidej modlitbu."),
            &ai::Backend::Claude(script.clone()),
        );
        assert_eq!(r.status, 200, "{}", text(&r));
        assert_eq!(
            json(&r),
            serde_json::json!({ "ok": true, "result": "ranni-modlitba" })
        );
        let draft = dir.join("drafts/ranni-modlitba");
        let file = fs::read_to_string(draft.join("files/actions/pray.toml")).unwrap();
        assert!(file.contains("Modlitba za úsvit"), "{file}");
        assert!(
            !dir.join("actions/pray.toml").exists(),
            "the game is untouched"
        );
        let chat = fs::read_to_string(draft.join("chat.md")).unwrap();
        assert_eq!(
            chat,
            "<!-- turn: author -->\nPřidej modlitbu.\n\n\
             <!-- turn: plot -->\nPřidal jsem modlitbu.\n\nFiles: actions/pray.toml\n\n"
        );
        let list = json(&get(&dir, "/api/drafts"));
        assert_eq!(list["result"][0]["writer"], "plot");
        assert_eq!(list["result"][0]["title"], "Ranní modlitba");
        // The writer got the prompt the copy-and-paste path would give.
        let sent = fake_stdin(&script).unwrap();
        assert!(sent.starts_with("# You are: Plot"), "{}", &sent[..80]);
        assert!(sent.trim_end().ends_with("Přidej modlitbu."));
        cleanup(&dir, &script);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_files_from_a_critic_and_returns_the_answer() {
        let dir = game_dir("ask-critic");
        let script = fake_claude(&dir, PRAY_ANSWER);
        let r = ask_writer(
            &dir,
            &ask_body("balance", "", "Rozbor", "Zhodnoť hru."),
            &ai::Backend::Claude(script.clone()),
        );
        assert_eq!(r.status, 400, "{}", text(&r));
        let v = json(&r);
        assert_eq!(v["ok"], false);
        assert!(v["error"].as_str().unwrap().contains("only reviews"), "{v}");
        assert_eq!(v["answer"], PRAY_ANSWER);
        assert!(!dir.join("drafts").exists());
        cleanup(&dir, &script);
    }

    #[cfg(unix)]
    #[test]
    fn saves_a_critics_answer_without_files() {
        let dir = game_dir("ask-critic-ok");
        let answer = "## Nálezy\n\nInspektor Hugo nemá v noci co dělat.";
        let script = fake_claude(&dir, answer);
        let r = ask_writer(
            &dir,
            &ask_body("balance", "", "Rozbor", "Zhodnoť hru."),
            &ai::Backend::Claude(script.clone()),
        );
        assert_eq!(r.status, 200, "{}", text(&r));
        let topic = json(&r)["result"].as_str().unwrap().to_owned();
        let chat = fs::read_to_string(dir.join("drafts").join(&topic).join("chat.md")).unwrap();
        assert!(chat.contains("<!-- turn: balance -->\n## Nálezy"), "{chat}");
        assert!(!chat.contains("Files:"), "{chat}");
        cleanup(&dir, &script);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_an_answer_with_a_path_outside_the_game_and_returns_it() {
        let dir = game_dir("ask-bad-path");
        let answer = "Tady.\n```toml file=../x.toml\nx = 1\n```\n";
        let script = fake_claude(&dir, answer);
        let r = ask_writer(
            &dir,
            &ask_body("plot", "", "Únik", "Zkus to."),
            &ai::Backend::Claude(script.clone()),
        );
        assert_eq!(r.status, 400, "{}", text(&r));
        let v = json(&r);
        assert_eq!(v["answer"], answer);
        assert!(v["error"].as_str().unwrap().contains("../x.toml"), "{v}");
        assert!(!dir.join("drafts").exists());
        assert!(!dir.with_file_name("x.toml").exists());
        cleanup(&dir, &script);
    }

    #[test]
    fn refuses_to_ask_without_an_ai() {
        let dir = game_dir("ask-none");
        let r = ask_writer(
            &dir,
            &serde_json::json!({ "writer": "plot", "title": "X", "request": "Ahoj" }).to_string(),
            &ai::Backend::None,
        );
        assert_eq!(r.status, 400, "{}", text(&r));
        let v = json(&r);
        assert_eq!(v["ok"], false);
        assert_eq!(v.get("answer"), None);
        assert!(!dir.join("drafts").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refuses_before_asking_what_could_not_be_saved() {
        let dir = game_dir("ask-precheck");
        let ask = |body: serde_json::Value| ask_writer(&dir, &body.to_string(), &ai::Backend::None);
        let untitled = ask(serde_json::json!({ "writer": "plot", "request": "Ahoj" }));
        assert!(
            text(&untitled).contains("needs a title"),
            "{}",
            text(&untitled)
        );
        post(&dir, "/api/drafts", &pray_reply("Modlitba", "", "plot"));
        post(
            &dir,
            "/api/drafts/modlitba/status",
            r#"{"status":"rejected"}"#,
        );
        let closed =
            ask(serde_json::json!({ "writer": "plot", "topic": "modlitba", "request": "Znovu" }));
        assert!(
            text(&closed).contains("not an open idea"),
            "{}",
            text(&closed)
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn refuses_an_unknown_model_without_running_claude() {
        let dir = game_dir("ask-model");
        let script = fake_claude(&dir, PRAY_ANSWER);
        let body = serde_json::json!({
            "writer": "plot", "title": "X", "request": "Ahoj", "model": "gpt-4"
        });
        let r = ask_writer(
            &dir,
            &body.to_string(),
            &ai::Backend::Claude(script.clone()),
        );
        assert_eq!(r.status, 400, "{}", text(&r));
        assert!(
            json(&r)["error"]
                .as_str()
                .unwrap()
                .contains("unknown model"),
            "{}",
            text(&r)
        );
        assert_eq!(fake_stdin(&script), None);
        assert!(!dir.join("drafts").exists());
        cleanup(&dir, &script);
    }

    #[cfg(unix)]
    #[test]
    fn passes_a_chosen_model_to_claude() {
        let dir = game_dir("ask-model-ok");
        let script = fake_claude(&dir, "Jen poznámka.");
        let bin = script.parent().unwrap();
        // Record the arguments too.
        fs::write(
            &script,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"{d}/args\"\ncat > \"{d}/stdin\"\ncat \"{d}/out\"\n",
                d = bin.display()
            ),
        )
        .unwrap();
        let body = serde_json::json!({
            "writer": "plot", "title": "X", "request": "Ahoj", "model": ai::MODELS[1].0
        });
        let r = ask_writer(
            &dir,
            &body.to_string(),
            &ai::Backend::Claude(script.clone()),
        );
        assert_eq!(r.status, 200, "{}", text(&r));
        let args = fs::read_to_string(bin.join("args")).unwrap();
        assert!(
            args.contains(&format!("--model\n{}\n", ai::MODELS[1].0)),
            "{args}"
        );
        // There is no world canon here, so no folder is opened and no tools are given.
        assert!(!args.contains("--add-dir"), "{args}");
        cleanup(&dir, &script);
    }

    #[cfg(unix)]
    #[test]
    fn every_writer_may_read_the_world_canon_through_claude() {
        let dir = game_dir("ask-world");
        fs::create_dir_all(dir.join("world")).unwrap();
        fs::write(dir.join("world/README.md"), "# Svět\n").unwrap();
        let script = fake_claude(&dir, "Jen poznámka.");
        let bin = script.parent().unwrap();
        fs::write(
            &script,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"{d}/args\"\ncat > \"{d}/stdin\"\ncat \"{d}/out\"\n",
                d = bin.display()
            ),
        )
        .unwrap();
        let body = serde_json::json!({ "writer": "plot", "title": "X", "request": "Ahoj" });
        let r = ask_writer(
            &dir,
            &body.to_string(),
            &ai::Backend::Claude(script.clone()),
        );
        assert_eq!(r.status, 200, "{}", text(&r));
        let args = fs::read_to_string(bin.join("args")).unwrap();
        let world = world_dir(&dir).unwrap();
        assert!(
            args.contains(&format!(
                "--tools\nRead,Grep,Glob\n--add-dir\n{}\n",
                world.display()
            )),
            "{args}"
        );
        let prompt = fs::read_to_string(bin.join("stdin")).unwrap();
        assert!(prompt.contains("never copy"), "{prompt}");
        cleanup(&dir, &script);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_an_empty_request_without_running_claude() {
        let dir = game_dir("ask-empty");
        let script = fake_claude(&dir, PRAY_ANSWER);
        let r = ask_writer(
            &dir,
            &ask_body("plot", "", "X", "   "),
            &ai::Backend::Claude(script.clone()),
        );
        assert_eq!(r.status, 400, "{}", text(&r));
        assert_eq!(fake_stdin(&script), None);
        let r = ask_writer(
            &dir,
            &ask_body("nobody", "", "X", "Ahoj"),
            &ai::Backend::Claude(script.clone()),
        );
        assert_eq!(r.status, 400, "{}", text(&r));
        assert_eq!(fake_stdin(&script), None);
        cleanup(&dir, &script);
    }

    #[cfg(unix)]
    #[test]
    fn continues_an_existing_topic_and_sends_its_draft_and_chat() {
        let dir = game_dir("ask-continue");
        post(
            &dir,
            "/api/drafts",
            &pray_reply("Modlitba", "První otázka k modlitbě.", "plot"),
        );
        let answer = "Zkrátil jsem ji.\n\n```toml file=actions/pray.toml\n[action]\n\
                      segment = \"night\"\ntitle = \"Krátká modlitba\"\nowners = [\"brother-anselm\"]\n\
                      text = \"Bratr se krátce modlí.\"\n```\n";
        let script = fake_claude(&dir, answer);
        let r = ask_writer(
            &dir,
            &ask_body("voice", "modlitba", "ignorováno", "Zkrať ji."),
            &ai::Backend::Claude(script.clone()),
        );
        assert_eq!(r.status, 200, "{}", text(&r));
        assert_eq!(json(&r)["result"], "modlitba");
        let list = json(&get(&dir, "/api/drafts"));
        assert_eq!(list["result"].as_array().unwrap().len(), 1);
        assert_eq!(list["result"][0]["title"], "Modlitba");
        let draft = dir.join("drafts/modlitba");
        let file = fs::read_to_string(draft.join("files/actions/pray.toml")).unwrap();
        assert!(file.contains("Krátká modlitba"), "{file}");
        let chat = fs::read_to_string(draft.join("chat.md")).unwrap();
        let order = [
            "<!-- turn: author -->\nPrvní otázka k modlitbě.",
            "<!-- turn: plot -->\nPřidal jsem modlitbu.",
            "<!-- turn: author -->\nZkrať ji.",
            "<!-- turn: voice -->\nZkrátil jsem ji.",
        ];
        let mut at = 0;
        for part in order {
            let found = chat[at..]
                .find(part)
                .unwrap_or_else(|| panic!("{part} after {at} in {chat}"));
            at += found + part.len();
        }
        let sent = fake_stdin(&script).unwrap();
        assert!(sent.contains("## The draft so far"), "draft not sent");
        assert!(
            sent.contains("Modlitba za úsvit"),
            "old draft file not sent"
        );
        assert!(sent.contains("První otázka k modlitbě."), "chat not sent");
        cleanup(&dir, &script);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_to_continue_an_unknown_topic_without_running_claude() {
        let dir = game_dir("ask-unknown-topic");
        let script = fake_claude(&dir, PRAY_ANSWER);
        let r = ask_writer(
            &dir,
            &ask_body("plot", "nothing-here", "", "Ahoj"),
            &ai::Backend::Claude(script.clone()),
        );
        assert_eq!(r.status, 400, "{}", text(&r));
        assert_eq!(fake_stdin(&script), None);
        assert!(!dir.join("drafts").exists());
        cleanup(&dir, &script);
    }

    #[test]
    fn refuses_to_mark_a_draft_applied_by_its_status() {
        let dir = game_dir("status-applied");
        post(&dir, "/api/drafts", &pray_reply("Modlitba", "", "plot"));
        let r = post(
            &dir,
            "/api/drafts/modlitba/status",
            r#"{"status":"applied"}"#,
        );
        assert_eq!(r.status, 400, "{}", text(&r));
        assert_eq!(json(&r)["ok"], false);
        assert_eq!(
            json(&get(&dir, "/api/drafts"))["result"][0]["status"],
            "idea"
        );
        assert!(!dir.join("actions/pray.toml").exists());
        // It can still be applied for real afterwards.
        assert_eq!(post(&dir, "/api/drafts/modlitba/apply", "{}").status, 200);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refuses_a_pasted_critic_answer_with_files() {
        let dir = game_dir("paste-critic");
        let r = post(
            &dir,
            "/api/drafts",
            &pray_reply("Rozbor", "Zhodnoť.", "balance"),
        );
        assert_eq!(r.status, 400, "{}", text(&r));
        assert!(
            json(&r)["error"].as_str().unwrap().contains("only reviews"),
            "{}",
            text(&r)
        );
        assert!(!dir.join("drafts").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saves_a_paste_for_an_unknown_writer_as_pasted() {
        let dir = game_dir("paste-unknown");
        for (title, writer) in [("Jedna", "nobody"), ("Dvě", "author"), ("Tři", " ")] {
            let r = post(&dir, "/api/drafts", &pray_reply(title, "Otázka", writer));
            assert_eq!(r.status, 200, "{writer}: {}", text(&r));
            let topic = json(&r)["result"].as_str().unwrap().to_owned();
            let report = json(&get(&dir, &format!("/api/drafts/{topic}")))["result"].clone();
            assert_eq!(report["meta"]["writer"], "pasted", "{writer}");
            let chat = report["chat"].as_str().unwrap();
            assert!(chat.contains("<!-- turn: pasted -->"), "{chat}");
            assert_eq!(chat.matches("<!-- turn: author -->").count(), 1, "{chat}");
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saves_a_paste_for_a_known_writer_under_its_name() {
        let dir = game_dir("paste-known");
        let r = post(&dir, "/api/drafts", &pray_reply("Hlas", "", " voice "));
        assert_eq!(r.status, 200, "{}", text(&r));
        assert_eq!(
            json(&get(&dir, "/api/drafts"))["result"][0]["writer"],
            "voice"
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
