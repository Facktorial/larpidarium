//! Asking an AI writer: through the `claude` command (Claude Code login), through the Claude API
//! with the author's own key, or not at all (the writing page then offers copy and paste).
//!
//! Every backend gets the same prompt and returns the answer as text; `drafts::parse_reply`
//! reads it the same way as a pasted answer.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};

/// Models the writing page offers, as (API model id, name). The first is the default.
pub(crate) const MODELS: [(&str, &str); 2] = [
    ("claude-sonnet-5-5", "Sonnet 5.5"),
    ("claude-opus-5-5", "Opus 5.5"),
];

/// The Messages API endpoint.
const API_URL: &str = "https://api.anthropic.com/v1/messages";

/// API version sent with every request.
const API_VERSION: &str = "2026-10-21";

/// Beta for `fallbacks`: a declined request is answered by a fallback model instead.
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

/// Longest answer, in tokens. Writers return whole files, so allow plenty.
const MAX_TOKENS: u32 = 16_000;

/// How long one answer may take.
const TIMEOUT: Duration = Duration::from_secs(600);

/// How the writing page reaches an AI.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Backend {
    /// The `claude` command at this path (uses the author's Claude Code login).
    Claude(PathBuf),
    /// The Claude API with this key.
    Api(String),
    /// Neither: copy and paste only.
    None,
}

/// Shows the kind and the program, never the API key.
impl std::fmt::Debug for Backend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Claude(p) => write!(f, "Claude({})", p.display()),
            Self::Api(_) => f.write_str("Api(<key>)"),
            Self::None => f.write_str("None"),
        }
    }
}

impl Backend {
    /// `"claude"`, `"api"` or `"none"`, for the writing page.
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Claude(_) => "claude",
            Self::Api(_) => "api",
            Self::None => "none",
        }
    }
}

/// Chooses the backend from the environment: `LARPIDARIUM_AI` (`claude`, `api` or `none`) if
/// set, else `claude` on `PATH`, else `ANTHROPIC_API_KEY`, else none.
pub(crate) fn detect() -> Backend {
    let var = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
    choose(
        var("LARPIDARIUM_AI").as_deref(),
        find_program("claude", var("PATH").as_deref()),
        // A key read from a `.env` file can end in `\r`, which no HTTP header accepts.
        var("ANTHROPIC_API_KEY").map(|k| k.trim().to_owned()),
    )
}

/// The choice behind [`detect`], from already-read values.
pub(crate) fn choose(
    wanted: Option<&str>,
    claude: Option<PathBuf>,
    key: Option<String>,
) -> Backend {
    match wanted {
        Some("none") => Backend::None,
        Some("api") => key.map_or(Backend::None, Backend::Api),
        Some("claude") => claude.map_or(Backend::None, Backend::Claude),
        _ => claude
            .map(Backend::Claude)
            .or_else(|| key.map(Backend::Api))
            .unwrap_or(Backend::None),
    }
}

/// The first executable file called `name` in the folders of `path` (a `PATH` value).
pub(crate) fn find_program(name: &str, path: Option<&str>) -> Option<PathBuf> {
    std::env::split_paths(path?)
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
}

/// Why an answer could not be had.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AiError(pub(crate) String);

impl std::fmt::Display for AiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn fail<T>(msg: impl Into<String>) -> Result<T, AiError> {
    Err(AiError(msg.into()))
}

/// One question for a writer.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Ask<'a> {
    /// The part that stays the same between turns: instructions, format, game. Cached by the API.
    pub(crate) prefix: &'a str,
    /// The part that changes: draft, conversation, request.
    pub(crate) suffix: &'a str,
    /// API model id, one of [`MODELS`].
    pub(crate) model: &'a str,
    /// The world canon folder the writer may read (only the `claude` command can).
    pub(crate) world: Option<&'a Path>,
}

/// What the writing page needs to know about the backend.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Info {
    /// `"claude"`, `"api"` or `"none"`.
    pub(crate) backend: &'static str,
    /// Offered models as (id, name).
    pub(crate) models: Vec<(&'static str, &'static str)>,
}

/// [`Info`] for `backend`.
pub(crate) fn info(backend: &Backend) -> Info {
    Info {
        backend: backend.kind(),
        models: MODELS.to_vec(),
    }
}

