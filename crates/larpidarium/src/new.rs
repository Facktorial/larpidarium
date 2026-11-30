//! `larpidarium new`: creates a game folder, asking for its basic settings.
//!
//! Every question has a default (shown in brackets, Enter takes it); a flag answers it in
//! advance, and `--yes` (or input that is not a terminal) takes the defaults for the rest.

use std::fs;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};

use miette::{IntoDiagnostic, Result, miette};

/// What the user may answer in advance on the command line.
#[derive(Debug, Default)]
pub(crate) struct Answers {
    pub(crate) dir: Option<PathBuf>,
    pub(crate) title: Option<String>,
    pub(crate) language: Option<String>,
    pub(crate) kind: Option<String>,
    pub(crate) segments: Option<u8>,
    pub(crate) organizers: Option<String>,
    /// Take the defaults instead of asking.
    pub(crate) yes: bool,
}

/// The settings of a new game.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Config {
    pub(crate) title: String,
    /// `cs` or `en`.
    pub(crate) language: String,
    /// `larp`, `evzentura` or `adventura`.
    pub(crate) kind: String,
    pub(crate) segments: u8,
    pub(crate) organizers: Vec<String>,
}

const KINDS: [(&str, &str); 3] = [
    ("larp", "player characters with sheets, goals and secrets"),
    (
        "evzentura",
        "participants go through floors; organizers play a character on each",
    ),
    ("adventura", "a team goes through stations solving puzzles"),
];

/// Runs the command: asks, writes the files, then offers autocomplete and `serve`.
pub(crate) fn run(answers: &Answers) -> Result<()> {
    let ask = !answers.yes && io::stdin().is_terminal();
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let mut out = io::stdout();
    let mut q = Questions {
        input: &mut input,
        out: &mut out,
        ask,
    };

    if ask {
        writeln!(q.out, "New game. Enter takes the answer in [brackets].\n").into_diagnostic()?;
    }
    let (dir, config) = q.config(answers.dir.as_deref(), answers)?;
    create(&dir, &config)?;
    writeln!(q.out, "\n✔ created {}", dir.display()).into_diagnostic()?;

    if q.yes_no("Set up autocomplete for VS Code (Even Better TOML)?", true)? {
        crate::schema::run(&dir)?;
    }
    let shown = dir.display();
    // `cargo run` (and so the `cargo larpidarium` alias) sets CARGO for the program.
    let program = if std::env::var_os("CARGO").is_some() {
        "cargo larpidarium"
    } else {
        "larpidarium"
    };
    if q.yes_no("Open it in the browser now (larpidarium serve)?", ask)? {
        return crate::serve::run(&dir, 7878, true);
    }
    writeln!(
        q.out,
        "\nNext: {program} serve {shown} --open\n      then + Postava, + Segment, + Předmět / info, + Akce in the Editing panel."
    )
    .into_diagnostic()?;
    Ok(())
}

/// Writes the files of a new game into `dir`. Refuses, before writing anything, when one of them
/// exists already, so a folder with work in it is never overwritten.
pub(crate) fn create(dir: &Path, config: &Config) -> Result<()> {
    let files = files(config)?;
    let existing: Vec<String> = files
        .iter()
        .filter(|(path, _)| dir.join(path).exists())
        .map(|(path, _)| path.display().to_string())
        .collect();
    if !existing.is_empty() {
        return Err(miette!(
            "{} already has {}; nothing was written",
            dir.display(),
            existing.join(", ")
        ));
    }
    for (path, text) in files {
        let path = dir.join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).into_diagnostic()?;
        }
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .into_diagnostic()?;
        file.write_all(text.as_bytes()).into_diagnostic()?;
    }
    Ok(())
}

/// Asks one question at a time, or takes the default when not asking.
struct Questions<'a, R: BufRead, W: Write> {
    input: &'a mut R,
    out: &'a mut W,
    ask: bool,
}

