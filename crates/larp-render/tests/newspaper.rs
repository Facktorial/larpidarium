//! Snapshots of the newspaper (HTML and LaTeX) for a small fixed game, and the issue view.
//!
//! Review changes with `cargo insta review`; accept them only when the new output is intended.

// Test-only crate: helper functions may fail loudly; clippy treats them as non-test code.
#![allow(clippy::unwrap_used)]

use larp_model::{Game, SourceFile, load};
use larp_render::{newspaper_html, newspaper_tex};

/// Two issues: one before the game without a number, one at a segment with every key. Texts
/// contain characters HTML and LaTeX must escape.
fn game() -> Game {
    let files = [
        (
            "game.toml",
            "[game]\ntitle = \"Řád & Kříž\"\nlanguage = \"cs\"\n",
        ),
        (
            "segments.toml",
            "[[segment]]\nid = \"den-2\"\nname = \"Den_2\"\n",
        ),
        (
            "people/anna.toml",
            "[person]\nname = \"Anna\"\nrole = \"npc\"\n",
        ),
        (
            "newspaper/b-ctvrtek.toml",
            "[issue]\ntitle = \"The Abbey: Times:\"\ndate = \"6. května 1943\"\nnumber = 7\n\
             segment = \"den-2\"\nlocation = \"Opatství\"\nslogan = \"Vše & nic\"\nprice = \"5 % slevy\"\n\n\
             [[issue.article]]\nheadline = \"Krypta <otevřena>\"\ntext = \"Viděla to [[anna]].\\n\\nDruhý odstavec_x.\"\n\
             author = \"Řehoř $\"\nlead = true\n\n\
             [[issue.article]]\nheadline = \"Bratr {Tomáš}\"\ntext = \"Krátce.\"\n\n\
             [[issue.article]]\nheadline = \"Šeptá se\"\nkind = \"rumor\"\ntext = \"Prý # duch.\"\n\n\
             [[issue.article]]\nheadline = \"Prodám koně\"\nkind = \"ad\"\ntext = \"Levně ~ hned.\"\n",
        ),
        (
            "newspaper/a-uvod.toml",
            "[issue]\ntitle = \"The Abbey: Times:\"\n\n[[issue.article]]\nheadline = \"Vítejte\"\nauthor = \"Redakce\"\ntext = \"Úvod.\"\n",
        ),
    ];
    let files: Vec<SourceFile> = files
        .iter()
        .map(|(p, t)| SourceFile {
            path: (*p).to_owned(),
            text: (*t).to_owned(),
        })
        .collect();
    let checked = load(&files);
    assert!(checked.game.is_some(), "{:#?}", checked.diagnostics);
    larp_model::text::expand(&checked.game.unwrap())
}

#[test]
fn issues_are_numbered_by_order_and_get_a_running_header() {
    let paper = larp_graph::newspaper(&game());
    let shown: Vec<(&str, u32, &str, &str)> = paper
        .issues
        .iter()
        .map(|i| {
            (
                i.id.as_str(),
                i.number,
                i.header.as_str(),
                i.segment.as_str(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("a-uvod", 1, "The Abbey Times", ""),
            ("b-ctvrtek", 7, "The Abbey Times", "Den_2"),
        ]
    );
    assert_eq!(
        paper.issues[1].articles[0].text,
        "Viděla to Anna.\n\nDruhý odstavec_x."
    );
}

#[test]
fn newspaper_html_matches_snapshot() {
    let g = game();
    insta::assert_snapshot!(newspaper_html(&g, &larp_graph::newspaper(&g), None).unwrap());
}

#[test]
fn newspaper_tex_matches_snapshot() {
    let g = game();
    insta::assert_snapshot!(newspaper_tex(&g, &larp_graph::newspaper(&g), None).unwrap());
}

#[test]
fn an_empty_newspaper_says_so() {
    let mut g = game();
    g.newspaper.clear();
    let paper = larp_graph::newspaper(&g);
    assert!(
        newspaper_html(&g, &paper, None)
            .unwrap()
            .contains("nemá noviny")
    );
    assert!(
        newspaper_tex(&g, &paper, None)
            .unwrap()
            .contains("nemá noviny")
    );
}

#[test]
fn issues_without_a_number_continue_after_the_one_before() {
    let mut g = game();
    // The second issue says No. 7 and the first No. 1 by default; a third without a number is 8,
    // and an issue that comes first with a written number shifts the ones after it.
    let mut third = g.newspaper.values().next().unwrap().clone();
    third.segment = g.newspaper.values().nth(1).unwrap().segment.clone();
    g.newspaper
        .insert(larp_model::Id::parse("c-pozde").unwrap(), third);
    let numbers: Vec<u32> = larp_graph::newspaper(&g)
        .issues
        .iter()
        .map(|i| i.number)
        .collect();
    assert_eq!(numbers, [1, 7, 8]);
    g.newspaper.values_mut().next().unwrap().number = Some(7);
    let numbers: Vec<u32> = larp_graph::newspaper(&g)
        .issues
        .iter()
        .map(|i| i.number)
        .collect();
    assert_eq!(numbers, [7, 7, 8], "written numbers are kept as written");
}

#[test]
fn a_lead_rumor_prints_its_headline_once() {
    let mut g = game();
    let issue = g.newspaper.values_mut().nth(1).unwrap();
    for a in &mut issue.articles {
        a.lead = a.kind == larp_model::model::ArticleKind::Rumor;
    }
    let paper = larp_graph::newspaper(&g);
    let tex = newspaper_tex(&g, &paper, None).unwrap();
    assert_eq!(tex.matches("Šeptá se").count(), 1, "{tex}");
    let html = newspaper_html(&g, &paper, None).unwrap();
    assert_eq!(html.matches("Šeptá se").count(), 1, "{html}");
}

#[test]
fn pictures_show_only_when_the_file_is_there() {
    let mut g = game();
    let issue = g.newspaper.values_mut().nth(1).unwrap();
    issue.articles[0].image = Some("images/krypta.jpg".into());
    issue.articles[0].caption = "Krypta & noc".into();
    issue.articles[1].image = Some("images/chybi.png".into());
    g.images.insert("images/krypta.jpg".into());
    let paper = larp_graph::newspaper(&g);
    let shown: Vec<&str> = paper.issues[1]
        .articles
        .iter()
        .map(|a| a.image.as_str())
        .collect();
    assert_eq!(shown, ["images/krypta.jpg", "", "", ""]);
    let html = newspaper_html(&g, &paper, None).unwrap();
    assert!(
        html.contains(r#"<img src="images&#x2f;krypta.jpg" alt="Krypta &amp; noc">"#),
        "{html}"
    );
    assert!(!html.contains("chybi"), "{html}");
    let tex = newspaper_tex(&g, &paper, None).unwrap();
    assert!(
        tex.contains(r"keepaspectratio]{images/krypta.jpg}"),
        "{tex}"
    );
    assert!(tex.contains(r"Krypta \& noc"), "{tex}");
    // A picture on an article in a column.
    let mut g2 = g.clone();
    let issue = g2.newspaper.values_mut().nth(1).unwrap();
    issue.articles[0].lead = false;
    let tex = newspaper_tex(&g2, &larp_graph::newspaper(&g2), None).unwrap();
    assert!(
        tex.contains(r"\includegraphics[width=\linewidth]{images/krypta.jpg}"),
        "{tex}"
    );
}
