//! Behavior of `larp_model::load` on small in-memory games.

use larp_model::{Checked, Severity, SourceFile, load};

const GAME: &str = "[game]\ntitle = \"Test\"\nlanguage = \"en\"\n";
const PERSON: &str = "[person]\nname = \"Ann\"\nrole = \"player\"\n";

fn run(files: &[(&str, &str)]) -> Checked {
    let files: Vec<SourceFile> = files
        .iter()
        .map(|(path, text)| SourceFile {
            path: (*path).to_owned(),
            text: (*text).to_owned(),
        })
        .collect();
    load(&files)
}

/// Messages of all diagnostics with the given severity.
fn messages(checked: &Checked, severity: Severity) -> Vec<&str> {
    checked
        .diagnostics
        .iter()
        .filter(|d| d.severity == severity)
        .map(|d| d.message.as_str())
        .collect()
}

#[test]
fn minimal_game_is_valid() {
    let checked = run(&[("game.toml", GAME)]);
    assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
    assert_eq!(checked.game.unwrap().meta.title, "Test");
}

#[test]
fn missing_game_toml_is_an_error() {
    let checked = run(&[]);
    assert!(checked.game.is_none());
    assert_eq!(
        messages(&checked, Severity::Error),
        ["game.toml is missing"]
    );
}

#[test]
fn toml_syntax_error_has_a_span() {
    let checked = run(&[("game.toml", "[game\n")]);
    let d = &checked.diagnostics[0];
    assert_eq!(d.severity, Severity::Error);
    assert_eq!(d.file, "game.toml");
    assert!(d.span.is_some());
}

#[test]
fn unknown_key_is_an_error() {
    let checked = run(&[("game.toml", &format!("{GAME}subtitle = \"x\"\n"))]);
    assert!(checked.game.is_none());
    assert!(messages(&checked, Severity::Error)[0].contains("subtitle"));
}

#[test]
fn file_name_must_be_a_valid_id() {
    let checked = run(&[
        ("game.toml", GAME),
        ("actions/Bad Name.toml", "[action]\ntitle = \"x\"\n"),
    ]);
    assert!(messages(&checked, Severity::Error)[0].contains("file name is not a valid id"));
}

#[test]
fn action_file_needs_exactly_one_table() {
    let both = "[action]\ntitle = \"a\"\n[decision]\ntitle = \"d\"\n";
    let checked = run(&[("game.toml", GAME), ("actions/x.toml", both)]);
    assert!(messages(&checked, Severity::Error)[0].contains("both"));

    let checked = run(&[("game.toml", GAME), ("actions/x.toml", "")]);
    assert!(messages(&checked, Severity::Error)[0].contains("neither"));
}

#[test]
fn unknown_reference_suggests_the_closest_id() {
    let items = "[[item]]\nid = \"rusty-key\"\nname = \"Key\"\nstarting = true\n";
    let action = "[action]\ntitle = \"Open\"\nneeds = [\"rusty-kee\"]\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("items.toml", items),
        ("actions/open.toml", action),
    ]);
    let error = checked
        .diagnostics
        .iter()
        .find(|d| d.severity == Severity::Error)
        .unwrap();
    assert_eq!(error.file, "actions/open.toml");
    assert_eq!(error.help.as_deref(), Some("did you mean `rusty-key`?"));
    assert_eq!(&action[error.span.clone().unwrap()], "\"rusty-kee\"");
}

#[test]
fn reference_of_the_wrong_kind_is_an_error() {
    let action = "[action]\ntitle = \"x\"\nneeds = [\"ann\"]\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("people/ann.toml", PERSON),
        ("actions/x.toml", action),
    ]);
    assert_eq!(
        messages(&checked, Severity::Error),
        ["`ann` is a person, but a need must be an item or an info"]
    );
}

#[test]
fn duplicate_ids_are_an_error() {
    let rooms = "[[room]]\nid = \"ann\"\nname = \"Ann's room\"\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("people/ann.toml", PERSON),
        ("rooms.toml", rooms),
    ]);
    assert!(messages(&checked, Severity::Error)[0].contains("already used by a person"));
}

#[test]
fn needed_but_never_given_is_an_error() {
    let info = "[[info]]\nid = \"secret\"\nname = \"Secret\"\n";
    let action = "[action]\ntitle = \"x\"\nneeds = [\"secret\"]\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("info.toml", info),
        ("actions/x.toml", action),
    ]);
    assert_eq!(
        messages(&checked, Severity::Error),
        ["`secret` is needed here, but nothing gives it"]
    );
}

#[test]
fn item_given_but_never_needed_is_a_warning_unless_ending() {
    let action = "[action]\ntitle = \"x\"\ngives = [\"coin\"]\n";
    let item = "[[item]]\nid = \"coin\"\nname = \"Coin\"\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("items.toml", item),
        ("actions/x.toml", action),
    ]);
    assert!(checked.game.is_some(), "warnings must not block the game");
    assert_eq!(
        messages(&checked, Severity::Warning),
        ["`coin` is never needed by any action"]
    );
    assert_eq!(checked.diagnostics[0].topic, larp_model::Topic::Unused);

    let ending = format!("{item}ending = true\n");
    let checked = run(&[
        ("game.toml", GAME),
        ("items.toml", &ending),
        ("actions/x.toml", action),
    ]);
    assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
}

#[test]
fn loop_of_actions_is_a_warning() {
    let info = "[[info]]\nid = \"egg\"\nname = \"Egg\"\n\n[[info]]\nid = \"hen\"\nname = \"Hen\"\n";
    let egg = "[action]\ntitle = \"Lay\"\nneeds = [\"hen\"]\ngives = [\"egg\"]\n";
    let hen = "[action]\ntitle = \"Hatch\"\nneeds = [\"egg\"]\ngives = [\"hen\"]\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("info.toml", info),
        ("actions/lay.toml", egg),
        ("actions/hatch.toml", hen),
    ]);
    let warnings = messages(&checked, Severity::Warning);
    assert_eq!(
        warnings.len(),
        1,
        "one warning for the whole cycle: {warnings:?}"
    );
    assert!(
        warnings[0].contains("“Lay” waits for `hen` from “Hatch”"),
        "{warnings:?}"
    );
    assert!(
        warnings[0].contains("“Hatch” waits for `egg` from “Lay”"),
        "{warnings:?}"
    );
    assert_eq!(checked.diagnostics[0].topic, larp_model::Topic::Cycle);
}

