//! Game kinds (`kind` in `game.toml`) and casting: organizers who play characters per segment,
//! `segment = "all"` and `hints`.

// Test-only crate: helper functions may fail loudly; clippy treats them as non-test code.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::fmt::Write as _;

use larp_model::model::{ALL_SEGMENTS, GameKind};
use larp_model::{Checked, Game, Id, Severity, SourceFile, load};

const SEGMENTS: &str = "[[segment]]\nid = \"patro-1\"\nname = \"Patro 1\"\n\n\
    [[segment]]\nid = \"patro-2\"\nname = \"Patro 2\"\n";

const ORG: &str = "[person]\nname = \"Evžen\"\nrole = \"organizer\"\n";

fn game_toml(kind: &str) -> String {
    let kind = if kind.is_empty() {
        String::new()
    } else {
        format!("kind = \"{kind}\"\n")
    };
    format!("[game]\ntitle = \"Test\"\nlanguage = \"cs\"\n{kind}")
}

/// A character played by `by` on `segment` (each may be empty).
fn npc(name: &str, by: &str, segment: &str, extra: &str) -> String {
    let mut s = format!("[person]\nname = \"{name}\"\nrole = \"npc\"\n");
    if !by.is_empty() {
        let _ = writeln!(s, "played_by = \"{by}\"");
    }
    if !segment.is_empty() {
        let _ = writeln!(s, "segment = \"{segment}\"");
    }
    s.push_str(extra);
    s
}

fn run(kind: &str, files: &[(&str, String)]) -> Checked {
    let files: Vec<SourceFile> = [
        ("game.toml".to_owned(), game_toml(kind)),
        ("segments.toml".to_owned(), SEGMENTS.to_owned()),
        ("people/org-evzen.toml".to_owned(), ORG.to_owned()),
    ]
    .into_iter()
    .chain(files.iter().map(|(p, t)| ((*p).to_owned(), t.clone())))
    .map(|(path, text)| SourceFile { path, text })
    .collect();
    load(&files)
}

fn game(checked: &Checked) -> &Game {
    checked
        .game
        .as_ref()
        .unwrap_or_else(|| panic!("game did not load: {:?}", checked.diagnostics))
}

/// Messages of `severity` about `file`.
fn messages(checked: &Checked, severity: Severity, file: &str) -> Vec<String> {
    checked
        .diagnostics
        .iter()
        .filter(|d| d.severity == severity && d.file == file)
        .map(|d| d.message.clone())
        .collect()
}

#[test]
fn kind_defaults_to_larp_and_reads_every_value() {
    assert_eq!(game(&run("", &[])).meta.kind, GameKind::Larp);
    for (text, kind) in [
        ("larp", GameKind::Larp),
        ("evzentura", GameKind::Evzentura),
        ("adventura", GameKind::Adventura),
    ] {
        assert_eq!(game(&run(text, &[])).meta.kind, kind);
        assert_eq!(kind.as_str(), text);
    }
    let bad = run("hra", &[]);
    assert!(bad.game.is_none(), "{:?}", bad.diagnostics);
}

#[test]
fn reads_segment_hints_and_an_organizer_as_player() {
    let checked = run(
        "evzentura",
        &[
            ("people/krb.toml", npc("Krb", "org-evzen", ALL_SEGMENTS, "")),
            (
                "people/telefon.toml",
                npc("Telefon", "", "all", "hints = true\n"),
            ),
        ],
    );
    let g = game(&checked);
    let krb = &g.people[&Id::parse("krb").unwrap()];
    assert_eq!(krb.segment.as_ref().unwrap().get_ref().as_str(), "all");
    assert!(!krb.hints);
    assert!(g.people[&Id::parse("telefon").unwrap()].hints);
    assert_eq!(g.player_name(&Id::parse("org-evzen").unwrap()), "Evžen");
    assert_eq!(g.player_name(&Id::parse("nikdo").unwrap()), "nikdo");
    assert_eq!(checked.diagnostics, vec![], "all is valid");
}

#[test]
fn played_by_must_name_a_player_or_an_organizer() {
    let checked = run(
        "",
        &[
            ("people/a.toml", npc("A", "b", "", "")),
            ("people/b.toml", npc("B", "", "", "")),
            ("people/c.toml", npc("C", "nikdo", "", "")),
        ],
    );
    let a = messages(&checked, Severity::Error, "people/a.toml");
    assert!(a.iter().any(|m| m.contains("not an organizer")), "{a:?}");
    let c = messages(&checked, Severity::Error, "people/c.toml");
    assert_eq!(c.len(), 1, "{c:?}");
}

#[test]
fn an_organizer_cannot_play_themselves_and_a_non_organizer_warns_once() {
    let me = "[person]\nname = \"Evžen\"\nrole = \"organizer\"\nplayed_by = \"org-evzen\"\n";
    let checked = run(
        "",
        &[
            ("people/org-evzen.toml", me.to_owned()),
            ("people/b.toml", npc("B", "", "", "")),
            ("people/c.toml", npc("C", "b", "patro-1", "")),
            ("people/d.toml", npc("D", "b", "patro-1", "")),
        ],
    );
    let me = messages(&checked, Severity::Error, "people/org-evzen.toml");
    assert!(
        me.iter().any(|m| m.contains("cannot play themselves")),
        "{me:?}"
    );
    // Only the error about B, not also "already plays".
    assert!(
        !checked
            .diagnostics
            .iter()
            .any(|d| d.message.contains("already plays")),
        "{:?}",
        checked.diagnostics
    );
}