/// Asks the writer and returns the answer text.
///
/// # Errors
///
/// No backend, an unknown model, or a failed or refused request.
pub(crate) fn ask(backend: &Backend, q: &Ask<'_>) -> Result<String, AiError> {
    if !MODELS.iter().any(|(id, _)| *id == q.model) {
        return fail(format!("unknown model `{}`", q.model));
    }
    match backend {
        Backend::None => fail("no AI is set up: install Claude Code or set ANTHROPIC_API_KEY"),
        Backend::Claude(program) => run_claude(program, q),
        Backend::Api(key) => call_api(key, q),
    }
}

// ---------------------------------------------------------------------------------------------
// The `claude` command
// ---------------------------------------------------------------------------------------------

/// Arguments for `claude`: print mode, JSON result, no saved session, no MCP servers, and no
/// tools at all unless the writer may read the world canon (then only reading tools there).
pub(crate) fn claude_args(model: &str, world: Option<&Path>) -> Vec<String> {
    let mut args: Vec<String> = [
        "-p",
        "--output-format",
        "json",
        "--no-session-persistence",
        "--strict-mcp-config",
        "--setting-sources",
        "user",
        "--model",
        model,
    ]
    .map(str::to_owned)
    .to_vec();
    match world {
        Some(dir) => {
            args.extend([
                "--tools".into(),
                "Read,Grep,Glob".into(),
                "--add-dir".into(),
            ]);
            args.push(dir.display().to_string());
        }
        None => args.extend(["--tools".into(), String::new()]),
    }
    args
}

/// Reads the JSON that `claude -p --output-format json` prints.
///
/// # Errors
///
/// Output that is not that JSON, or a result marked as an error.
pub(crate) fn parse_claude_output(stdout: &str) -> Result<String, AiError> {
    let value: Value = serde_json::from_str(stdout.trim()).map_err(|e| {
        AiError(format!(
            "unexpected output from claude ({e}): {}",
            stdout.chars().take(300).collect::<String>()
        ))
    })?;
    let text = value
        .get("result")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if value
        .get("is_error")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return fail(format!("claude reported an error: {text}"));
    }
    if text.trim().is_empty() {
        return fail("claude gave an empty answer");
    }
    Ok(text.to_owned())
}

/// Runs `program` with the prompt on standard input. The prompt goes through stdin, not an
/// argument, because a game can be larger than one argument may be.
fn run_claude(program: &Path, q: &Ask<'_>) -> Result<String, AiError> {
    run_claude_with(program, q, TIMEOUT)
}

/// The prompt the `claude` command gets: the canon's place first when it may read it, so the
/// writer does not depend on the working directory.
pub(crate) fn claude_prompt(q: &Ask<'_>) -> String {
    let canon = q.world.map_or_else(String::new, |w| {
        format!(
            "The world canon is in the folder {} (read-only; README.md there is the index). \
             Look up facts and the spelling of names there whenever the text touches the world, \
             and don't invent canon. Use it only to stay consistent: never copy its passages \
             into game files, and don't reveal canon secrets the game does not already \
             contain.\n\n",
            w.display()
        )
    });
    format!("{canon}{}\n{}", q.prefix, q.suffix)
}

/// Runs `program` and waits at most `timeout`.
///
/// It runs in the world canon folder, or else in an empty folder of its own, and loads only the
/// author's user settings, so the CLAUDE.md, settings and hooks of whatever folder `serve` was
/// started in stay out. `ANTHROPIC_API_KEY` is not passed on, so `claude` uses the author's
/// Claude Code login, as `serve` says it does.
fn run_claude_with(program: &Path, q: &Ask<'_>, timeout: Duration) -> Result<String, AiError> {
    let workdir = if let Some(w) = q.world {
        w.to_path_buf()
    } else {
        let dir = std::env::temp_dir().join("larpidarium-claude");
        std::fs::create_dir_all(&dir)
            .map_err(|e| AiError(format!("cannot create {}: {e}", dir.display())))?;
        dir
    };
    let mut child = Command::new(program)
        .args(claude_args(q.model, q.world))
        .current_dir(&workdir)
        .env_remove("ANTHROPIC_API_KEY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| AiError(format!("cannot start {}: {e}", program.display())))?;
    // Feed stdin and drain stdout and stderr on their own threads, so a large prompt or answer
    // cannot fill a pipe and stall both sides.
    let prompt = claude_prompt(q);
    let stdin = child.stdin.take();
    let feeder =
        std::thread::spawn(move || stdin.map_or(Ok(()), |mut s| s.write_all(prompt.as_bytes())));
    let drain = |pipe: Option<Box<dyn std::io::Read + Send>>| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut p) = pipe {
                let _ = p.read_to_end(&mut buf);
            }
            String::from_utf8_lossy(&buf).into_owned()
        })
    };
    let out = drain(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn std::io::Read + Send>),
    );
    let err = drain(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn std::io::Read + Send>),
    );
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return fail(format!(
                    "claude did not answer within {} minutes",
                    timeout.as_secs() / 60
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Err(e) => return fail(format!("claude did not finish: {e}")),
        }
    };
    let stdout = out.join().unwrap_or_default();
    let stderr = err.join().unwrap_or_default();
    let fed = feeder.join().unwrap_or(Ok(()));
    if !status.success() && stdout.trim().is_empty() {
        return fail(format!("claude failed ({status}): {}", stderr.trim()));
    }
    if let Err(e) = fed
        && stdout.trim().is_empty()
    {
        return fail(format!(
            "cannot send the prompt to claude: {e}; {}",
            stderr.trim()
        ));
    }
    parse_claude_output(&stdout)
}