#[test]
fn info_nobody_knows_is_reported() {
    // Not given, not starting, nobody owns it: it floats outside the game.
    let checked = run(&[
        ("game.toml", GAME),
        ("info.toml", "[[info]]\nid = \"lore\"\nname = \"Lore\"\n"),
    ]);
    assert_eq!(
        messages(&checked, Severity::Warning),
        ["`lore` is not used by any action"]
    );
}

#[test]
fn a_cycle_names_what_is_stuck_behind_it_and_nothing_twice() {
    let info = format!(
        "{}\n{}\n{}",
        infos(&["egg", "hen", "omelette"]),
        ending("win"),
        ending("lose")
    );
    let lay = "[action]\ntitle = \"Lay\"\nneeds = [\"hen\"]\ngives = [\"egg\"]\n";
    let hatch = "[action]\ntitle = \"Hatch\"\nneeds = [\"egg\"]\ngives = [\"hen\"]\n";
    let cook = "[action]\ntitle = \"Cook\"\nneeds = [\"egg\"]\ngives = [\"omelette\"]\n";
    let dine = "[decision]\ntitle = \"Dinner\"\n\n[[decision.option]]\nlabel = \"Omelette\"\nneeds = [\"omelette\"]\ngives = [\"win\"]\n\n[[decision.option]]\nlabel = \"Hungry\"\ngives = [\"lose\"]\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("info.toml", &info),
        ("actions/lay.toml", lay),
        ("actions/hatch.toml", hatch),
        ("actions/cook.toml", cook),
        ("actions/dinner.toml", dine),
    ]);
    let cycle: Vec<&larp_model::Diagnostic> = checked
        .diagnostics
        .iter()
        .filter(|d| d.topic == larp_model::Topic::Cycle)
        .collect();
    assert_eq!(cycle.len(), 1, "{:?}", checked.diagnostics);
    let m = &cycle[0].message;
    assert!(
        m.contains("never happen either: “Cook”, option “Dinner → Omelette”"),
        "{m}"
    );
    assert!(cycle[0].span.is_some(), "points at the line");
    // Neither Cook nor the option is reported again by the simulation.
    assert!(
        !checked
            .diagnostics
            .iter()
            .any(|d| d.message.contains("can never")),
        "{:?}",
        checked.diagnostics
    );
}

#[test]
fn an_action_needing_only_what_it_gives_is_a_cycle_of_one() {
    let info = format!("{}\n{}", infos(&["proof"]), ending("win"));
    let act = "[action]\ntitle = \"Prove\"\nneeds = [\"proof\"]\ngives = [\"proof\", \"win\"]\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("info.toml", &info),
        ("actions/prove.toml", act),
    ]);
    assert!(
        checked
            .diagnostics
            .iter()
            .any(|d| d.topic == larp_model::Topic::Cycle
                && d.message.contains("“Prove” waits for `proof` from “Prove”")),
        "{:?}",
        checked.diagnostics
    );
}

#[test]
fn info_nobody_needs_is_not_reported() {
    // Info is knowledge: said by someone, given by an action or lying around, needed by no one.
    let info = "[[info]]\nid = \"winter\"\nname = \"Winter is coming\"\nowners = [\"ann\"]\nstarting = true\n\n[[info]]\nid = \"lore\"\nname = \"Lore\"\nowners = [\"ann\"]\n\n[[info]]\nid = \"news\"\nname = \"News\"\n";
    let action = "[action]\ntitle = \"Tell\"\ngives = [\"news\"]\n";
    let checked = run(&[
        ("game.toml", GAME),
        (
            "people/ann.toml",
            "[person]\nname = \"Ann\"\nrole = \"npc\"\n",
        ),
        ("info.toml", info),
        ("actions/tell.toml", action),
    ]);
    assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
}

const FLOORS: &str = "[[segment]]\nid = \"f1\"\nname = \"Floor 1\"\n\n[[segment]]\nid = \"f2\"\nname = \"Floor 2\"\n\n[[segment]]\nid = \"f3\"\nname = \"Floor 3\"\n";

fn action(segment: &str, title: &str, needs: &[&str], gives: &[&str]) -> String {
    let list = |l: &[&str]| {
        l.iter()
            .map(|x| format!("\"{x}\""))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "[action]\nsegment = \"{segment}\"\ntitle = \"{title}\"\nneeds = [{}]\ngives = [{}]\n",
        list(needs),
        list(gives)
    )
}

