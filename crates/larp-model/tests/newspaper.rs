//! The in-game newspaper: `newspaper/<id>.toml`, `Game::issues` and its checks.

// Test-only crate: helper functions may fail loudly; clippy treats them as non-test code.
#![allow(clippy::unwrap_used, clippy::panic)]

use larp_model::model::ArticleKind;
use larp_model::{Checked, Severity, SourceFile, load};

const GAME: &str = "[game]\ntitle = \"Test\"\nlanguage = \"cs\"\n";
const SEGMENTS: &str = "[[segment]]\nid = \"den-1\"\nname = \"Den 1\"\n\n\
    [[segment]]\nid = \"den-2\"\nname = \"Den 2\"\n";

const FULL: &str = "[issue]\ntitle = \"The Abbey: Times:\"\nheader = \"Abbey Times\"\n\
    date = \"6. května 1943\"\nnumber = 7\nsegment = \"den-2\"\nlocation = \"Opatství\"\n\
    slogan = \"Vše, co se smí\"\nprice = \"5 grošů\"\nstatus = \"review\"\nwriter = \"Petra\"\n\n\
    [[issue.article]]\nheadline = \"Krypta otevřena\"\ntext = \"Odstavec.\\n\\nDruhý.\"\n\
    author = \"Řehoř\"\nlead = true\n\n\
    [[issue.article]]\nheadline = \"Šeptá se\"\nkind = \"rumor\"\n\n\
    [[issue.article]]\nheadline = \"Prodám koně\"\nkind = \"ad\"\ntext = \"Levně.\"\n";

/// An issue with one article, handed out at `segment` (none: before the game).
fn issue(title: &str, segment: &str) -> String {
    let segment = if segment.is_empty() {
        String::new()
    } else {
        format!("segment = \"{segment}\"\n")
    };
    format!("[issue]\ntitle = \"{title}\"\n{segment}\n[[issue.article]]\nheadline = \"Zpráva\"\n")
}

fn run(files: &[(&str, String)]) -> Checked {
    let files: Vec<SourceFile> = [
        ("game.toml".to_owned(), GAME.to_owned()),
        ("segments.toml".to_owned(), SEGMENTS.to_owned()),
    ]
    .into_iter()
    .chain(files.iter().map(|(p, t)| ((*p).to_owned(), t.clone())))
    .map(|(path, text)| SourceFile { path, text })
    .collect();
    load(&files)
}

fn messages(checked: &Checked, severity: Severity) -> Vec<String> {
    checked
        .diagnostics
        .iter()
        .filter(|d| d.severity == severity)
        .map(|d| format!("{}: {}", d.file, d.message))
        .collect()
}

#[test]
fn loads_an_issue_with_every_key() {
    let checked = run(&[("newspaper/c7.toml", FULL.to_owned())]);
    assert_eq!(checked.diagnostics, vec![]);
    let g = checked.game.unwrap();
    let (id, i) = g.issues()[0];
    assert_eq!(id.as_str(), "c7");
    assert_eq!(
        (i.title.as_str(), i.header.as_str(), i.number),
        ("The Abbey: Times:", "Abbey Times", Some(7))
    );
    assert_eq!(i.segment.as_ref().unwrap().get_ref().as_str(), "den-2");
    assert_eq!(
        (i.price.as_str(), i.location.as_str()),
        ("5 grošů", "Opatství")
    );
    let kinds: Vec<ArticleKind> = i.articles.iter().map(|a| a.kind).collect();
    assert_eq!(
        kinds,
        [ArticleKind::News, ArticleKind::Rumor, ArticleKind::Ad]
    );
    assert!(i.articles[0].lead && !i.articles[1].lead);
    assert_eq!(i.articles[1].text, "");
}

#[test]
fn issues_come_before_the_game_first_then_by_segment() {
    let checked = run(&[
        ("newspaper/a-pozde.toml", issue("Times", "den-2")),
        ("newspaper/b-uvod.toml", issue("Times", "")),
        ("newspaper/c-prvni.toml", issue("Times", "den-1")),
        ("newspaper/a-uvod.toml", issue("Times", "")),
    ]);
    let g = checked.game.unwrap();
    let order: Vec<&str> = g.issues().iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(order, ["a-uvod", "b-uvod", "c-prvni", "a-pozde"]);
}

#[test]
fn checks_segments_articles_links_and_the_masthead() {
    let empty = "[issue]\ntitle = \"Times\"\n".to_owned();
    let linked = "[issue]\ntitle = \"Times\"\n\n[[issue.article]]\nheadline = \"H\"\n\
        text = \"Viděli [[nikdo]].\"\n"
        .to_owned();
    let checked = run(&[
        ("newspaper/zly.toml", issue("Times", "den-9")),
        ("newspaper/prazdny.toml", empty),
        ("newspaper/odkaz.toml", linked),
        ("newspaper/kuryr.toml", issue("Opatský kurýr", "")),
    ]);
    let errors = messages(&checked, Severity::Error);
    assert!(
        errors.iter().any(|m| m.starts_with("newspaper/zly.toml")),
        "{errors:?}"
    );
    assert!(
        errors.iter().any(|m| m.starts_with("newspaper/odkaz.toml")),
        "{errors:?}"
    );
    let warnings = messages(&checked, Severity::Warning);
    assert!(
        warnings.contains(&"newspaper/prazdny.toml: the issue has no articles".to_owned()),
        "{warnings:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|m| m.starts_with("newspaper/kuryr.toml") && m.contains("“ý”")),
        "{warnings:?}"
    );
}

