//! Writers for the writing page: who they are, and the prompt they get.
//!
//! The standard writers are markdown files built into larpidarium (`crates/larpidarium/writers/`).
//! A game can add its own or replace one in its `writers/` folder with a file of the same name.
//! A writer file starts with a header between `---` lines (`name`, `title`, `kind`, `description`,
//! optional `needs: world`) followed by the writer's instructions.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use larp_model::SourceFile;
use larp_model::model::GameKind;
use serde::Serialize;

/// Rules every writer that writes files gets, and the reply format.
const COMMON: &str = include_str!("../writers/_common.md");

/// What writers are told about each kind of game; a LARP needs nothing extra.
fn kind_rules(kind: GameKind) -> &'static str {
    match kind {
        GameKind::Larp => "",
        GameKind::Evzentura => include_str!("../writers/_kind-evzentura.md"),
        GameKind::Adventura => include_str!("../writers/_kind-adventura.md"),
    }
}

/// The format reference given to writers.
const FORMAT: &str = include_str!("../../../docs/format.md");

/// The built-in writers as (file stem, text).
const BUILT_IN: &[(&str, &str)] = &[
    ("plot", include_str!("../writers/plot.md")),
    ("voice", include_str!("../writers/voice.md")),
    ("puzzles", include_str!("../writers/puzzles.md")),
    ("npcs", include_str!("../writers/npcs.md")),
    ("handouts", include_str!("../writers/handouts.md")),
    ("journalist", include_str!("../writers/journalist.md")),
    ("balance", include_str!("../writers/balance.md")),
    ("lore", include_str!("../writers/lore.md")),
];

/// Writes files, or only reviews.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    /// Proposes game files.
    Writer,
    /// Answers with findings only.
    Critic,
}

/// One writer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Writer {
    /// File stem, such as `plot`.
    pub(crate) id: String,
    /// Short name shown in the game's language.
    pub(crate) name: String,
    /// Longer English title.
    pub(crate) title: String,
    /// Writer or critic.
    pub(crate) kind: Kind,
    /// One sentence on what it is for.
    pub(crate) description: String,
    /// Only offered when the world canon (`world/`) is there.
    pub(crate) needs_world: bool,
    /// Defined in the game's `writers/` folder.
    pub(crate) from_game: bool,
    /// The instructions.
    #[serde(skip)]
    pub(crate) instructions: String,
}

/// Reads a writer file. `None` when the header is missing or has no `name`.
pub(crate) fn parse(id: &str, text: &str, from_game: bool) -> Option<Writer> {
    let rest = text.strip_prefix("---")?;
    let (header, body) = rest.split_once("\n---")?;
    let mut w = Writer {
        id: id.to_owned(),
        name: String::new(),
        title: String::new(),
        kind: Kind::Writer,
        description: String::new(),
        needs_world: false,
        from_game,
        instructions: body.trim_start_matches(['-', '\n', '\r']).trim().to_owned(),
    };
    for line in header.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        // `kind: critic   # reviews only`: a comment after the value is not part of it.
        let value = value
            .split(" #")
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned();
        match key.trim() {
            "name" => w.name = value,
            "title" => w.title = value,
            "description" => w.description = value,
            "kind" if value == "critic" => w.kind = Kind::Critic,
            "needs" if value == "world" => w.needs_world = true,
            _ => {}
        }
    }
    if w.name.is_empty() {
        return None;
    }
    if w.title.is_empty() {
        w.title.clone_from(&w.name);
    }
    Some(w)
}

/// The writers for a game: built-in ones, then the game's own (a game file with the same name
/// replaces the built-in one). Writers that need the world canon are left out when
/// `has_world` is false. Unreadable or malformed game files are skipped.
pub(crate) fn all(game: &Path, has_world: bool) -> Vec<Writer> {
    let mut out: Vec<Writer> = BUILT_IN
        .iter()
        .filter_map(|(id, text)| parse(id, text, false))
        .collect();
    let dir = game.join("writers");
    let mut own: Vec<Writer> = match fs::read_dir(&dir) {
        Ok(entries) => entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "md"))
            .filter_map(|p| {
                let id = p.file_stem()?.to_str()?.to_owned();
                if larp_model::Id::parse(&id).is_err() {
                    return None;
                }
                parse(&id, &fs::read_to_string(&p).ok()?, true)
            })
            .collect(),
        // No `writers/` folder, or one that cannot be read: the built-in writers only.
        Err(_) => Vec::new(),
    };
    own.sort_by(|a, b| a.id.cmp(&b.id));
    for w in own {
        match out.iter_mut().find(|o| o.id == w.id) {
            Some(slot) => *slot = w,
            None => out.push(w),
        }
    }
    out.retain(|w| has_world || !w.needs_world);
    out
}