fn infos(ids: &[&str]) -> String {
    ids.iter()
        .map(|id| format!("[[info]]\nid = \"{id}\"\nname = \"{id}\"\n"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn needing_what_only_a_later_segment_gives_is_bad_causality() {
    let checked = run(&[
        ("game.toml", GAME),
        ("segments.toml", FLOORS),
        (
            "info.toml",
            &format!("{}\n{}", infos(&["sorry"]), ending("win")),
        ),
        (
            "actions/apology.toml",
            &action("f1", "Apologize", &["sorry"], &["win"]),
        ),
        (
            "actions/blame.toml",
            &action("f3", "Blame", &[], &["sorry"]),
        ),
    ]);
    let d = checked
        .diagnostics
        .iter()
        .find(|d| d.message.contains("only a later segment gives it"))
        .expect("causality warning");
    assert_eq!(d.file, "actions/apology.toml");
    assert!(
        d.message.contains("`sorry` is needed in Floor 1")
            && d.message.contains("“Blame” (Floor 3)"),
        "{}",
        d.message
    );
    assert_eq!(d.topic, larp_model::Topic::Causality);
    // The same thing given on the same floor as well: fine.
    let checked = run(&[
        ("game.toml", GAME),
        ("segments.toml", FLOORS),
        (
            "info.toml",
            &format!("{}\n{}", infos(&["sorry"]), ending("win")),
        ),
        (
            "actions/apology.toml",
            &action("f1", "Apologize", &["sorry"], &["win"]),
        ),
        (
            "actions/blame.toml",
            &action("f3", "Blame", &[], &["sorry"]),
        ),
        (
            "actions/early.toml",
            &action("f1", "Early blame", &[], &["sorry"]),
        ),
    ]);
    assert!(
        !checked
            .diagnostics
            .iter()
            .any(|d| d.topic == larp_model::Topic::Causality),
        "{:?}",
        checked.diagnostics
    );
}

/// The lobby; Floor 2, locked by `open-2`; the lift, a subplace of Floor 2; Ann stands in the lift.
const PLACES: &str = "[[room]]\nid = \"lobby\"\nname = \"Lobby\"\n\n\
    [[room]]\nid = \"floor-2\"\nname = \"Floor 2\"\nopened_by = \"open-2\"\n\n\
    [[room]]\nid = \"lift\"\nname = \"Lift\"\nparent = \"floor-2\"\n";

/// An action owned by `owner` (a place or a person), with no segment.
fn placed(owner: &str, title: &str, needs: &[&str], gives: &[&str]) -> String {
    action("x", title, needs, gives).replace("segment = \"x\"", &format!("owners = [\"{owner}\"]"))
}

fn in_places(extra: &[(&str, &str)]) -> Checked {
    let ann = "[person]\nname = \"Ann\"\nrole = \"npc\"\nroom = \"lift\"\n";
    let info = format!("{}\n{}", infos(&["open-2", "key"]), ending("win"));
    let mut files = vec![
        ("game.toml", GAME),
        ("rooms.toml", PLACES),
        ("people/ann.toml", ann),
        ("info.toml", info.as_str()),
    ];
    files.extend_from_slice(extra);
    run(&files)
}

#[test]
fn actions_in_a_locked_place_or_its_subplaces_that_skip_the_key_are_reported() {
    let door = placed("lobby", "Door", &[], &["open-2"]);
    let key = placed("floor-2", "Key", &["open-2"], &["key"]);
    // "Win" needs the key, which needs the opening: it waits for the place. Fine.
    let win = placed("ann", "Win", &["key"], &["win"]);
    let checked = in_places(&[
        ("actions/door.toml", &door),
        ("actions/find-key.toml", &key),
        ("actions/finish.toml", &win),
    ]);
    assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
    // Ann stands in the lift, inside Floor 2: "Win" needing nothing can happen before it opens.
    let win = placed("ann", "Win", &[], &["win"]);
    let checked = in_places(&[
        ("actions/door.toml", &door),
        ("actions/find-key.toml", &key),
        ("actions/finish.toml", &win),
    ]);
    let d = checked
        .diagnostics
        .iter()
        .find(|d| d.message.contains("is locked by"))
        .expect("lock warning");
    assert!(
        d.message.contains("Floor 2 is locked by `open-2`") && d.message.contains("“Win”"),
        "{}",
        d.message
    );
    assert!(!d.message.contains("“Key”"), "{}", d.message);
    assert_eq!(
        (d.file.as_str(), d.topic),
        ("rooms.toml", larp_model::Topic::Causality)
    );
}

#[test]
fn a_key_found_only_inside_the_place_it_unlocks_is_bad_causality() {
    let door = placed("lift", "Door", &[], &["open-2"]);
    let win = placed("floor-2", "Win", &["open-2"], &["win"]);
    let checked = in_places(&[("actions/door.toml", &door), ("actions/finish.toml", &win)]);
    let found: Vec<&str> = checked
        .diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert!(
        found.iter().any(|m| m
            .contains("`open-2` unlocks Floor 2, but it can only be got inside it (from “Door”)")),
        "{found:?}"
    );
    assert!(
        !found.iter().any(|m| m.contains("can happen without it")),
        "the action that opens it is not also an early action: {found:?}"
    );
}

#[test]
fn a_key_nobody_gives_or_has_is_a_missing_step_not_unused() {
    let win = placed("lobby", "Win", &[], &["win"]);
    let checked = in_places(&[("actions/finish.toml", &win)]);
    let missing: Vec<&str> = checked
        .diagnostics
        .iter()
        .filter(|d| d.topic == larp_model::Topic::Missing)
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        missing,
        ["`open-2` unlocks Floor 2, but no action gives it"]
    );
    // A starting key that nobody has: where does it come from?
    let info = format!(
        "[[info]]\nid = \"open-2\"\nname = \"o\"\nstarting = true\n\n{}\n{}",
        infos(&["key"]),
        ending("win")
    );
    let checked = run(&[
        ("game.toml", GAME),
        ("rooms.toml", PLACES),
        ("info.toml", &info),
        ("actions/finish.toml", &win),
    ]);
    assert!(
        checked.diagnostics.iter().any(|d| d
            .message
            .contains("`open-2` unlocks Floor 2, but it is `starting` and nobody has it")),
        "{:?}",
        checked.diagnostics
    );
}

#[test]
fn a_locked_subplace_inside_a_locked_place_needs_its_own_key() {
    // The office is in Floor 2 (key `open-2`) and has its own key: an action there needing only
    // `open-2` skips the office key.
    let rooms = format!(
        "{PLACES}\n[[room]]\nid = \"office\"\nname = \"Office\"\nparent = \"floor-2\"\nopened_by = \"key\"\n"
    );
    let info = format!("{}\n{}", infos(&["open-2", "key"]), ending("win"));
    let door = placed("lobby", "Door", &[], &["open-2"]);
    let key = placed("floor-2", "Key", &["open-2"], &["key"]);
    let win = placed("office", "Win", &["open-2"], &["win"]);
    let checked = run(&[
        ("game.toml", GAME),
        ("rooms.toml", &rooms),
        ("info.toml", &info),
        ("actions/door.toml", &door),
        ("actions/find-key.toml", &key),
        ("actions/finish.toml", &win),
    ]);
    let locks: Vec<&str> = checked
        .diagnostics
        .iter()
        .filter(|d| d.message.contains("is locked by"))
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(locks.len(), 1, "{locks:?}");
    assert!(
        locks[0].contains("Office is locked by `key`") && locks[0].contains("“Win”"),
        "{locks:?}"
    );
}

#[test]
fn a_starting_thing_needed_also_outside_any_segment_still_counts_its_first_segment() {
    let info = format!(
        "[[info]]\nid = \"open-3\"\nname = \"o\"\nstarting = true\n\n{}",
        ending("win")
    );
    let loose = "[action]\ntitle = \"Loose\"\nneeds = [\"open-3\"]\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("segments.toml", FLOORS),
        ("info.toml", &info),
        ("actions/loose.toml", loose),
        (
            "actions/finish.toml",
            &action("f3", "Win", &["open-3"], &["win"]),
        ),
    ]);
    assert!(
        checked
            .diagnostics
            .iter()
            .any(|d| d.message.contains("`open-3` is first needed in Floor 3")),
        "{:?}",
        checked.diagnostics
    );
}

