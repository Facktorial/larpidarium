//! The in-game newspaper, laid out for the templates.

use larp_model::Game;
use larp_model::model::ArticleKind;
use serde::Serialize;

/// Every issue of the newspaper, in the order they are handed out.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Newspaper {
    /// The issues.
    pub issues: Vec<IssueView>,
}

/// One issue.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IssueView {
    /// File name (`newspaper/<id>.toml`).
    pub id: String,
    /// Masthead.
    pub title: String,
    /// Running header name (the title when not given).
    pub header: String,
    /// In-game date, or empty.
    pub date: String,
    /// Issue number: as written, or one more than the issue before (the first is 1).
    pub number: u32,
    /// Place of publication, or empty.
    pub location: String,
    /// Motto, or empty.
    pub slogan: String,
    /// Price, or empty.
    pub price: String,
    /// Name of the segment at whose start it is handed out; empty before the game.
    pub segment: String,
    /// The articles, in file order.
    pub articles: Vec<ArticleView>,
}

/// One article.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ArticleView {
    /// Headline.
    pub headline: String,
    /// Text, links already expanded when the game was.
    pub text: String,
    /// News, rumor or ad.
    pub kind: ArticleKind,
    /// Byline, or empty.
    pub author: String,
    /// The front-page story.
    pub lead: bool,
    /// Picture path (`images/<name>`), or empty when there is none or the file is missing.
    pub image: String,
    /// Caption under the picture.
    pub caption: String,
}

/// The newspaper of `game` (pass a game with expanded links for printing).
#[must_use]
pub fn newspaper(game: &Game) -> Newspaper {
    let mut next = 1u32;
    let issues = game
        .issues()
        .into_iter()
        .map(|(id, issue)| {
            let number = issue.number.unwrap_or(next);
            next = number.saturating_add(1);
            (id, issue, number)
        })
        .map(|(id, issue, number)| IssueView {
            id: id.to_string(),
            title: issue.title.clone(),
            header: if issue.header.is_empty() {
                issue.title.replace(':', "")
            } else {
                issue.header.clone()
            },
            date: issue.date.clone(),
            number,
            location: issue.location.clone(),
            slogan: issue.slogan.clone(),
            price: issue.price.clone(),
            segment: issue
                .segment
                .as_ref()
                .map(|s| {
                    game.segments
                        .iter()
                        .find(|x| x.id.get_ref() == s.get_ref())
                        .map_or_else(|| s.get_ref().to_string(), |x| x.name.clone())
                })
                .unwrap_or_default(),
            articles: issue
                .articles
                .iter()
                .map(|a| ArticleView {
                    headline: a.headline.clone(),
                    text: a.text.clone(),
                    kind: a.kind,
                    author: a.author.clone(),
                    lead: a.lead,
                    image: a
                        .image
                        .as_deref()
                        .filter(|i| larp_model::model::is_image_path(i) && game.images.contains(*i))
                        .unwrap_or_default()
                        .to_owned(),
                    caption: a.caption.clone(),
                })
                .collect(),
        })
        .collect();
    Newspaper { issues }
}