impl<R: BufRead, W: Write> Questions<'_, R, W> {
    fn text(&mut self, question: &str, default: &str) -> Result<String> {
        if !self.ask {
            return Ok(default.to_owned());
        }
        if default.is_empty() {
            write!(self.out, "{question}: ").into_diagnostic()?;
        } else {
            write!(self.out, "{question} [{default}]: ").into_diagnostic()?;
        }
        self.out.flush().into_diagnostic()?;
        let mut line = String::new();
        if self.input.read_line(&mut line).into_diagnostic()? == 0 {
            return Ok(default.to_owned());
        }
        let answer = line.trim();
        Ok(if answer.is_empty() { default } else { answer }.to_owned())
    }

    /// Asks until the answer is one of `allowed`.
    fn choice(&mut self, question: &str, allowed: &[&str], default: &str) -> Result<String> {
        loop {
            let answer = self.text(question, default)?.to_lowercase();
            if allowed.contains(&answer.as_str()) {
                return Ok(answer);
            }
            writeln!(self.out, "  please answer one of: {}", allowed.join(", "))
                .into_diagnostic()?;
        }
    }

    fn yes_no(&mut self, question: &str, default: bool) -> Result<bool> {
        let shown = if default { "Y/n" } else { "y/N" };
        loop {
            let answer = self
                .text(&format!("{question} ({shown})"), "")?
                .to_lowercase();
            match answer.as_str() {
                "" => return Ok(default),
                "y" | "yes" | "a" | "ano" => return Ok(true),
                "n" | "no" | "ne" => return Ok(false),
                _ => writeln!(self.out, "  y or n").into_diagnostic()?,
            }
        }
    }

    /// Asks, in order: name, folder (unless given), language, kind, parts, organizers.
    fn config(&mut self, dir: Option<&Path>, answers: &Answers) -> Result<(PathBuf, Config)> {
        let folder = dir
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let title = match &answers.title {
            Some(t) if t.trim().is_empty() => return Err(miette!("--title must not be empty")),
            Some(t) => t.trim().to_owned(),
            None => self.text("Name of the game", &default_title(&folder))?,
        };
        let dir = if let Some(d) = dir {
            d.to_path_buf()
        } else {
            let mut name = slug(&title);
            if name.is_empty() {
                "moje-hra".clone_into(&mut name);
            }
            let cwd = std::env::current_dir().into_diagnostic()?;
            let manifest = std::env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from);
            let default = default_folder(&name, &cwd, manifest.as_deref());
            PathBuf::from(self.text("Folder to create it in", &default.to_string_lossy())?)
        };
        if dir.join("game.toml").exists() {
            return Err(miette!("{} already has a game.toml", dir.display()));
        }
        let language = match &answers.language {
            Some(l) => check_choice(l, &["cs", "en"], "--language")?,
            None => self.choice("Language of the game (cs, en)", &["cs", "en"], "cs")?,
        };
        let kinds: Vec<&str> = KINDS.iter().map(|(k, _)| *k).collect();
        let kind = if let Some(k) = &answers.kind {
            check_choice(k, &kinds, "--kind")?
        } else {
            if self.ask {
                for (k, what) in KINDS {
                    writeln!(self.out, "  {k:<10} {what}").into_diagnostic()?;
                }
            }
            self.choice("Kind of game", &kinds, "larp")?
        };
        let (_, word) = segment_word(&kind, &language);
        let segments = match answers.segments {
            Some(n) if n > MAX_SEGMENTS => {
                return Err(miette!("--segments must be from 0 to {MAX_SEGMENTS}"));
            }
            Some(n) => n,
            None => loop {
                let default = default_segments(&kind).to_string();
                let question = if kind == "evzentura" {
                    format!("How many floors (places {word} 1, {word} 2, …, each locked; 0 = none)")
                } else {
                    format!("How many parts ({word} 1, {word} 2, …; 0 = none)")
                };
                match self.text(&question, &default)?.parse::<u8>() {
                    Ok(n) if n <= MAX_SEGMENTS => break n,
                    _ => writeln!(self.out, "  a number from 0 to {MAX_SEGMENTS}")
                        .into_diagnostic()?,
                }
            },
        };
        let organizers = match &answers.organizers {
            Some(o) => {
                let names = split_names(o);
                organizer_ids(&names).map_err(|e| miette!("--organizers: {e}"))?;
                names
            }
            None => loop {
                let names =
                    split_names(&self.text("Organizers, separated by commas (empty = none)", "")?);
                match organizer_ids(&names) {
                    Ok(_) => break names,
                    Err(e) => writeln!(self.out, "  {e}").into_diagnostic()?,
                }
            },
        };
        Ok((
            dir,
            Config {
                title,
                language,
                kind,
                segments,
                organizers,
            },
        ))
    }
}