#[test]
fn an_action_happening_in_a_locked_place_needs_its_key_and_names_a_known_place() {
    // Owned by nobody in particular, but it happens in the lift (inside the locked Floor 2).
    let win =
        placed("lobby", "Win", &[], &["win"]).replace("owners = [\"lobby\"]", "room = \"lift\"");
    let checked = in_places(&[("actions/finish.toml", &win)]);
    assert!(
        checked
            .diagnostics
            .iter()
            .any(|d| d.message.contains("Floor 2 is locked by `open-2`")
                && d.message.contains("“Win”")),
        "{:?}",
        checked.diagnostics
    );
    let nowhere =
        placed("lobby", "Win", &[], &["win"]).replace("owners = [\"lobby\"]", "room = \"attic\"");
    let checked = in_places(&[("actions/finish.toml", &nowhere)]);
    assert!(
        messages(&checked, Severity::Error)
            .iter()
            .any(|m| m.contains("attic")),
        "{:?}",
        checked.diagnostics
    );
}

#[test]
fn places_name_known_parents_keys_and_never_contain_themselves() {
    let rooms = "[[room]]\nid = \"a\"\nname = \"A\"\nparent = \"b\"\n\n[[room]]\nid = \"b\"\nname = \"B\"\nparent = \"a\"\n\n\
                 [[room]]\nid = \"c\"\nname = \"C\"\nparent = \"nowhere\"\nopened_by = \"no-key\"\n";
    let ann = "[person]\nname = \"Ann\"\nrole = \"npc\"\nroom = \"attic\"\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("rooms.toml", rooms),
        ("people/ann.toml", ann),
    ]);
    let errors = messages(&checked, Severity::Error);
    for part in [
        "`a` is inside itself",
        "`b` is inside itself",
        "nowhere",
        "no-key",
        "attic",
    ] {
        assert!(
            errors.iter().any(|m| m.contains(part)),
            "{part}: {errors:?}"
        );
    }
}

#[test]
fn a_character_acting_only_after_being_removed_is_reported() {
    let people = [
        (
            "people/horse.toml",
            "[person]\nname = \"Horse\"\nrole = \"npc\"\n",
        ),
        (
            "people/boy.toml",
            "[person]\nname = \"Boy\"\nrole = \"npc\"\n",
        ),
    ];
    let info = format!(
        "[[info]]\nid = \"swallowed\"\nname = \"Swallowed\"\nremoves = [\"horse\"]\n\n{}",
        ending("win")
    );
    let swallow =
        "[action]\ntitle = \"Nothing comes\"\nowners = [\"boy\"]\ngives = [\"swallowed\"]\n";
    let neigh = |needs: &str| {
        format!(
            "[action]\ntitle = \"Neigh\"\nowners = [\"horse\"]\nneeds = [{needs}]\ngives = [\"win\"]\n"
        )
    };
    let late = neigh("\"swallowed\"");
    let checked = run(&[
        ("game.toml", GAME),
        people[0],
        people[1],
        ("info.toml", &info),
        ("actions/swallow.toml", swallow),
        ("actions/neigh.toml", &late),
    ]);
    let d = checked
        .diagnostics
        .iter()
        .find(|d| d.message.contains("out of the game"))
        .expect("removal warning");
    assert_eq!(
        d.message,
        "“Neigh” can only happen after `swallowed`, which takes Horse out of the game"
    );
    // Before it (needing nothing): fine.
    let early = neigh("");
    let checked = run(&[
        ("game.toml", GAME),
        people[0],
        people[1],
        ("info.toml", &info),
        ("actions/swallow.toml", swallow),
        ("actions/neigh.toml", &early),
    ]);
    assert!(
        !checked
            .diagnostics
            .iter()
            .any(|d| d.message.contains("out of the game")),
        "{:?}",
        checked.diagnostics
    );
    // A shared action someone still in the game can do: fine.
    let shared = late.replace("owners = [\"horse\"]", "owners = [\"horse\", \"boy\"]");
    let checked = run(&[
        ("game.toml", GAME),
        people[0],
        people[1],
        ("info.toml", &info),
        ("actions/swallow.toml", swallow),
        ("actions/neigh.toml", &shared),
    ]);
    assert!(
        !checked
            .diagnostics
            .iter()
            .any(|d| d.message.contains("out of the game")),
        "{:?}",
        checked.diagnostics
    );
    // An unknown removed character is an error.
    let bad = info.replace("removes = [\"horse\"]", "removes = [\"pony\"]");
    let checked = run(&[("game.toml", GAME), people[0], ("info.toml", &bad)]);
    assert!(
        messages(&checked, Severity::Error)
            .iter()
            .any(|m| m.contains("pony")),
        "{:?}",
        checked.diagnostics
    );
}