// ---------------------------------------------------------------------------------------------
// The Claude API
// ---------------------------------------------------------------------------------------------

/// The Messages API request: the stable prefix as a cached system block, the rest as the user's
/// message, and a fallback model if the request is declined.
pub(crate) fn api_body(q: &Ask<'_>) -> Value {
    json!({
        "model": q.model,
        "max_tokens": MAX_TOKENS,
        "system": [{
            "type": "text",
            "text": q.prefix,
            "cache_control": { "type": "ephemeral" },
        }],
        "messages": [{ "role": "user", "content": q.suffix }],
        "fallbacks": "default",
    })
}

/// Reads a Messages API response.
///
/// # Errors
///
/// An HTTP error (with the API's message), a declined request, an answer cut off at the token
/// limit, or one without text.
pub(crate) fn parse_api_response(status: u16, body: &Value) -> Result<String, AiError> {
    if !(200..300).contains(&status) {
        let message = body
            .pointer("/error/message")
            .and_then(Value::as_str)
            .unwrap_or("no details");
        let hint = match status {
            401 => " (check ANTHROPIC_API_KEY)",
            429 => " (too many requests; try again in a minute)",
            529 => " (the API is overloaded; try again later)",
            _ => "",
        };
        return fail(format!("the Claude API answered {status}: {message}{hint}"));
    }
    // Only a finished answer is kept; anything else may be cut off.
    match body.get("stop_reason").and_then(Value::as_str) {
        Some("end_turn" | "stop_sequence") => {}
        Some("refusal") => return fail("the model declined to answer this request"),
        Some("max_tokens") => {
            return fail("the answer was too long and got cut off; ask for fewer files at once");
        }
        other => {
            return fail(format!(
                "the answer did not finish ({})",
                other.unwrap_or("no stop reason")
            ));
        }
    }
    let text: Vec<&str> = body
        .get("content")
        .and_then(Value::as_array)
        .map(|blocks| {
            blocks
                .iter()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|b| b.get("text").and_then(Value::as_str))
                .collect()
        })
        .unwrap_or_default();
    if text.is_empty() {
        return fail("the Claude API returned no text");
    }
    Ok(text.join(""))
}