/// Where a new game goes by default: `examples/<name>` of the larpidarium repository when run
/// from inside it (or through `cargo run`, which sets `CARGO_MANIFEST_DIR`), shown relative to
/// the current folder; otherwise `<name>` in the current folder.
fn default_folder(name: &str, cwd: &Path, manifest: Option<&Path>) -> PathBuf {
    let is_repo = |d: &Path| d.join("examples").is_dir() && d.join("Cargo.toml").is_file();
    let root = manifest
        .and_then(|m| m.ancestors().find(|d| is_repo(d)))
        .or_else(|| cwd.ancestors().find(|d| is_repo(d)));
    match root {
        Some(root) => {
            let folder = root.join("examples").join(name);
            folder
                .strip_prefix(cwd)
                .map(Path::to_path_buf)
                .unwrap_or(folder)
        }
        None => PathBuf::from(name),
    }
}

/// The most parts a new game gets; more are added in the browser.
const MAX_SEGMENTS: u8 = 20;

/// The person ids of the organizers (`org-<name>`), or why a name cannot become one.
fn organizer_ids(names: &[String]) -> std::result::Result<Vec<String>, String> {
    let mut ids: Vec<String> = Vec::new();
    for name in names {
        let id = format!("org-{}", slug(name));
        larp_model::Id::parse(&id)
            .map_err(|e| format!("`{name}` gives no usable id ({id}): {e}"))?;
        if ids.contains(&id) {
            return Err(format!("two organizers would have the same id `{id}`"));
        }
        ids.push(id);
    }
    Ok(ids)
}

fn check_choice(value: &str, allowed: &[&str], flag: &str) -> Result<String> {
    let v = value.to_lowercase();
    if allowed.contains(&v.as_str()) {
        Ok(v)
    } else {
        Err(miette!("{flag} must be one of: {}", allowed.join(", ")))
    }
}

fn split_names(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `moje-hra` → `Moje hra`.
fn default_title(folder: &str) -> String {
    let words = folder.replace(['-', '_'], " ");
    let mut chars = words.trim().chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => "Moje hra".to_owned(),
    }
}

fn default_segments(kind: &str) -> u8 {
    match kind {
        "evzentura" => 5,
        "adventura" => 4,
        _ => 3,
    }
}

/// The id prefix and the display word of a part of the game, by kind and language.
fn segment_word(kind: &str, language: &str) -> (&'static str, &'static str) {
    match (kind, language) {
        ("evzentura", "cs") => ("patro", "Patro"),
        ("evzentura", _) => ("floor", "Floor"),
        ("adventura", "cs") => ("stanoviste", "Stanoviště"),
        ("adventura", _) => ("station", "Station"),
        (_, "cs") => ("dejstvi", "Dějství"),
        _ => ("act", "Act"),
    }
}

/// An id from a name: lowercase ASCII, Czech letters without accents, words joined by `-`.
fn slug(name: &str) -> String {
    let plain: String = name
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ą' => 'a',
            'č' | 'ć' | 'ç' => 'c',
            'ď' => 'd',
            'é' | 'ě' | 'è' | 'ê' | 'ë' | 'ę' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ľ' | 'ĺ' | 'ł' => 'l',
            'ň' | 'ń' | 'ñ' => 'n',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ő' | 'ø' => 'o',
            'ř' | 'ŕ' => 'r',
            'š' | 'ś' | 'ß' => 's',
            'ť' => 't',
            'ú' | 'ů' | 'ù' | 'û' | 'ü' | 'ű' => 'u',
            'ý' | 'ÿ' => 'y',
            'ž' | 'ź' | 'ż' => 'z',
            c if c.is_ascii_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    plain.split_whitespace().collect::<Vec<_>>().join("-")
}