#[test]
fn a_starting_thing_nobody_has_that_appears_mid_game_is_a_missing_step() {
    let info = format!(
        "[[info]]\nid = \"open-3\"\nname = \"Floor 3 open\"\nstarting = true\n\n[[info]]\nid = \"map\"\nname = \"Map\"\nstarting = true\n\n{}",
        ending("win")
    );
    let checked = run(&[
        ("game.toml", GAME),
        ("segments.toml", FLOORS),
        ("info.toml", &info),
        ("actions/look.toml", &action("f1", "Look", &["map"], &[])),
        (
            "actions/finish.toml",
            &action("f3", "Win", &["open-3"], &["win"]),
        ),
    ]);
    let missing: Vec<&str> = checked
        .diagnostics
        .iter()
        .filter(|d| d.topic == larp_model::Topic::Missing)
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        missing,
        [
            "`open-3` is first needed in Floor 3, but it is `starting` and nobody has it: where does it come from?"
        ],
        "the map is needed on the first floor, so lying around at the start is fine"
    );
}

#[test]
fn invalid_color_is_an_error() {
    let person = format!("{PERSON}color = \"blue\"\n");
    let checked = run(&[("game.toml", GAME), ("people/ann.toml", &person)]);
    assert_eq!(
        messages(&checked, Severity::Error),
        ["`blue` is not a color"]
    );
}

#[test]
fn czech_text_is_accepted() {
    let game = "[game]\ntitle = \"Ztracené opatství\"\nlanguage = \"cs\"\n";
    let person = "[person]\nname = \"Bratr Anselm\"\nrole = \"npc\"\n";
    let checked = run(&[("game.toml", game), ("people/brother-anselm.toml", person)]);
    let game = checked.game.unwrap();
    assert_eq!(game.meta.title, "Ztracené opatství");
}

#[test]
fn unknown_file_is_a_warning() {
    let checked = run(&[("game.toml", GAME), ("notes.toml", "")]);
    assert!(checked.game.is_some());
    assert_eq!(
        messages(&checked, Severity::Warning),
        ["unknown file, ignored"]
    );
}

// ---------- level 3: playthroughs ----------

const KEY: &str = "[[item]]\nid = \"key\"\nname = \"Key\"\nstarting = true\n";

fn ending(id: &str) -> String {
    format!("[[info]]\nid = \"{id}\"\nname = \"{id}\"\nending = true\n")
}

#[test]
fn info_cannot_be_used_up() {
    let info = "[[info]]\nid = \"rumor\"\nname = \"Rumor\"\nstarting = true\n";
    let action = "[action]\ntitle = \"x\"\nuses = [\"rumor\"]\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("info.toml", info),
        ("actions/x.toml", action),
    ]);
    assert_eq!(
        messages(&checked, Severity::Error),
        ["`rumor` is an info, but a use must be an item"]
    );
}

#[test]
fn simulation_finds_every_ending_with_a_route() {
    let decision = "[decision]\ntitle = \"Door\"\n\n[[decision.option]]\nlabel = \"Open\"\nneeds = [\"key\"]\ngives = [\"win\"]\n\n[[decision.option]]\nlabel = \"Flee\"\ngives = [\"lose\"]\n";
    let info = format!("{}\n{}", ending("win"), ending("lose"));
    let checked = run(&[
        ("game.toml", GAME),
        ("items.toml", KEY),
        ("info.toml", &info),
        ("actions/door.toml", decision),
    ]);
    assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
    let p = checked.playthroughs.unwrap();
    assert_eq!(p.endings.len(), 2);
    let win = p
        .endings
        .iter()
        .find(|(id, _)| id.as_str() == "win")
        .unwrap()
        .1;
    assert_eq!(win, &["Door → Open"]);
}

#[test]
fn used_up_item_makes_competing_choices_exclusive() {
    // Both actions use the single key: each playthrough can reach only one ending.
    let a = "[action]\ntitle = \"Open chest\"\nuses = [\"key\"]\ngives = [\"gold\"]\n";
    let b = "[action]\ntitle = \"Open cell\"\nuses = [\"key\"]\ngives = [\"freedom\"]\n";
    let info = format!("{}\n{}", ending("gold"), ending("freedom"));
    let checked = run(&[
        ("game.toml", GAME),
        ("items.toml", KEY),
        ("info.toml", &info),
        ("actions/chest.toml", a),
        ("actions/cell.toml", b),
    ]);
    assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
    let p = checked.playthroughs.unwrap();
    assert_eq!(
        p.endings.len(),
        2,
        "both endings reachable, on different paths"
    );
    assert_eq!(p.end_states, 2);
}

#[test]
fn needs_keeps_the_item_for_later() {
    let a = "[action]\ntitle = \"Look\"\nneeds = [\"key\"]\ngives = [\"seen\"]\n";
    let b = "[action]\ntitle = \"Open\"\nneeds = [\"key\", \"seen\"]\ngives = [\"win\"]\n";
    let info = format!(
        "[[info]]\nid = \"seen\"\nname = \"Seen\"\n\n{}",
        ending("win")
    );
    let checked = run(&[
        ("game.toml", GAME),
        ("items.toml", KEY),
        ("info.toml", &info),
        ("actions/look.toml", a),
        ("actions/open.toml", b),
    ]);
    assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
}

#[test]
fn unreachable_ending_is_an_error() {
    // Burning uses the key up before the door decision can need it.
    let burn = "[action]\ntitle = \"Melt key\"\nuses = [\"key\"]\ngives = [\"slag\"]\n";
    let door = "[action]\ntitle = \"Open door\"\nneeds = [\"key\", \"slag\"]\ngives = [\"win\"]\n";
    let info = format!(
        "[[info]]\nid = \"slag\"\nname = \"Slag\"\n\n{}",
        ending("win")
    );
    let checked = run(&[
        ("game.toml", GAME),
        ("items.toml", KEY),
        ("info.toml", &info),
        ("actions/burn.toml", burn),
        ("actions/door.toml", door),
    ]);
    let errors = messages(&checked, Severity::Error);
    assert_eq!(
        errors,
        ["ending `win` cannot be reached in any playthrough"]
    );
    assert!(
        messages(&checked, Severity::Warning)
            .iter()
            .any(|w| w.contains("“Open door” can never happen"))
    );
}