/// The writer of an answer pasted without naming a known writer.
pub(crate) fn pasted() -> Writer {
    Writer {
        id: "pasted".into(),
        name: "pasted".into(),
        title: "Pasted answer".into(),
        kind: Kind::Writer,
        description: String::new(),
        needs_world: false,
        from_game: false,
        instructions: String::new(),
    }
}

/// What a prompt is built from.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PromptInput<'a> {
    /// The writer.
    pub(crate) writer: &'a Writer,
    /// The game files.
    pub(crate) game: &'a [SourceFile],
    /// The draft's files so far, when continuing a draft.
    pub(crate) draft: &'a [(String, String)],
    /// The conversation so far (`chat.md`), when continuing a draft.
    pub(crate) chat: &'a str,
    /// What the author asks for now.
    pub(crate) request: &'a str,
    /// The kind of game (`kind` in `game.toml`).
    pub(crate) kind: GameKind,
}

/// Fence for files in the prompt. Four backticks, so a line of three inside a game text cannot
/// end a file early.
const FENCE: &str = "````";

/// The request for every turn of a round after the first: the writing page sends it when several
/// writers and critics take turns on one draft.
pub(crate) const ROUND_NOTE: &str = "Next turn in a round of writers: continue the author's \
request above. Read the other writers' and critics' turns, deal with what the critics pointed \
out, and improve the draft from your own focus; a critic reviews the draft as it is now. Change \
only the files you improve.";

/// The whole prompt for one turn: the writer's instructions, the rules, the format reference, the
/// game, the draft so far and the request, as the author copies it (tests use it to check the
/// order of the parts).
#[cfg(test)]
pub(crate) fn prompt(input: &PromptInput<'_>) -> String {
    let (prefix, suffix) = prompt_parts(input);
    format!("{prefix}\n{suffix}")
}