fn call_api(key: &str, q: &Ask<'_>) -> Result<String, AiError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = agent
        .post(API_URL)
        .header("x-api-key", key)
        .header("anthropic-version", API_VERSION)
        .header("anthropic-beta", FALLBACK_BETA)
        .send_json(api_body(q))
        .map_err(|e| AiError(format!("cannot reach the Claude API: {e}")))?;
    let status = response.status().as_u16();
    let body: Value = response.body_mut().read_json().map_err(|e| {
        AiError(format!(
            "unreadable answer from the Claude API ({status}): {e}"
        ))
    })?;
    parse_api_response(status, &body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(world: Option<&Path>) -> Ask<'_> {
        Ask {
            prefix: "PREFIX",
            suffix: "SUFFIX",
            model: MODELS[0].0,
            world,
        }
    }

    #[test]
    fn claude_comes_before_the_api_key_unless_chosen() {
        let claude = || Some(PathBuf::from("/bin/claude"));
        let key = || Some("k".to_owned());
        assert_eq!(
            choose(None, claude(), key()),
            Backend::Claude("/bin/claude".into())
        );
        assert_eq!(choose(None, None, key()), Backend::Api("k".into()));
        assert_eq!(choose(None, None, None), Backend::None);
        assert_eq!(
            choose(Some("api"), claude(), key()),
            Backend::Api("k".into())
        );
        assert_eq!(choose(Some("api"), claude(), None), Backend::None);
        assert_eq!(choose(Some("none"), claude(), key()), Backend::None);
        assert_eq!(choose(Some("claude"), None, key()), Backend::None);
    }

    #[test]
    fn programs_are_found_on_the_path() {
        let dir = std::env::temp_dir().join(format!("larp-ai-path-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("claude"), "").unwrap();
        let path = std::env::join_paths(["/nonexistent".as_ref(), dir.as_path()]).unwrap();
        assert_eq!(
            find_program("claude", path.to_str()),
            Some(dir.join("claude"))
        );
        assert_eq!(find_program("nope", path.to_str()), None);
        assert_eq!(find_program("claude", None), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn claude_gets_no_tools_unless_it_may_read_the_world() {
        let none = claude_args("m", None);
        let at = none.iter().position(|a| a == "--tools").unwrap();
        assert_eq!(none[at + 1], "");
        assert!(!none.contains(&"--add-dir".to_owned()));
        assert!(none.contains(&"--no-session-persistence".to_owned()));
        let world = claude_args("m", Some(Path::new("/w")));
        let at = world.iter().position(|a| a == "--tools").unwrap();
        assert_eq!(world[at + 1], "Read,Grep,Glob");
        assert!(world.ends_with(&["--add-dir".to_owned(), "/w".to_owned()]));
    }

    #[test]
    fn claude_output_is_read() {
        assert_eq!(
            parse_claude_output(r#"{"type":"result","is_error":false,"result":"Ahoj"}"#).unwrap(),
            "Ahoj"
        );
        assert!(
            parse_claude_output(r#"{"is_error":true,"result":"no login"}"#)
                .unwrap_err()
                .0
                .contains("no login")
        );
        assert!(parse_claude_output("plain text").is_err());
        assert!(parse_claude_output(r#"{"result":"  "}"#).is_err());
    }

    #[test]
    fn api_body_caches_the_prefix_only() {
        let b = api_body(&q(None));
        assert_eq!(b["model"], MODELS[0].0);
        assert_eq!(b["system"][0]["text"], "PREFIX");
        assert_eq!(b["system"][0]["cache_control"]["type"], "ephemeral");
        assert_eq!(b["messages"][0]["content"], "SUFFIX");
        assert_eq!(b["messages"][0]["role"], "user");
        assert_eq!(b["fallbacks"], "default");
        assert_eq!(b.get("thinking"), None);
    }

    #[test]
    fn api_responses_are_read() {
        let ok = json!({"stop_reason": "end_turn", "content": [
            {"type": "thinking", "thinking": ""},
            {"type": "text", "text": "A"},
            {"type": "text", "text": "B"}]});
        assert_eq!(parse_api_response(200, &ok).unwrap(), "AB");
        let err = json!({"type": "error", "error": {"type": "authentication_error", "message": "bad key"}});
        let e = parse_api_response(401, &err).unwrap_err().0;
        assert!(
            e.contains("401") && e.contains("bad key") && e.contains("ANTHROPIC_API_KEY"),
            "{e}"
        );
        for reason in ["refusal", "max_tokens"] {
            let body = json!({"stop_reason": reason, "content": [{"type": "text", "text": "x"}]});
            assert!(parse_api_response(200, &body).is_err(), "{reason}");
        }
        assert!(parse_api_response(200, &json!({"content": []})).is_err());
    }

    #[test]
    fn unknown_models_and_no_backend_are_refused() {
        let mut bad = q(None);
        bad.model = "gpt";
        assert!(
            ask(&Backend::Api("k".into()), &bad)
                .unwrap_err()
                .0
                .contains("unknown model")
        );
        assert!(ask(&Backend::None, &q(None)).is_err());
    }

    /// A stand-in for `claude` that records its arguments and stdin and prints `output`.
    #[cfg(unix)]
    fn fake_claude(name: &str, output: &str, code: i32) -> PathBuf {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("larp-ai-fake-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("claude");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"{d}/args\"\ncat > \"{d}/stdin\"\nprintf '%s' '{output}'\nexit {code}\n",
                d = dir.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        script
    }

    #[cfg(unix)]
    #[test]
    fn the_claude_command_gets_the_prompt_on_stdin() {
        let script = fake_claude("ok", r#"{"is_error":false,"result":"Hotovo"}"#, 0);
        let answer = ask(&Backend::Claude(script.clone()), &q(None)).unwrap();
        assert_eq!(answer, "Hotovo");
        let dir = script.parent().unwrap();
        let stdin = std::fs::read_to_string(dir.join("stdin")).unwrap();
        assert_eq!(stdin, "PREFIX\nSUFFIX");
        let args = std::fs::read_to_string(dir.join("args")).unwrap();
        assert!(args.starts_with("-p\n"), "{args}");
        assert!(
            args.contains(&format!("--model\n{}\n", MODELS[0].0)),
            "{args}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_api_key_never_shows_in_debug_output() {
        let shown = format!("{:?}", Backend::Api("sk-ant-secret".into()));
        assert!(!shown.contains("secret"), "{shown}");
        assert_eq!(format!("{:?}", Backend::None), "None");
    }

    #[test]
    fn unfinished_api_answers_are_refused() {
        for reason in ["pause_turn", "model_context_window_exceeded"] {
            let body = json!({"stop_reason": reason, "content": [{"type": "text", "text": "x"}]});
            assert!(
                parse_api_response(200, &body)
                    .unwrap_err()
                    .0
                    .contains(reason)
            );
        }
        let stop =
            json!({"stop_reason": "stop_sequence", "content": [{"type": "text", "text": "x"}]});
        assert_eq!(parse_api_response(200, &stop).unwrap(), "x");
    }

    #[test]
    fn claude_is_told_where_the_canon_is() {
        assert_eq!(claude_prompt(&q(None)), "PREFIX\nSUFFIX");
        let with = claude_prompt(&q(Some(Path::new("/canon/world"))));
        assert!(
            with.starts_with("The world canon is in the folder /canon/world "),
            "{with}"
        );
        assert!(with.ends_with("PREFIX\nSUFFIX"));
    }

    #[cfg(unix)]
    #[test]
    fn a_claude_command_that_hangs_is_stopped() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("larp-ai-hang-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("claude");
        std::fs::write(&script, "#!/bin/sh\nsleep 30\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let started = std::time::Instant::now();
        let e = run_claude_with(&script, &q(None), Duration::from_millis(300)).unwrap_err();
        assert!(e.0.contains("did not answer"), "{e}");
        assert!(started.elapsed() < Duration::from_secs(10));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn claude_runs_outside_the_servers_folder_without_the_api_key() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("larp-ai-env-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("claude");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\ncat > /dev/null\npwd > \"{d}/pwd\"\necho \"key=$ANTHROPIC_API_KEY\" > \"{d}/env\"\nprintf '%s' '{{\"result\":\"ok\"}}'\n",
                d = dir.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let world = dir.join("world");
        std::fs::create_dir_all(&world).unwrap();
        assert_eq!(
            run_claude_with(&script, &q(Some(&world)), TIMEOUT).unwrap(),
            "ok"
        );
        let pwd = std::fs::read_to_string(dir.join("pwd")).unwrap();
        assert_eq!(
            std::fs::canonicalize(pwd.trim()).unwrap(),
            std::fs::canonicalize(&world).unwrap()
        );
        run_claude_with(&script, &q(None), TIMEOUT).unwrap();
        let pwd = std::fs::read_to_string(dir.join("pwd")).unwrap();
        assert!(pwd.trim().ends_with("larpidarium-claude"), "{pwd}");
        // Whether or not the key is set where the tests run, claude never gets it.
        assert_eq!(std::fs::read_to_string(dir.join("env")).unwrap(), "key=\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_failing_claude_command_reports_its_error() {
        let script = fake_claude("fail", "", 3);
        let e = ask(&Backend::Claude(script.clone()), &q(None)).unwrap_err();
        assert!(e.0.contains("claude failed"), "{e}");
        let _ = std::fs::remove_dir_all(script.parent().unwrap());
        let missing = ask(&Backend::Claude("/nonexistent/claude".into()), &q(None));
        assert!(missing.unwrap_err().0.contains("cannot start"));
    }
}