#[test]
fn stuck_playthrough_is_a_warning() {
    let decision = "[decision]\ntitle = \"Path\"\n\n[[decision.option]]\nlabel = \"Left\"\ngives = [\"win\"]\n\n[[decision.option]]\nlabel = \"Right\"\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("info.toml", &ending("win")),
        ("actions/path.toml", decision),
    ]);
    let warnings = messages(&checked, Severity::Warning);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("gets stuck"));
    assert!(warnings[0].contains("Path → Right"));
}

#[test]
fn option_that_can_never_be_chosen_is_a_warning() {
    // The torch and its ash are never there together: not a cycle, the simulation finds it.
    let decision = "[decision]\ntitle = \"Door\"\n\n[[decision.option]]\nlabel = \"Open\"\nneeds = [\"torch\", \"ash\"]\n\n[[decision.option]]\nlabel = \"Knock\"\n";
    let items = "[[item]]\nid = \"torch\"\nname = \"Torch\"\nstarting = true\n\n[[item]]\nid = \"ash\"\nname = \"Ash\"\n";
    let other = "[action]\ntitle = \"Burn\"\nuses = [\"torch\"]\ngives = [\"ash\"]\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("items.toml", items),
        ("actions/door.toml", decision),
        ("actions/burn.toml", other),
    ]);
    let warnings = messages(&checked, Severity::Warning);
    assert!(
        warnings.contains(&"option “Door → Open” can never be chosen"),
        "{warnings:?}"
    );
}

#[test]
fn a_repeatable_decision_can_be_made_again() {
    // "Again" gives `tired`; "Rest" needs it and ends the game. Only a decision made again gets
    // there.
    let decision = |repeatable: &str| {
        format!(
            "[decision]\ntitle = \"Run\"\n{repeatable}\n[[decision.option]]\nlabel = \"Again\"\ngives = [\"tired\"]\n\n[[decision.option]]\nlabel = \"Rest\"\nneeds = [\"tired\"]\ngives = [\"won\"]\n"
        )
    };
    let info = "[[info]]\nid = \"tired\"\nname = \"Tired\"\n\n[[info]]\nid = \"won\"\nname = \"Won\"\nending = true\n";
    let once = decision("");
    let checked = run(&[
        ("game.toml", GAME),
        ("info.toml", info),
        ("actions/run.toml", &once),
    ]);
    let warnings = messages(&checked, Severity::Warning);
    assert!(
        warnings.contains(&"option “Run → Rest” can never be chosen"),
        "{warnings:?}"
    );
    let again = decision("repeatable = true\n");
    let checked = run(&[
        ("game.toml", GAME),
        ("info.toml", info),
        ("actions/run.toml", &again),
    ]);
    assert_eq!(messages(&checked, Severity::Warning), Vec::<&str>::new());
    let ways = checked.playthroughs.as_ref().expect("simulated");
    assert!(
        ways.endings.keys().any(|k| k.as_str() == "won"),
        "{:?}",
        ways.endings
    );
}

#[test]
fn an_option_that_leads_back_lets_the_decision_be_made_again() {
    // Only "Again" says it leads back; that is enough for "Rest" (which needs `tired`) to happen.
    let decision = "[decision]\ntitle = \"Run\"\n\n[[decision.option]]\nlabel = \"Again\"\nback = true\ngives = [\"tired\"]\n\n[[decision.option]]\nlabel = \"Rest\"\nneeds = [\"tired\"]\ngives = [\"won\"]\n";
    let info = "[[info]]\nid = \"tired\"\nname = \"Tired\"\n\n[[info]]\nid = \"won\"\nname = \"Won\"\nending = true\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("info.toml", info),
        ("actions/run.toml", decision),
    ]);
    assert_eq!(messages(&checked, Severity::Warning), Vec::<&str>::new());
}

#[test]
fn after_an_option_without_back_the_decision_is_closed() {
    // "Die" ends it: "Go on" (which leads back) cannot come after it, so "Ghost" never happens.
    let decision = "[decision]\ntitle = \"Run\"\n\n[[decision.option]]\nlabel = \"Go on\"\nback = true\nneeds = [\"dead\"]\ngives = [\"ghost\"]\n\n[[decision.option]]\nlabel = \"Die\"\ngives = [\"dead\"]\n";
    let ghost = "[action]\ntitle = \"Haunt\"\nneeds = [\"ghost\"]\n";
    let info =
        "[[info]]\nid = \"dead\"\nname = \"Dead\"\n\n[[info]]\nid = \"ghost\"\nname = \"Ghost\"\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("info.toml", info),
        ("actions/run.toml", decision),
        ("actions/haunt.toml", ghost),
    ]);
    let warnings = messages(&checked, Severity::Warning);
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("Go on") && w.contains("never")),
        "{warnings:?}"
    );
}

#[test]
fn a_decision_where_every_option_leads_back_is_a_warning() {
    let decision =
        "[decision]\ntitle = \"Run\"\n\n[[decision.option]]\nlabel = \"Again\"\nback = true\n";
    let checked = run(&[("game.toml", GAME), ("actions/run.toml", decision)]);
    let warnings = messages(&checked, Severity::Warning);
    assert!(
        warnings.contains(&"every option of “Run” leads back to it: the decision never ends"),
        "{warnings:?}"
    );
}