/// The prompt for one turn in two parts: what stays the same while the game does not change
/// (instructions, rules, format, game), which the API can cache, and the rest (draft,
/// conversation, request).
pub(crate) fn prompt_parts(input: &PromptInput<'_>) -> (String, String) {
    let w = input.writer;
    let mut out = String::new();
    let _ = writeln!(out, "# You are: {}\n\n{}\n", w.title, w.instructions);
    match w.kind {
        Kind::Writer => {
            let _ = writeln!(out, "{}", COMMON.trim());
        }
        Kind::Critic => {
            let _ = writeln!(
                out,
                "## How you work\n\nYou review the game below, and the draft if there is one. \
                 The author's request is at the end. Answer in English. Don't give files."
            );
        }
    }
    let rules = kind_rules(input.kind).trim();
    if !rules.is_empty() {
        let _ = writeln!(out, "\n{rules}");
    }
    let _ = writeln!(
        out,
        "\n## The larpidarium format\n\n<format>\n{}\n</format>\n",
        FORMAT.trim()
    );
    let _ = writeln!(out, "## The game as it is now\n");
    for f in input.game {
        let _ = writeln!(
            out,
            "{FENCE}toml file={}\n{}\n{FENCE}\n",
            f.path,
            f.text.trim_end()
        );
    }
    let mut rest = String::new();
    if !input.draft.is_empty() {
        let _ = writeln!(
            rest,
            "## The draft so far\n\nThese files replace the game's files of the same path.\n"
        );
        for (path, text) in input.draft {
            let _ = writeln!(
                rest,
                "{FENCE}toml file={path}\n{}\n{FENCE}\n",
                text.trim_end()
            );
        }
    }
    if !input.chat.trim().is_empty() {
        let _ = writeln!(
            rest,
            "## The conversation so far\n\n<chat>\n{}\n</chat>\n",
            input.chat.trim()
        );
    }
    let _ = writeln!(rest, "## The author's request\n\n{}", input.request.trim());
    (out, rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_writers_all_parse() {
        let all: Vec<Writer> = BUILT_IN
            .iter()
            .map(|(id, text)| parse(id, text, false).unwrap_or_else(|| panic!("{id}")))
            .collect();
        assert_eq!(all.len(), BUILT_IN.len());
        for w in &all {
            assert_ne!(w.instructions.len(), 0, "{}", w.id);
            assert_ne!(w.description.len(), 0, "{}", w.id);
            assert!(!w.instructions.starts_with("---"), "{}", w.id);
        }
        let critics: Vec<&str> = all
            .iter()
            .filter(|w| w.kind == Kind::Critic)
            .map(|w| w.id.as_str())
            .collect();
        assert_eq!(critics, ["balance", "lore"]);
    }

    #[test]
    fn claude_agents_share_the_writers_focus() {
        // The Claude Code agents keep their own workflow, but the list of what they care about
        // must stay the same as the built-in writer's, apart from how `check` is run.
        for (writer, agent) in [
            (
                "plot",
                include_str!("../../../.claude/agents/copywriter-plot.md"),
            ),
            (
                "voice",
                include_str!("../../../.claude/agents/copywriter-voice.md"),
            ),
        ] {
            let (_, text) = BUILT_IN.iter().find(|(id, _)| *id == writer).unwrap();
            let w = parse(writer, text, false).unwrap();
            let normalize = |s: &str| {
                s.replace(
                    "`cargo run -q -- check <game folder>`",
                    "`larpidarium check`",
                )
            };
            let agent = normalize(agent);
            for bullet in w.instructions.split("\n- ").skip(1) {
                let first = bullet.lines().next().unwrap();
                assert!(agent.contains(first), "{writer}: {first}");
            }
        }
    }

    #[test]
    fn header_without_name_is_ignored() {
        assert_eq!(parse("x", "---\ntitle: X\n---\nbody", true), None);
        assert_eq!(parse("x", "no header", true), None);
        let w = parse("x", "---\nname: X\n---\nbody", true).unwrap();
        assert_eq!((w.title.as_str(), w.instructions.as_str()), ("X", "body"));
        assert_eq!(w.kind, Kind::Writer);
    }

    #[test]
    fn comments_after_header_values_are_ignored() {
        let w = parse(
            "x",
            "---\nname: X   # shown name\nkind: critic   # reviews only\nneeds: world # canon\n---\nb",
            true,
        )
        .unwrap();
        assert_eq!(
            (w.name.as_str(), w.kind, w.needs_world),
            ("X", Kind::Critic, true)
        );
    }

    #[test]
    fn lore_needs_the_world() {
        let dir = std::env::temp_dir().join(format!("larp-writers-none-{}", std::process::id()));
        let ids = |world| {
            all(&dir, world)
                .into_iter()
                .map(|w| w.id)
                .collect::<Vec<_>>()
        };
        assert!(!ids(false).contains(&"lore".to_owned()));
        assert!(ids(true).contains(&"lore".to_owned()));
    }

    #[test]
    fn game_writers_add_and_replace() {
        let dir = std::env::temp_dir().join(format!("larp-writers-game-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("writers")).unwrap();
        fs::write(
            dir.join("writers/voice.md"),
            "---\nname: Můj hlas\n---\nJinak.",
        )
        .unwrap();
        fs::write(dir.join("writers/songs.md"), "---\nname: Písně\n---\nRýmy.").unwrap();
        fs::write(dir.join("writers/Bad Name.md"), "---\nname: X\n---\n").unwrap();
        let all = all(&dir, false);
        let voice = all.iter().find(|w| w.id == "voice").unwrap();
        assert!(voice.from_game && voice.name == "Můj hlas");
        assert!(all.iter().any(|w| w.id == "songs" && w.from_game));
        assert!(!all.iter().any(|w| w.name == "X"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prompt_has_every_part_in_order() {
        let w = parse("plot", BUILT_IN[0].1, false).unwrap();
        let game = [SourceFile {
            path: "game.toml".into(),
            text: "[game]\ntitle = \"Opatství\"\n".into(),
        }];
        let draft = [("actions/a.toml".to_owned(), "[action]\n".to_owned())];
        let p = prompt(&PromptInput {
            writer: &w,
            game: &game,
            draft: &draft,
            chat: "## author\n\nhi",
            request: "Přidej tajemství.",
            kind: GameKind::Larp,
        });
        let order = [
            "# You are: Plot",
            "```toml file=actions/open-crypt.toml",
            "<format>",
            "````toml file=game.toml\n[game]\ntitle = \"Opatství\"\n````",
            "## The draft so far",
            "````toml file=actions/a.toml",
            "<chat>",
            "## The author's request\n\nPřidej tajemství.",
        ];
        let mut at = 0;
        for part in order {
            let found = p[at..]
                .find(part)
                .unwrap_or_else(|| panic!("{part} after {at}"));
            at += found + part.len();
        }
    }

    #[test]
    fn critics_are_told_not_to_give_files() {
        let (_, text) = BUILT_IN.iter().find(|(id, _)| *id == "balance").unwrap();
        let w = parse("balance", text, false).unwrap();
        let p = prompt(&PromptInput {
            writer: &w,
            game: &[],
            draft: &[],
            chat: "",
            request: "?",
            kind: GameKind::Larp,
        });
        assert!(p.contains("Don't give files."));
        assert!(!p.contains("Give **complete files**"));
        assert!(!p.contains("## The draft so far"));
    }

    fn plot() -> Writer {
        parse("plot", BUILT_IN[0].1, false).unwrap()
    }

    #[test]
    fn writers_are_told_the_rules_of_the_kind_of_game() {
        let w = plot();
        let ask = |kind| {
            prompt_parts(&PromptInput {
                writer: &w,
                game: &[],
                draft: &[],
                chat: "",
                request: "Ahoj",
                kind,
            })
            .0
        };
        let evzentura = ask(GameKind::Evzentura);
        assert!(
            evzentura.contains("## This game is an Evžentura"),
            "{evzentura}"
        );
        assert!(evzentura.find("Evžentura") < evzentura.find("## The larpidarium format"));
        assert!(ask(GameKind::Adventura).contains("## This game is an adventure"));
        let larp = ask(GameKind::Larp);
        assert!(!larp.contains("## This game is"), "{larp}");
    }

    #[test]
    fn prompt_prefix_holds_the_game_and_the_suffix_the_turn() {
        let w = plot();
        let game = [SourceFile {
            path: "game.toml".into(),
            text: "[game]\ntitle = \"Opatství\"\n".into(),
        }];
        let draft = [(
            "actions/a.toml".to_owned(),
            "[action]\ntitle = \"Č\"\n".to_owned(),
        )];
        let (prefix, suffix) = prompt_parts(&PromptInput {
            writer: &w,
            game: &game,
            draft: &draft,
            chat: "<!-- turn: author -->\nAhoj",
            request: "Přidej tajemství.",
            kind: GameKind::Larp,
        });
        assert!(prefix.starts_with("# You are: Plot"));
        assert!(prefix.contains("<format>"));
        assert!(prefix.contains("````toml file=game.toml\n[game]\ntitle = \"Opatství\"\n````"));
        for turn in ["## The draft so far", "<chat>", "Přidej tajemství."] {
            assert!(!prefix.contains(turn), "{turn} in the prefix");
        }
        assert!(suffix.starts_with("## The draft so far"), "{suffix}");
        assert!(suffix.contains("````toml file=actions/a.toml\n[action]\ntitle = \"Č\"\n````"));
        assert!(suffix.contains("<chat>\n<!-- turn: author -->\nAhoj\n</chat>"));
        assert!(suffix.ends_with("## The author's request\n\nPřidej tajemství.\n"));
        assert!(!suffix.contains("game.toml"));
    }

    #[test]
    fn prompt_prefix_stays_the_same_between_turns() {
        let w = plot();
        let game = [SourceFile {
            path: "game.toml".into(),
            text: "[game]\n".into(),
        }];
        let first = prompt_parts(&PromptInput {
            writer: &w,
            game: &game,
            draft: &[],
            chat: "",
            request: "Jedna",
            kind: GameKind::Larp,
        });
        let draft = [("a.toml".to_owned(), "a = 1\n".to_owned())];
        let second = prompt_parts(&PromptInput {
            writer: &w,
            game: &game,
            draft: &draft,
            chat: "<!-- turn: plot -->\nOdpověď",
            request: "Dvě",
            kind: GameKind::Larp,
        });
        assert_eq!(first.0, second.0);
        assert_ne!(first.1, second.1);
    }

    #[test]
    fn prompt_leaves_out_an_empty_draft_and_a_blank_chat() {
        let w = plot();
        let (_, suffix) = prompt_parts(&PromptInput {
            writer: &w,
            game: &[],
            draft: &[],
            chat: " \n\n ",
            request: "  Ahoj  ",
            kind: GameKind::Larp,
        });
        assert_eq!(suffix, "## The author's request\n\nAhoj\n");
    }

    #[test]
    fn pasted_answers_come_from_a_writer_that_may_write_files() {
        let p = pasted();
        assert_eq!((p.id.as_str(), p.kind), ("pasted", Kind::Writer));
        assert!(larp_model::Id::parse(&p.id).is_ok());
        assert!(!p.needs_world);
        assert!(!BUILT_IN.iter().any(|(id, _)| *id == p.id));
    }

    #[test]
    fn a_kind_other_than_critic_makes_a_writer() {
        let w = parse("x", "---\nname: X\nkind: reviewer\n---\nb", true).unwrap();
        assert_eq!(w.kind, Kind::Writer);
        let w = parse("x", "---\nname: X\nneeds: canon\n---\nb", true).unwrap();
        assert!(!w.needs_world);
    }
}