#[test]
fn a_bad_issue_file_is_an_error_not_a_crash() {
    let checked = run(&[(
        "newspaper/x.toml",
        "[issue]\ntitle = \"T\"\nbarva = 1\n".to_owned(),
    )]);
    assert!(
        checked
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error && d.file == "newspaper/x.toml"),
        "{:?}",
        checked.diagnostics
    );
}

#[test]
fn an_empty_headline_is_an_error_and_two_leads_warn() {
    let text = "[issue]\ntitle = \"Times\"\n\n[[issue.article]]\nheadline = \" \"\nlead = true\n\n\
        [[issue.article]]\nheadline = \"B\"\nlead = true\n"
        .to_owned();
    let checked = run(&[("newspaper/x.toml", text)]);
    assert!(
        messages(&checked, Severity::Error)
            .contains(&"newspaper/x.toml: an article has an empty `headline`".to_owned()),
        "{:?}",
        checked.diagnostics
    );
    assert!(
        messages(&checked, Severity::Warning)
            .contains(&"newspaper/x.toml: the issue has more than one `lead` article".to_owned()),
        "{:?}",
        checked.diagnostics
    );
}

#[test]
fn links_in_headlines_and_bylines_are_checked_and_expanded() {
    let person = "[person]\nname = \"Řehoř\"\nrole = \"npc\"\n".to_owned();
    let good = "[issue]\ntitle = \"Times\"\n\n[[issue.article]]\nheadline = \"Mluví [[rehor]]\"\n\
        author = \"[[rehor]], kronikář\"\n"
        .to_owned();
    let checked = run(&[
        ("people/rehor.toml", person.clone()),
        ("newspaper/a.toml", good),
    ]);
    assert_eq!(checked.diagnostics, vec![]);
    let g = larp_model::text::expand(&checked.game.unwrap());
    let a = &g.issues()[0].1.articles[0];
    assert_eq!(
        (a.headline.as_str(), a.author.as_str()),
        ("Mluví Řehoř", "Řehoř, kronikář")
    );

    let bad = "[issue]\ntitle = \"Times\"\n\n[[issue.article]]\nheadline = \"[[nikdo]]\"\nauthor = \"[[zadny]]\"\n"
        .to_owned();
    let checked = run(&[("people/rehor.toml", person), ("newspaper/b.toml", bad)]);
    assert_eq!(
        messages(&checked, Severity::Error)
            .iter()
            .filter(|m| m.starts_with("newspaper/b.toml"))
            .count(),
        2,
        "{:?}",
        checked.diagnostics
    );
}

#[test]
fn an_invisible_masthead_letter_is_shown_escaped() {
    let checked = run(&[("newspaper/x.toml", issue("Hlas\u{a0}Times", ""))]);
    let warnings = messages(&checked, Severity::Warning);
    assert!(
        warnings.iter().any(|m| m.contains("“\\u{a0}”")),
        "{warnings:?}"
    );
}

#[test]
fn picture_paths_are_checked_and_missing_pictures_warn() {
    use larp_model::model::is_image_path;
    for ok in ["images/a.png", "images/krypta-2.jpg", "images/x.jpeg"] {
        assert!(is_image_path(ok), "{ok}");
    }
    for bad in [
        "a.png",
        "images/A.png",
        "images/a_b.png",
        "images/a.gif",
        "images/../a.png",
        "images/sub/a.png",
        "images/.png",
        "images/-a.png",
        "images/a",
    ] {
        assert!(!is_image_path(bad), "{bad}");
    }
    let text = "[issue]\ntitle = \"T\"\n\n[[issue.article]]\nheadline = \"H\"\nimage = \"images/a.png\"\n\n\
        [[issue.article]]\nheadline = \"I\"\nimage = \"obr.png\"\n"
        .to_owned();
    let checked = run(&[("newspaper/x.toml", text.clone())]);
    assert!(
        messages(&checked, Severity::Error)
            .iter()
            .any(|m| m.contains("`obr.png` is not a picture path")),
        "{:?}",
        checked.diagnostics
    );
    let fine = text.replace("obr.png", "images/b.png");
    let checked = run(&[("newspaper/x.toml", fine)]);
    let mut game = checked.game.unwrap();
    game.images.insert("images/b.png".into());
    let missing: Vec<String> = larp_model::missing_images(&game)
        .into_iter()
        .map(|d| d.message)
        .collect();
    assert_eq!(
        missing,
        ["there is no picture `images/a.png`; it is left out"]
    );
}