/// TOML string literal, escaped.
fn quoted(text: &str) -> String {
    toml::Value::String(text.to_owned()).to_string()
}

const COLORS: [&str; 8] = [
    "#5b8def", "#c9853a", "#8e7cc3", "#7aa36b", "#b5485d", "#4a6d7c", "#d35400", "#16a085",
];

/// An Evžentura's floors: places in `rooms.toml`, each above the first locked by an info that
/// says it is open (`info.toml`).
fn floors(config: &Config) -> Vec<(PathBuf, String)> {
    let (prefix, word) = segment_word(&config.kind, &config.language);
    let opened = if config.language == "cs" {
        "odemčeno"
    } else {
        "open"
    };
    let open_id = if config.language == "cs" {
        "odemceno"
    } else {
        "open"
    };
    let mut rooms = Vec::new();
    let mut info = Vec::new();
    for n in 1..=config.segments {
        let color = COLORS[usize::from(n - 1) % COLORS.len()];
        let mut room = format!(
            "[[room]]\nid = \"{prefix}-{n}\"\nname = \"{word} {n}\"\ncolor = \"{color}\"\n"
        );
        if n > 1 {
            let key = format!("{prefix}-{n}-{open_id}");
            room = format!("{room}opened_by = \"{key}\"\n");
            info.push(format!(
                "[[info]]\nid = \"{key}\"\nname = \"{word} {n} {opened}\"\n"
            ));
        }
        rooms.push(room);
    }
    let mut files = vec![(PathBuf::from("rooms.toml"), rooms.join("\n"))];
    if !info.is_empty() {
        files.push((PathBuf::from("info.toml"), info.join("\n")));
    }
    files
}