#[test]
fn options_that_undo_each_other_still_reach_the_ending() {
    // Nice and Rude undo each other, so the decision can always be made again; Win still counts.
    let talk = "[decision]\ntitle = \"Talk\"\nrepeatable = true\n\n[[decision.option]]\nlabel = \"Nice\"\nchange = { trust = 1 }\n\n[[decision.option]]\nlabel = \"Rude\"\nchange = { trust = -1 }\n";
    let win =
        "[action]\ntitle = \"Win\"\nrequire = { trust = { at_least = 3 } }\ngives = [\"won\"]\n";
    let counters = "[[counter]]\nid = \"trust\"\nname = \"Trust\"\n";
    let info = "[[info]]\nid = \"won\"\nname = \"Won\"\nending = true\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("counters.toml", counters),
        ("info.toml", info),
        ("actions/talk.toml", talk),
        ("actions/win.toml", win),
    ]);
    assert!(checked.game.is_some(), "{:?}", checked.diagnostics);
    assert_eq!(messages(&checked, Severity::Warning), Vec::<&str>::new());
    let toggle = "[decision]\ntitle = \"Switch\"\nrepeatable = true\n\n[[decision.option]]\nlabel = \"On\"\nuses = [\"off\"]\ngives = [\"on\"]\n\n[[decision.option]]\nlabel = \"Off\"\nuses = [\"on\"]\ngives = [\"off\"]\n";
    let items = "[[item]]\nid = \"off\"\nname = \"Off\"\nstarting = true\n\n[[item]]\nid = \"on\"\nname = \"On\"\n";
    let lamp = "[action]\ntitle = \"Win\"\nneeds = [\"on\"]\ngives = [\"won\"]\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("items.toml", items),
        ("info.toml", info),
        ("actions/switch.toml", toggle),
        ("actions/win.toml", lamp),
    ]);
    assert!(checked.game.is_some(), "{:?}", checked.diagnostics);
}

// ---------- levels 4 and 5: people and sheets ----------

const FULL_PLAYER: &str = "[person]\nname = \"Ann\"\nrole = \"player\"\ngoals = [\"Win\"]\n\n[person.sheet]\nbackstory = \"b\"\nwhereabouts = \"w\"\n";

#[test]
fn player_without_actions_or_sheet_text_gets_warnings() {
    let checked = run(&[("game.toml", GAME), ("people/ann.toml", PERSON)]);
    let warnings = messages(&checked, Severity::Warning);
    assert!(
        warnings.iter().any(|w| w.contains("owns no action")),
        "{warnings:?}"
    );
    // One warning per character for the whole sheet, not one per missing part.
    assert!(
        warnings.contains(&"Ann: the sheet has no backstory, whereabouts, goals yet"),
        "{warnings:?}"
    );
    let sheet = checked
        .diagnostics
        .iter()
        .find(|d| d.message.contains("the sheet has no"));
    assert_eq!(sheet.map(|d| d.topic), Some(larp_model::Topic::Characters));
}

#[test]
fn player_with_actions_but_no_decision_gets_a_warning() {
    let action = "[action]\ntitle = \"x\"\nowners = [\"ann\"]\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("people/ann.toml", FULL_PLAYER),
        ("actions/x.toml", action),
    ]);
    assert_eq!(
        messages(&checked, Severity::Warning),
        ["Ann: no decision of their own"]
    );
}

#[test]
fn complete_player_with_a_decision_is_clean() {
    let decision =
        "[decision]\ntitle = \"d\"\nowners = [\"ann\"]\n\n[[decision.option]]\nlabel = \"a\"\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("people/ann.toml", FULL_PLAYER),
        ("actions/d.toml", decision),
    ]);
    assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
}

#[test]
fn relation_to_unknown_person_is_an_error() {
    let person = format!("{FULL_PLAYER}\n[[person.relation]]\nwith = \"bob\"\ntext = \"?\"\n");
    let checked = run(&[("game.toml", GAME), ("people/ann.toml", &person)]);
    assert_eq!(
        messages(&checked, Severity::Error),
        ["unknown relation `bob`, expected a person"]
    );
}

// ---------- segments ----------

const SEGMENTS: &str = "[[segment]]\nid = \"act-one\"\nname = \"Act I\"\ncolor = \"#336699\"\n";

#[test]
fn nodes_can_belong_to_segments() {
    let checked = run(&[
        ("game.toml", GAME),
        ("segments.toml", SEGMENTS),
        (
            "actions/a.toml",
            "[action]\ntitle = \"A\"\nsegment = \"act-one\"\n",
        ),
    ]);
    assert_eq!(messages(&checked, Severity::Error), Vec::<&str>::new());
    let game = checked.game.unwrap();
    assert_eq!(game.segments[0].name, "Act I");
    assert_eq!(
        game.nodes
            .values()
            .next()
            .unwrap()
            .segment()
            .unwrap()
            .get_ref()
            .as_str(),
        "act-one"
    );
}

#[test]
fn unknown_segment_and_bad_color_are_errors() {
    let checked = run(&[
        ("game.toml", GAME),
        (
            "segments.toml",
            "[[segment]]\nid = \"act-one\"\nname = \"Act I\"\ncolor = \"blue\"\n",
        ),
        (
            "actions/a.toml",
            "[action]\ntitle = \"A\"\nsegment = \"act-two\"\n",
        ),
    ]);
    let errors = messages(&checked, Severity::Error);
    assert!(errors.iter().any(|m| m.contains("act-two")), "{errors:?}");
    assert!(errors.iter().any(|m| m.contains("blue")), "{errors:?}");
}

#[test]
fn games_with_errors_are_kept_as_draft() {
    let checked = run(&[
        ("game.toml", GAME),
        (
            "actions/a.toml",
            "[action]\ntitle = \"A\"\nneeds = [\"nothing\"]\n",
        ),
    ]);
    assert!(checked.game.is_none());
    let draft = checked.draft.unwrap();
    assert_eq!(draft.nodes.len(), 1);
}

#[test]
fn valid_games_have_no_draft() {
    let checked = run(&[("game.toml", GAME)]);
    assert!(checked.game.is_some());
    assert!(checked.draft.is_none());
}

#[test]
fn map_is_loaded_and_checked() {
    let rooms =
        "[[room]]\nid = \"bar\"\nname = \"Bar\"\n\n[[room]]\nid = \"dock\"\nname = \"Dock\"\n";
    let ok = "[map]\ncells = [\"...=\", \"....\"]\nwalls = [[0, 0, 4, 0], [0, 0, 0, 2]]\n\n[map.rooms]\nbar = { x = 0, y = 0, w = 2, h = 2 }\ndock = { x = 2, y = 0 }\n";
    let checked = run(&[("game.toml", GAME), ("rooms.toml", rooms), ("map.toml", ok)]);
    assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
    let map = checked.game.unwrap().map.unwrap();
    assert_eq!(map.cells.len(), 2);
    assert_eq!(map.rooms.len(), 2);

    let bad = "[map]\ncells = [\".x\"]\n\n[map.rooms]\nbar = { x = 0, y = 0, w = 2 }\ndock = { x = 1, y = 0 }\nghost = { x = 5, y = 5 }\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("rooms.toml", rooms),
        ("map.toml", bad),
    ]);
    let errors = messages(&checked, Severity::Error);
    assert!(
        errors.iter().any(|m| m.contains("unknown tile `x`")),
        "{errors:?}"
    );
    assert!(
        errors.iter().any(|m| m.contains("unknown room `ghost`")),
        "{errors:?}"
    );
    let warnings = messages(&checked, Severity::Warning);
    assert!(
        warnings.iter().any(|m| m.contains("overlap")),
        "{warnings:?}"
    );
}