#[test]
fn a_person_segment_must_exist() {
    let checked = run("", &[("people/a.toml", npc("A", "", "patro-9", ""))]);
    assert_eq!(
        messages(&checked, Severity::Error, "people/a.toml").len(),
        1,
        "{:?}",
        checked.diagnostics
    );
}

#[test]
fn an_organizer_plays_one_character_per_segment() {
    let checked = run(
        "",
        &[
            ("people/a.toml", npc("A", "org-evzen", "patro-1", "")),
            ("people/b.toml", npc("B", "org-evzen", "patro-1", "")),
            ("people/c.toml", npc("C", "org-evzen", "patro-2", "")),
            ("people/d.toml", npc("D", "org-evzen", "all", "")),
            ("people/e.toml", npc("E", "org-evzen", "all", "")),
        ],
    );
    let warnings: Vec<_> = checked
        .diagnostics
        .iter()
        .filter(|d| d.message.contains("already plays"))
        .collect();
    assert_eq!(warnings.len(), 1, "{:?}", checked.diagnostics);
    assert_eq!(warnings[0].file, "people/b.toml");
    assert!(
        warnings[0]
            .message
            .contains("Evžen already plays “A” in “Patro 1”")
    );
}

#[test]
fn evzentura_characters_need_a_place_and_an_organizer() {
    let files = [
        ("people/a.toml", npc("A", "", "", "")),
        ("people/b.toml", npc("B", "org-evzen", "patro-1", "")),
        ("people/c.toml", npc("C", "", "all", "hints = true\n")),
    ];
    let evz = run("evzentura", &files);
    let a = messages(&evz, Severity::Warning, "people/a.toml");
    assert!(a.iter().any(|m| m.contains("no place (`room`)")), "{a:?}");
    assert!(a.iter().any(|m| m.contains("no organizer")), "{a:?}");
    assert_eq!(
        messages(&evz, Severity::Warning, "people/b.toml"),
        Vec::<String>::new()
    );
    // A hint giver can be a prop that nobody plays.
    assert_eq!(
        messages(&evz, Severity::Warning, "people/c.toml"),
        Vec::<String>::new()
    );
    // A LARP does not ask for floors.
    let larp = run("", &files);
    assert_eq!(
        messages(&larp, Severity::Warning, "people/a.toml"),
        Vec::<String>::new()
    );
}

#[test]
fn adventure_players_need_no_sheet_or_goals() {
    let player = "[person]\nname = \"Tým\"\nrole = \"player\"\n".to_owned();
    let decision = "[decision]\ntitle = \"Kudy\"\nowners = [\"tym\"]\n\n[[decision.option]]\nlabel = \"Vlevo\"\n"
        .to_owned();
    let files = [("people/tym.toml", player), ("actions/kudy.toml", decision)];
    let adv = run("adventura", &files);
    assert_eq!(
        messages(&adv, Severity::Warning, "people/tym.toml"),
        Vec::<String>::new()
    );
    let larp = run("larp", &files);
    let warned = messages(&larp, Severity::Warning, "people/tym.toml");
    assert!(warned.iter().any(|m| m.contains("backstory")), "{warned:?}");
    assert!(warned.iter().any(|m| m.contains("no goals")), "{warned:?}");
}

#[test]
fn the_segment_id_all_is_reserved() {
    let checked = run("", &[]);
    assert_eq!(checked.diagnostics, vec![]);
    let files: Vec<SourceFile> = [
        ("game.toml", game_toml("")),
        (
            "segments.toml",
            "[[segment]]\nid = \"all\"\nname = \"Vše\"\n".to_owned(),
        ),
    ]
    .into_iter()
    .map(|(p, text)| SourceFile {
        path: p.to_owned(),
        text,
    })
    .collect();
    let checked = load(&files);
    assert!(
        checked
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error && d.message.contains("reserved")),
        "{:?}",
        checked.diagnostics
    );
}

#[test]
fn an_evzentura_character_standing_in_a_place_has_a_floor_and_one_per_organizer_there() {
    let rooms = "[[room]]\nid = \"patro-1\"\nname = \"Patro 1\"\n".to_owned();
    let files = [
        ("rooms.toml", rooms),
        (
            "people/a.toml",
            npc("A", "org-evzen", "", "room = \"patro-1\"\n"),
        ),
        (
            "people/b.toml",
            npc("B", "org-evzen", "", "room = \"patro-1\"\n"),
        ),
    ];
    let evz = run("evzentura", &files);
    assert!(
        messages(&evz, Severity::Warning, "people/a.toml").is_empty(),
        "a place is enough: {:?}",
        evz.diagnostics
    );
    let b = messages(&evz, Severity::Warning, "people/b.toml");
    assert!(
        b.iter()
            .any(|m| m.contains("Evžen already plays “A” in “Patro 1”")),
        "{b:?}"
    );
}

#[test]
fn a_whole_game_character_with_a_place_is_not_cast_twice() {
    let rooms = "[[room]]\nid = \"patro-1\"\nname = \"Patro 1\"\n".to_owned();
    let files = [
        ("rooms.toml", rooms),
        (
            "people/a.toml",
            npc("A", "org-evzen", "", "room = \"patro-1\"\n"),
        ),
        (
            "people/b.toml",
            npc("B", "org-evzen", "all", "room = \"patro-1\"\n"),
        ),
    ];
    let evz = run("evzentura", &files);
    assert!(
        !evz.diagnostics
            .iter()
            .any(|d| d.message.contains("already plays")),
        "`segment = \"all\"` wins over the place: {:?}",
        evz.diagnostics
    );
}
