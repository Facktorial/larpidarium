//! Levels: locked top-level places stand in for segments when a game has none.

// Test-only crate: helper functions may fail loudly; clippy treats them as non-test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use larp_graph::build;
use larp_model::{SourceFile, load};

fn files(rooms: &str) -> Vec<SourceFile> {
    [
        (
            "game.toml",
            "[game]\ntitle = \"Hra\"\nlanguage = \"cs\"\nkind = \"evzentura\"\n",
        ),
        ("rooms.toml", rooms),
        ("info.toml", "[[info]]\nid = \"open-2\"\nname = \"Open\"\n"),
        (
            "people/ann.toml",
            "[person]\nname = \"Ann\"\nrole = \"npc\"\nhints = true\nroom = \"desk\"\n",
        ),
        (
            "actions/up.toml",
            "[action]\ntitle = \"Up\"\nowners = [\"floor-1\"]\ngives = [\"open-2\"]\n",
        ),
        (
            "actions/top.toml",
            "[action]\ntitle = \"Top\"\nowners = [\"ann\"]\nneeds = [\"open-2\"]\n",
        ),
    ]
    .iter()
    .map(|(path, text)| SourceFile {
        path: (*path).to_owned(),
        text: (*text).to_owned(),
    })
    .collect()
}

/// Floor 1, then Floor 2 (locked) with a desk in it, where Ann stands.
const FLOORS: &str = "[[room]]\nid = \"floor-2\"\nname = \"Floor 2\"\nopened_by = \"open-2\"\n\n\
    [[room]]\nid = \"floor-1\"\nname = \"Floor 1\"\n\n\
    [[room]]\nid = \"desk\"\nname = \"Desk\"\nparent = \"floor-2\"\n";

fn y(rooms: &str, node: &str) -> f64 {
    let checked = load(&files(rooms));
    let game = checked.game.as_ref().expect("loads");
    let data = build(game, &checked.diagnostics, None);
    data.nodes.iter().find(|n| n.id == node).unwrap().y
}

#[test]
fn nodes_are_banded_by_the_level_of_their_owners_in_file_order() {
    // Floor 2 comes first in rooms.toml, so its band (Ann at the desk inside it) is on top.
    assert!(y(FLOORS, "top") < y(FLOORS, "up"));
}

#[test]
fn without_a_locked_top_level_place_there_are_no_levels() {
    let open = FLOORS.replace("opened_by = \"open-2\"\n", "");
    // One band: "Top" sits right of "Up" in the same row.
    assert_eq!((y(&open, "up"), y(&open, "top")), (0.0, 0.0));
}

#[test]
fn a_node_owned_on_two_levels_is_on_the_later_one_and_lines_between_levels_cross() {
    // "Up" is also owned by Ann, who stands on Floor 2 (the first level): it goes there too.
    let mut fs = files(FLOORS);
    let up = fs.iter_mut().find(|f| f.path == "actions/up.toml").unwrap();
    up.text = up.text.replace("[\"floor-1\"]", "[\"floor-1\", \"ann\"]");
    let checked = load(&fs);
    let data = build(
        checked.game.as_ref().expect("loads"),
        &checked.diagnostics,
        None,
    );
    let at = |id: &str| data.nodes.iter().find(|n| n.id == id).unwrap().y;
    assert!(
        at("up") > at("top"),
        "Floor 1 is the later level in rooms.toml order"
    );
    // "Up" (Floor 1) gives to "Top" (Floor 2): the line crosses floors.
    assert!(data.edges.iter().all(|e| e.cross), "{:?}", data.edges);
}

#[test]
fn story_segments_win_over_levels() {
    let mut fs = files(FLOORS);
    fs.push(SourceFile {
        path: "segments.toml".into(),
        text: "[[segment]]\nid = \"act\"\nname = \"Act\"\n".into(),
    });
    let checked = load(&fs);
    let data = build(
        checked.game.as_ref().expect("loads"),
        &checked.diagnostics,
        None,
    );
    assert!(
        data.edges.iter().all(|e| !e.cross),
        "no levels, one band: {:?}",
        data.edges
    );
}

#[test]
fn a_node_with_its_own_place_is_on_that_level_and_carries_it() {
    // Ann stands on Floor 2, but "Top" happens at Floor 1.
    let mut fs = files(FLOORS);
    let top = fs
        .iter_mut()
        .find(|f| f.path == "actions/top.toml")
        .unwrap();
    top.text = top.text.replace(
        "owners = [\"ann\"]",
        "owners = [\"ann\"]\nroom = \"floor-1\"",
    );
    let checked = load(&fs);
    let data = build(
        checked.game.as_ref().expect("loads"),
        &checked.diagnostics,
        None,
    );
    let node = |id: &str| data.nodes.iter().find(|n| n.id == id).unwrap();
    assert_eq!(node("top").room.as_deref(), Some("floor-1"));
    assert_eq!(node("top").y, node("up").y, "same band as Up, on Floor 1");
}

#[test]
fn a_place_sheet_lists_what_happens_there() {
    let mut fs = files(FLOORS);
    let top = fs
        .iter_mut()
        .find(|f| f.path == "actions/top.toml")
        .unwrap();
    top.text = top
        .text
        .replace("owners = [\"ann\"]", "owners = [\"ann\"]\nroom = \"desk\"");
    let checked = load(&fs);
    let game = checked.game.as_ref().expect("loads");
    let desk = larp_model::Id::parse("desk").unwrap();
    let sheet = larp_graph::schedule(game, &desk);
    let text = format!("{sheet:?}");
    assert!(text.contains("Top"), "{text}");
}
