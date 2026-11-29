//! Rules from `rules.toml` in the graph data.

use larp_graph::{RuleView, build};
use larp_model::{SourceFile, load};

fn files(rules: &str) -> Vec<SourceFile> {
    [
        ("game.toml", "[game]\ntitle = \"Hra\"\nlanguage = \"cs\"\n"),
        (
            "segments.toml",
            "[[segment]]\nid = \"patro-1\"\nname = \"Patro 1\"\n",
        ),
        ("rules.toml", rules),
    ]
    .iter()
    .map(|(path, text)| SourceFile {
        path: (*path).to_owned(),
        text: (*text).to_owned(),
    })
    .collect()
}

#[test]
fn rules_are_listed_in_file_order_with_their_segment() {
    let rules = "[[rule]]\nid = \"casomira\"\nname = \"Časomíra Nicoty\"\ntext = \"Nicota pohlcuje hru.\"\n\n\
                 [[rule]]\nid = \"tlumocnici\"\nname = \"Tlumočníci\"\nsegment = \"patro-1\"\n";
    let checked = load(&files(rules));
    let game = checked.game.as_ref().expect("loads");
    let data = build(game, &checked.diagnostics, None);
    assert_eq!(
        data.rules,
        [
            RuleView {
                id: "casomira".into(),
                name: "Časomíra Nicoty".into(),
                text: "Nicota pohlcuje hru.".into(),
                segment: None,
            },
            RuleView {
                id: "tlumocnici".into(),
                name: "Tlumočníci".into(),
                text: String::new(),
                segment: Some("patro-1".into()),
            },
        ]
    );
}

#[test]
fn a_rule_in_an_unknown_segment_or_with_a_taken_id_is_an_error() {
    let rules = "[[rule]]\nid = \"a\"\nname = \"A\"\nsegment = \"patro-9\"\n\n[[rule]]\nid = \"patro-1\"\nname = \"B\"\n";
    let checked = load(&files(rules));
    assert!(checked.game.is_none());
    let errors: Vec<&str> = checked
        .diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert!(errors.iter().any(|m| m.contains("patro-9")), "{errors:?}");
    assert!(
        errors
            .iter()
            .any(|m| m.contains("`patro-1` is already used")),
        "{errors:?}"
    );
}

#[test]
fn links_in_rule_text_are_expanded_and_checked() {
    let blocks = "[[block]]\nid = \"datum\"\ntext = \"29. listopadu\"\n";
    let mut fs = files("[[rule]]\nid = \"r\"\nname = \"R\"\ntext = \"Platí od [[datum]].\"\n");
    fs.push(SourceFile {
        path: "blocks.toml".into(),
        text: blocks.into(),
    });
    let checked = load(&fs);
    let game = checked.game.as_ref().expect("loads");
    assert!(
        checked.diagnostics.is_empty(),
        "the block is used: {:?}",
        checked.diagnostics
    );
    let data = build(game, &checked.diagnostics, None);
    assert_eq!(data.rules[0].text, "Platí od 29. listopadu.");
    let checked = load(&files(
        "[[rule]]\nid = \"r\"\nname = \"R\"\ntext = \"Od [[datm]].\"\n",
    ));
    assert!(checked.game.is_none(), "an unknown link is an error");
}

#[test]
fn rules_file_shape() {
    // No rules.toml, or an empty one: no rules.
    let mut fs = files("");
    let checked = load(&fs);
    assert_eq!(
        build(checked.game.as_ref().expect("loads"), &[], None).rules,
        []
    );
    fs.retain(|f| f.path != "rules.toml");
    assert!(load(&fs).game.is_some());
    // An unknown key or a missing name is an error.
    for bad in [
        "[[rule]]\nid = \"r\"\nname = \"R\"\ncolor = \"#ffffff\"\n",
        "[[rule]]\nid = \"r\"\n",
    ] {
        assert!(load(&files(bad)).game.is_none(), "{bad}");
    }
}