#[test]
fn map_far_away_rooms_do_not_overflow() {
    let rooms =
        "[[room]]\nid = \"bar\"\nname = \"Bar\"\n\n[[room]]\nid = \"dock\"\nname = \"Dock\"\n";
    let map = "[map]\n[map.rooms]\nbar = { x = 65535, y = 65535, w = 65535, h = 65535 }\ndock = { x = 0, y = 0 }\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("rooms.toml", rooms),
        ("map.toml", map),
    ]);
    assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
}

#[test]
fn map_diagnostics_point_at_the_line() {
    let rooms = "[[room]]\nid = \"bar\"\nname = \"Bar\"\n";
    let map = "[map]\ncells = [\"..\"]\n\n[map.rooms]\nghost = { x = 5, y = 5 }\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("rooms.toml", rooms),
        ("map.toml", map),
    ]);
    let ghost = checked
        .diagnostics
        .iter()
        .find(|d| d.message.contains("ghost"))
        .expect("unknown room reported");
    let span = ghost.span.clone().expect("has a location");
    assert!(map[span].contains("x = 5"));
}

#[test]
fn map_walls_and_presets_are_checked() {
    let rooms = "[[room]]\nid = \"bar\"\nname = \"Bar\"\n";
    let map = "[map]\ncells = [\"#\"]\nwalls = [[0, 0, 2, 2]]\n";
    let preset = "[map]\nwalls = [[3, 3, 3, 3]]\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("rooms.toml", rooms),
        ("map.toml", map),
        ("map-presets/sal.toml", preset),
    ]);
    let errors: Vec<_> = checked
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| (d.file.as_str(), d.message.as_str()))
        .collect();
    assert!(
        errors.contains(&("map.toml", "row 1: unknown tile `#`")),
        "{errors:?}"
    );
    assert!(
        errors.contains(&("map.toml", "a wall must be a horizontal or vertical line")),
        "{errors:?}"
    );
    assert!(
        errors.contains(&(
            "map-presets/sal.toml",
            "a wall must be a horizontal or vertical line"
        )),
        "{errors:?}"
    );
}

/// Two known rooms `a` and `b` placed as given; returns the map warnings and errors.
fn map_messages(a: &str, b: &str) -> (Vec<String>, Vec<String>) {
    let rooms = "[[room]]\nid = \"a\"\nname = \"Áčko\"\n\n[[room]]\nid = \"b\"\nname = \"Béčko\"\n";
    let map = format!("[map]\n[map.rooms]\na = {a}\nb = {b}\n");
    let checked = run(&[
        ("game.toml", GAME),
        ("rooms.toml", rooms),
        ("map.toml", &map),
    ]);
    (
        messages(&checked, Severity::Warning)
            .into_iter()
            .map(str::to_owned)
            .collect(),
        messages(&checked, Severity::Error)
            .into_iter()
            .map(str::to_owned)
            .collect(),
    )
}

#[test]
fn map_rooms_side_by_side_in_any_direction_do_not_overlap() {
    for b in [
        "{ x = 0, y = 5, w = 5, h = 2 }",  // b left of a
        "{ x = 10, y = 5, w = 3, h = 2 }", // b right of a
        "{ x = 5, y = 0, w = 5, h = 5 }",  // b above a
        "{ x = 5, y = 7, w = 5, h = 3 }",  // b below a
    ] {
        let (warnings, errors) = map_messages("{ x = 5, y = 5, w = 5, h = 2 }", b);
        assert!(
            warnings.is_empty() && errors.is_empty(),
            "{b}: {warnings:?} {errors:?}"
        );
    }
}

#[test]
fn map_rooms_sharing_a_cell_overlap() {
    let (warnings, _) = map_messages(
        "{ x = 5, y = 5, w = 5, h = 2 }",
        "{ x = 9, y = 6, w = 3, h = 3 }",
    );
    assert_eq!(warnings, ["rooms `a` and `b` overlap on the map"]);
}

#[test]
fn map_room_with_zero_width_or_height_is_an_error() {
    for a in [
        "{ x = 0, y = 0, w = 0, h = 1 }",
        "{ x = 0, y = 0, w = 1, h = 0 }",
    ] {
        let (_, errors) = map_messages(a, "{ x = 9, y = 9 }");
        assert_eq!(errors, ["room `a` has zero size on the map"], "{a}");
    }
}

#[test]
fn using_an_item_another_action_only_needs_is_a_choice_of_order() {
    // Reading needs the book, burning uses it up: read first and both happen, burn first and
    // reading never does, so that playthrough gets stuck.
    let book = "[[item]]\nid = \"book\"\nname = \"Book\"\nstarting = true\n";
    let burn = "[action]\ntitle = \"Burn\"\nuses = [\"book\"]\n";
    let read = "[action]\ntitle = \"Read\"\nneeds = [\"book\"]\ngives = [\"win\"]\n";
    let checked = run(&[
        ("game.toml", GAME),
        ("items.toml", book),
        ("info.toml", &ending("win")),
        ("actions/burn.toml", burn),
        ("actions/read.toml", read),
    ]);
    assert_eq!(checked.playthroughs.as_ref().unwrap().end_states, 2);
    assert_eq!(
        messages(&checked, Severity::Warning),
        ["a playthrough gets stuck without reaching any ending, after: Burn"]
    );
}