/// The files of a new game, as (path inside the game folder, text).
pub(crate) fn files(config: &Config) -> Result<Vec<(PathBuf, String)>> {
    let mut files = vec![(
        PathBuf::from("game.toml"),
        format!(
            "[game]\ntitle = {}\nlanguage = \"{}\"\nkind = \"{}\"\n",
            quoted(&config.title),
            config.language,
            config.kind
        ),
    )];
    if config.segments > 0 && config.kind == "evzentura" {
        files.extend(floors(config));
    } else if config.segments > 0 {
        let (prefix, word) = segment_word(&config.kind, &config.language);
        let text = (1..=config.segments)
            .map(|n| {
                let color = COLORS[usize::from(n - 1) % COLORS.len()];
                format!(
                    "[[segment]]\nid = \"{prefix}-{n}\"\nname = \"{word} {n}\"\ncolor = \"{color}\"\n"
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        files.push((PathBuf::from("segments.toml"), text));
    }
    let ids = organizer_ids(&config.organizers).map_err(|e| miette!("{e}"))?;
    for (i, (name, id)) in config.organizers.iter().zip(ids).enumerate() {
        let color = COLORS[(i + 3) % COLORS.len()];
        files.push((
            PathBuf::from("people").join(format!("{id}.toml")),
            format!(
                "[person]\nname = {}\nrole = \"organizer\"\ncolor = \"{color}\"\n",
                quoted(name)
            ),
        ));
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(input: &str, answers: &Answers) -> Config {
        let mut input = input.as_bytes();
        let mut out = Vec::new();
        let mut q = Questions {
            input: &mut input,
            out: &mut out,
            ask: true,
        };
        q.config(Some(Path::new("moje-hra")), answers).unwrap().1
    }

    #[test]
    fn without_a_folder_the_name_comes_first_and_gives_the_folder() {
        let mut input = "Evžentura 2027\n\nen\nevzentura\n\n\n".as_bytes();
        let mut out = Vec::new();
        let mut q = Questions {
            input: &mut input,
            out: &mut out,
            ask: true,
        };
        let (dir, c) = q.config(None, &Answers::default()).unwrap();
        assert!(
            dir.ends_with("examples/evzentura-2027"),
            "{}",
            dir.display()
        );
        assert_eq!(
            (c.title.as_str(), c.kind.as_str(), c.segments),
            ("Evžentura 2027", "evzentura", 5)
        );
        let asked = String::from_utf8(out).unwrap();
        let name = asked.find("Name of the game").unwrap();
        let folder = asked.find("Folder to create it in [").unwrap();
        let kind = asked.find("Kind of game").unwrap();
        assert!(name < folder && folder < kind, "{asked}");
    }

    #[test]
    fn the_default_folder_is_in_the_examples_of_the_repository() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let repo = repo.canonicalize().unwrap();
        assert_eq!(
            default_folder("hra", &repo, None),
            PathBuf::from("examples/hra")
        );
        let sub = repo.join("crates");
        assert_eq!(default_folder("hra", &sub, None), repo.join("examples/hra"));
        let manifest = repo.join("crates/larpidarium");
        let outside = std::env::temp_dir();
        assert_eq!(
            default_folder("hra", &outside, Some(&manifest)),
            repo.join("examples/hra")
        );
        assert_eq!(default_folder("hra", &outside, None), PathBuf::from("hra"));
    }

    #[test]
    fn enter_takes_the_defaults() {
        let c = ask("\n\n\n\n\n", &Answers::default());
        assert_eq!(
            c,
            Config {
                title: "Moje hra".into(),
                language: "cs".into(),
                kind: "larp".into(),
                segments: 3,
                organizers: Vec::new(),
            }
        );
    }

    #[test]
    fn answers_are_taken_and_wrong_ones_asked_again() {
        let c = ask(
            "Evžentura\nde\nen\nfoo\nevzentura\nx\n2\nEvžen, Klátra Nová,\n",
            &Answers::default(),
        );
        assert_eq!(c.title, "Evžentura");
        assert_eq!(c.language, "en");
        assert_eq!(c.kind, "evzentura");
        assert_eq!(c.segments, 2);
        assert_eq!(c.organizers, ["Evžen", "Klátra Nová"]);
    }

    #[test]
    fn flags_skip_their_questions_and_are_checked() {
        let answers = Answers {
            title: Some("Hra".into()),
            kind: Some("Adventura".into()),
            ..Answers::default()
        };
        // Only language, segments and organizers are asked.
        let c = ask("en\n\n\n", &answers);
        assert_eq!(
            (c.title.as_str(), c.kind.as_str(), c.segments),
            ("Hra", "adventura", 4)
        );
        let bad = Answers {
            kind: Some("rpg".into()),
            ..Answers::default()
        };
        let mut input = "".as_bytes();
        let mut out = Vec::new();
        let mut q = Questions {
            input: &mut input,
            out: &mut out,
            ask: false,
        };
        assert!(q.config(Some(Path::new("x")), &bad).is_err());
    }

    #[test]
    fn the_new_game_passes_check() {
        for kind in ["larp", "evzentura", "adventura"] {
            let config = Config {
                title: "Hra \"v uvozovkách\"".into(),
                language: "cs".into(),
                kind: kind.into(),
                segments: 3,
                organizers: vec!["Evžen".into(), "Dalibor Řehoř".into()],
            };
            let files: Vec<larp_model::SourceFile> = files(&config)
                .unwrap()
                .into_iter()
                .map(|(path, text)| larp_model::SourceFile {
                    path: path.to_string_lossy().replace('\\', "/"),
                    text,
                })
                .collect();
            let checked = larp_model::load(&files);
            let game = checked.game.as_ref().expect("the new game loads");
            assert_eq!(game.meta.title, "Hra \"v uvozovkách\"");
            assert_eq!(game.people.len(), 2);
            assert!(
                game.people
                    .keys()
                    .any(|id| id.as_str() == "org-dalibor-rehor")
            );
            assert_eq!(checked.count(larp_model::Severity::Error), 0, "{kind}");
        }
    }

    #[test]
    fn organizers_need_distinct_usable_ids() {
        let mut config = Config {
            title: "T".into(),
            language: "en".into(),
            kind: "larp".into(),
            segments: 0,
            organizers: vec!["Ann".into(), "ann".into()],
        };
        assert!(files(&config).is_err(), "same id");
        config.organizers = vec!["!!!".into()];
        assert!(files(&config).is_err(), "no letters");
        config.organizers = Vec::new();
        assert_eq!(files(&config).unwrap().len(), 1, "only game.toml");
    }

    #[test]
    fn a_one_floor_evzentura_needs_no_keys() {
        let config = Config {
            title: "T".into(),
            language: "en".into(),
            kind: "evzentura".into(),
            segments: 1,
            organizers: Vec::new(),
        };
        let made = files(&config).unwrap();
        let names: Vec<_> = made
            .iter()
            .map(|(p, _)| p.to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["game.toml", "rooms.toml"]);
        assert!(made[1].1.contains("name = \"Floor 1\""), "{}", made[1].1);
    }

    #[test]
    fn create_writes_the_tree_and_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("larpidarium-new-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let config = Config {
            title: "T".into(),
            language: "cs".into(),
            kind: "evzentura".into(),
            segments: 2,
            organizers: vec!["Ann".into()],
        };
        create(&dir, &config).unwrap();
        for f in [
            "game.toml",
            "rooms.toml",
            "info.toml",
            "people/org-ann.toml",
        ] {
            assert!(dir.join(f).is_file(), "{f}");
        }
        assert!(
            !dir.join("segments.toml").exists(),
            "floors are places, not segments"
        );
        // A folder with a person file but no game.toml: refused, the file is kept.
        fs::remove_file(dir.join("game.toml")).unwrap();
        fs::write(dir.join("people/org-ann.toml"), "mine").unwrap();
        let err = create(&dir, &config).unwrap_err().to_string();
        assert!(err.contains("org-ann.toml"), "{err}");
        assert!(!dir.join("game.toml").exists(), "nothing written");
        assert_eq!(
            fs::read_to_string(dir.join("people/org-ann.toml")).unwrap(),
            "mine"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn bad_flags_are_refused_and_bad_organizers_asked_again() {
        let mut out = Vec::new();
        let mut input = "".as_bytes();
        let mut q = Questions {
            input: &mut input,
            out: &mut out,
            ask: false,
        };
        for bad in [
            Answers {
                title: Some("  ".into()),
                ..Answers::default()
            },
            Answers {
                segments: Some(21),
                ..Answers::default()
            },
            Answers {
                organizers: Some("Ann, ann".into()),
                ..Answers::default()
            },
        ] {
            assert!(q.config(Some(Path::new("x")), &bad).is_err(), "{bad:?}");
        }
        let c = ask("\n\n\n\n!!!\nAnn, ann\nAnn, Bob\n", &Answers::default());
        assert_eq!(c.organizers, ["Ann", "Bob"]);
    }

    proptest::proptest! {
        #[test]
        fn every_slug_makes_an_id(name in "\\PC{0,30}") {
            let s = slug(&name);
            if !s.is_empty() {
                proptest::prop_assert!(larp_model::Id::parse(&format!("org-{s}")).is_ok(), "{s}");
            }
        }
    }

    #[test]
    fn titles_slugs_and_words() {
        assert_eq!(slug("Jürgen Øster"), "jurgen-oster");
        assert_eq!(default_title("moje-hra"), "Moje hra");
        assert_eq!(default_title(""), "Moje hra");
        assert_eq!(slug("Klátra Nová"), "klatra-nova");
        assert_eq!(segment_word("evzentura", "cs"), ("patro", "Patro"));
        assert_eq!(segment_word("larp", "en"), ("act", "Act"));
        for text in ["a\"b", "it's", "Evžen \\ 'x' \"y\""] {
            let parsed: toml::Table = toml::from_str(&format!("t = {}", quoted(text))).unwrap();
            assert_eq!(parsed["t"].as_str(), Some(text));
        }
    }
}
