//! The game model: what a game folder means once it is parsed.
//!
//! References to other entities are [`Ref`]s: an [`Id`] together with its byte range in the
//! source file, so validation errors can point at the exact spot.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use toml::Spanned;

use crate::Id;

/// An id that refers to another entity, with its position in the source file.
pub type Ref = Spanned<Id>;

/// Counter changes on an action or option: amount by counter id (`change = { suspicion = 2 }`).
pub type Changes = BTreeMap<Ref, Spanned<i32>>;

/// Counter requirements on an action or option: range by counter id.
pub type Requires = BTreeMap<Ref, Bound>;

/// A whole game: everything in one game folder.
#[derive(Debug, Clone)]
pub struct Game {
    /// Contents of `game.toml`.
    pub meta: GameMeta,
    /// Actions and decisions from `actions/*.toml`, keyed by file name.
    pub nodes: BTreeMap<Id, Node>,
    /// People from `people/*.toml`, keyed by file name.
    pub people: BTreeMap<Id, Person>,
    /// Rooms from `rooms.toml`.
    pub rooms: Vec<Room>,
    /// Segments (levels, acts, loosely connected parts) from `segments.toml`, in file order.
    pub segments: Vec<Segment>,
    /// Real participants from `players.toml`; characters name them in `played_by`.
    pub players: Vec<Player>,
    /// Hero cycles from `cycles.toml`, in file order.
    pub cycles: Vec<Cycle>,
    /// Kinds of cycles from `cycles.toml` (`[[kind]]`), each with its own steps.
    pub cycle_kinds: Vec<CycleKind>,
    /// Tile map of the places from `map.toml`.
    pub map: Option<Map>,
    /// Saved floor plans from `map-presets/<id>.toml` (their `rooms` are ignored).
    pub map_presets: BTreeMap<Id, Map>,
    /// Item categories from `items.toml`.
    pub categories: Vec<Category>,
    /// Physical items from `items.toml`.
    pub items: Vec<Thing>,
    /// Pieces of information from `info.toml`.
    pub info: Vec<Thing>,
    /// Shared texts and facts from `blocks.toml`.
    pub blocks: Vec<Block>,
    /// Groups of people from `factions.toml`.
    pub factions: Vec<Faction>,
    /// Numbers that actions change and check, from `counters.toml`.
    pub counters: Vec<Counter>,
    /// Game rules and mechanics for organizers, from `rules.toml`.
    pub rules: Vec<Rule>,
    /// Node positions and line bends saved from the browser (`layout.toml`).
    pub layout: Layout,
    /// Issues of the in-game newspaper from `newspaper/<id>.toml`, keyed by file name.
    pub newspaper: BTreeMap<Id, Issue>,
    /// Picture files in `images/` (as `images/<name>`), filled in by whoever reads the folder;
    /// [`crate::load`] leaves it empty. Pictures not listed are left out of pages.
    pub images: std::collections::BTreeSet<String>,
}

/// Picture file types pages and PDFs can show.
pub const IMAGE_EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];

/// Whether `path` is a picture path a game may use: `images/<name>.<png|jpg|jpeg>`, the name in
/// lowercase ASCII letters, digits and `-` (so it needs no escaping in HTML or LaTeX).
#[must_use]
pub fn is_image_path(path: &str) -> bool {
    let Some(file) = path.strip_prefix("images/") else {
        return false;
    };
    let Some((name, ext)) = file.rsplit_once('.') else {
        return false;
    };
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && IMAGE_EXTENSIONS.contains(&ext)
}

/// One issue of the in-game newspaper (`newspaper/<id>.toml`): handed to players before the game,
/// or at the start of a segment.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Issue {
    /// The paper's name on the masthead, such as "Karlopolský kurýr". The printed masthead is
    /// in a blackletter font without Czech accents.
    pub title: String,
    /// The name in the running header after the first page; the title when empty.
    #[serde(default)]
    pub header: String,
    /// The date printed under the masthead, as in-game text.
    #[serde(default)]
    pub date: String,
    /// Issue number ("No. 3"); without it, one more than the issue handed out before (the
    /// first is 1).
    pub number: Option<u32>,
    /// Where the paper is published, printed next to the masthead.
    #[serde(default)]
    pub location: String,
    /// The paper's motto.
    #[serde(default)]
    pub slogan: String,
    /// The price, as in-game text ("5 grošů").
    #[serde(default)]
    pub price: String,
    /// Handed out at the start of this segment; without it, before the game.
    pub segment: Option<Ref>,
    /// The articles, written as `[[issue.article]]`.
    #[serde(rename = "article", default)]
    pub articles: Vec<Article>,
    /// How far the writing is (`draft`, `review`, `done`); unset means not tracked.
    pub status: Option<Status>,
    /// Who writes it, for the progress panel.
    pub writer: Option<String>,
}

/// One `[[issue.article]]`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Article {
    /// The headline.
    pub headline: String,
    /// The article; paragraphs separated by blank lines.
    #[serde(default)]
    pub text: String,
    /// News, a rumor or an advertisement.
    #[serde(default)]
    pub kind: ArticleKind,
    /// Byline, as in-game text.
    #[serde(default)]
    pub author: String,
    /// The front-page story: its headline goes big across the page above the columns.
    #[serde(default)]
    pub lead: bool,
    /// A picture, `images/<name>.png` or `.jpg` in the game folder.
    pub image: Option<String>,
    /// Caption under the picture.
    #[serde(default)]
    pub caption: String,
}

/// What sort of article it is; the layout sets them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ArticleKind {
    /// Reported news (the default).
    #[default]
    News,
    /// A rumor or gossip column item.
    Rumor,
    /// An advertisement or announcement.
    Ad,
}

impl Game {
    /// The newspaper issues in the order they are handed out: those before the game first, then
    /// by segment, then by file name.
    #[must_use]
    pub fn issues(&self) -> Vec<(&Id, &Issue)> {
        let order = |i: &Issue| {
            i.segment.as_ref().map_or(0, |s| {
                self.segments
                    .iter()
                    .position(|x| x.id.get_ref() == s.get_ref())
                    .map_or(usize::MAX, |n| n + 1)
            })
        };
        let mut all: Vec<(&Id, &Issue)> = self.newspaper.iter().collect();
        all.sort_by_key(|(id, i)| (order(i), (*id).clone()));
        all
    }
}

/// Contents of `layout.toml`, written by the browser's "Export layout" button.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    /// Pinned position of an action's top-left corner.
    #[serde(default)]
    pub node: BTreeMap<Id, Point>,
    /// Bend points of a line, keyed by edge id such as `crypt-door.0>examine-bones`.
    #[serde(default)]
    pub knees: BTreeMap<String, Vec<Point>>,
    /// Which side of its target a line enters, keyed by edge id; unset means from the left.
    #[serde(default)]
    pub sides: BTreeMap<String, Side>,
}

/// Where a line enters its target node: from the left (leaving the source on the right) or from
/// the top (leaving the source at the bottom).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// Into the left edge, out of the right edge.
    Left,
    /// Into the top edge, out of the bottom edge.
    Top,
}

/// A position on the graph canvas, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    /// Distance from the left.
    pub x: f64,
    /// Distance from the top.
    pub y: f64,
}

/// Language of the game's texts; selects labels on generated pages and sheets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// Czech.
    Cs,
    /// English.
    En,
}

/// What kind of game this is. It changes the words the viewer uses for segments, which
/// checks apply, and what the AI writers are told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GameKind {
    /// A LARP: player characters with sheets (the default).
    #[default]
    Larp,
    /// An Evžentura: organizers play several characters, one per floor (segment), and every
    /// character stands for a place.
    Evzentura,
    /// An adventure: a team goes through stations (segments) solving puzzles, with hints.
    Adventura,
}

impl GameKind {
    /// `"larp"`, `"evzentura"` or `"adventura"`, as written in `game.toml`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Larp => "larp",
            Self::Evzentura => "evzentura",
            Self::Adventura => "adventura",
        }
    }
}

/// The value of a person's `segment` that means "in every segment, for the whole game".
pub const ALL_SEGMENTS: &str = "all";

/// The `[game]` table of `game.toml`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameMeta {
    /// Name of the game.
    pub title: String,
    /// Language of the texts.
    pub language: Language,
    /// What kind of game this is; `larp` when not given.
    #[serde(default)]
    pub kind: GameKind,
    /// Names of the steps every cycle goes through (e.g. the 8 steps of the story circle).
    #[serde(default)]
    pub steps: Vec<String>,
}

/// One file in `actions/`: either a plain action or a decision.
#[derive(Debug, Clone)]
pub enum Node {
    /// Something that happens: needs some things, gives others.
    Action(Action),
    /// A choice whose options each need and give different things.
    Decision(Decision),
}

impl Node {
    /// Title shown on the graph node.
    #[must_use]
    pub fn title(&self) -> &str {
        match self {
            Self::Action(a) => &a.title,
            Self::Decision(d) => &d.title,
        }
    }

    /// Segment the node belongs to, if any.
    #[must_use]
    pub fn segment(&self) -> Option<&Ref> {
        match self {
            Self::Action(a) => a.segment.as_ref(),
            Self::Decision(d) => d.segment.as_ref(),
        }
    }

    /// The place where the node happens, if set.
    #[must_use]
    pub fn room(&self) -> Option<&Ref> {
        match self {
            Self::Action(a) => a.room.as_ref(),
            Self::Decision(d) => d.room.as_ref(),
        }
    }

    /// Cycle and step this node belongs to, if any.
    #[must_use]
    pub fn cycle(&self) -> Option<(&Ref, Option<&Spanned<u8>>)> {
        let (c, s) = match self {
            Self::Action(a) => (&a.cycle, &a.step),
            Self::Decision(d) => (&d.cycle, &d.step),
        };
        c.as_ref().map(|c| (c, s.as_ref()))
    }

    /// The `step` field, whether or not `cycle` is set.
    #[must_use]
    pub fn step(&self) -> Option<&Spanned<u8>> {
        match self {
            Self::Action(a) => a.step.as_ref(),
            Self::Decision(d) => d.step.as_ref(),
        }
    }

    /// Text for players.
    #[must_use]
    pub fn brief(&self) -> &str {
        match self {
            Self::Action(a) => &a.brief,
            Self::Decision(d) => &d.brief,
        }
    }

    /// People, rooms and factions responsible for this node.
    #[must_use]
    pub fn owners(&self) -> &[Ref] {
        match self {
            Self::Action(a) => &a.owners,
            Self::Decision(d) => &d.owners,
        }
    }

    /// Writing status.
    #[must_use]
    pub fn status(&self) -> Option<Status> {
        match self {
            Self::Action(a) => a.status,
            Self::Decision(d) => d.status,
        }
    }

    /// Who writes it.
    #[must_use]
    pub fn writer(&self) -> Option<&str> {
        match self {
            Self::Action(a) => a.writer.as_deref(),
            Self::Decision(d) => d.writer.as_deref(),
        }
    }
}

/// One `[[segment]]`: a part of the game such as a level, an act or a side plot.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Segment {
    /// Unique id.
    pub id: Spanned<Id>,
    /// Display name.
    pub name: String,
    /// Background color of the segment's area in the graph, `#rrggbb`.
    pub color: Option<Spanned<String>>,
    /// Description for organizers.
    #[serde(default)]
    pub text: String,
    /// Display group, e.g. "Cyklus 1": segments with the same group are shown together.
    pub group: Option<String>,
}

impl Person {
    /// When the character dies, without the source span.
    #[must_use]
    pub fn death(&self) -> Option<&Death> {
        self.dies.as_ref().map(Spanned::get_ref)
    }
}

/// The `[map]` table of `map.toml`: a floor plan (walls and corridor tiles on a grid) and where the
/// rooms sit on it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Map {
    /// Grid rows, top to bottom: `.` empty, `=` corridor.
    #[serde(default)]
    pub cells: Vec<Spanned<String>>,
    /// Walls along grid lines: `[x1, y1, x2, y2]` between grid points, horizontal or vertical.
    #[serde(default)]
    pub walls: Vec<Spanned<[u16; 4]>>,
    /// Room placements by room id.
    #[serde(default)]
    pub rooms: BTreeMap<Id, Spanned<MapRoom>>,
}

/// Where a room sits on the map, in grid cells.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapRoom {
    /// Left column.
    pub x: u16,
    /// Top row.
    pub y: u16,
    /// Width in cells.
    #[serde(default = "one")]
    pub w: u16,
    /// Height in cells.
    #[serde(default = "one")]
    pub h: u16,
}

fn one() -> u16 {
    1
}

/// One `[[kind]]` in `cycles.toml`: a kind of cycle with its own steps, such as the 8 steps of
/// the hero's journey.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CycleKind {
    /// Unique id (shares the id space with everything else).
    pub id: Spanned<Id>,
    /// Display name.
    pub name: String,
    /// Names of the steps, in order.
    #[serde(default)]
    pub steps: Vec<String>,
    /// Description for organizers.
    #[serde(default)]
    pub text: String,
}

/// One `[[cycle]]` in `cycles.toml`: one hero's journey through the steps of its `kind` (or the
/// game's `steps`), placed on the world timeline from segment `from` to segment `to`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cycle {
    /// Unique id.
    pub id: Spanned<Id>,
    /// Display name.
    pub name: String,
    /// The kind of cycle (`[[kind]]`), whose steps it goes through; without it, the game's
    /// `steps` from `game.toml`.
    pub kind: Option<Ref>,
    /// The character who goes through the cycle (and usually dies in it).
    pub hero: Ref,
    /// World segment in which the cycle starts.
    pub from: Ref,
    /// World segment in which the cycle ends; defaults to `from`.
    pub to: Option<Ref>,
    /// What starts the cycle: items or infos some action or option gives (drawn as an arrow from
    /// it into the cycle).
    #[serde(default)]
    pub needs: Vec<Ref>,
    /// Color of the cycle in the graph, `#rrggbb`.
    pub color: Option<Spanned<String>>,
    /// Description for organizers.
    #[serde(default)]
    pub text: String,
}

/// When a character dies: in a world segment (`dies = "noc-3"`) or at a step of the cycle they are
/// the hero of (`dies = 6`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Death {
    /// At the end of this world segment.
    Segment(Id),
    /// At this step (1-based) of the character's own cycle.
    Step(u8),
}

impl<'de> Deserialize<'de> for Death {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl serde::de::Visitor<'_> for V {
            type Value = Death;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a segment id or a step number")
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Death, E> {
                Id::parse(v).map(Death::Segment).map_err(E::custom)
            }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Death, E> {
                u8::try_from(v)
                    .ok()
                    .filter(|s| *s >= 1)
                    .map(Death::Step)
                    .ok_or_else(|| E::custom("step numbers start at 1"))
            }
        }
        d.deserialize_any(V)
    }
}

/// One `[[player]]` in `players.toml`: a real participant who may play several characters in turn.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Player {
    /// Unique id.
    pub id: Spanned<Id>,
    /// Name of the participant.
    pub name: String,
}

/// One `[[person.phase]]`: how a character's sheet changes from a world segment or a cycle step on.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phase {
    /// The phase starts in this world segment.
    pub segment: Option<Ref>,
    /// The phase starts at this step (1-based) of the character's own cycle.
    pub step: Option<Spanned<u8>>,
    /// Replaces the person's goals from this segment on.
    pub goals: Option<Vec<String>>,
    /// Replaces the person's secrets from this segment on.
    pub secrets: Option<Vec<String>>,
    /// Sheet sections that replace (or add to) `[person.sheet]` from this segment on.
    #[serde(default)]
    pub sheet: BTreeMap<String, String>,
}

/// The `[action]` table.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    /// Short title.
    pub title: String,
    /// People, rooms or factions that own the action.
    #[serde(default)]
    pub owners: Vec<Ref>,
    /// Segment this action belongs to (when it happens).
    pub segment: Option<Ref>,
    /// The place where it happens (a room from `rooms.toml`).
    pub room: Option<Ref>,
    /// Cycle this action belongs to (instead of a segment).
    pub cycle: Option<Ref>,
    /// Step (1-based) of the cycle.
    pub step: Option<Spanned<u8>>,
    /// Items or info that must exist before the action can happen; they stay.
    #[serde(default)]
    pub needs: Vec<Ref>,
    /// Items that must exist and are used up by the action.
    #[serde(default)]
    pub uses: Vec<Ref>,
    /// Items or info the action produces.
    #[serde(default)]
    pub gives: Vec<Ref>,
    /// How much the action adds to counters (negative to subtract), by counter id.
    #[serde(default)]
    pub change: Changes,
    /// Counter values the action needs, by counter id.
    #[serde(default)]
    pub require: Requires,
    /// Longer description for organizers.
    #[serde(default)]
    pub text: String,
    /// What players read about this action in their destiny.
    #[serde(default)]
    pub brief: String,
    /// How far the writing is (`draft`, `review`, `done`); unset means not tracked.
    pub status: Option<Status>,
    /// Who writes it, for the progress panel.
    pub writer: Option<String>,
}

/// The `[decision]` table.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    /// Short title, usually a question.
    pub title: String,
    /// People, rooms or factions that own the decision.
    #[serde(default)]
    pub owners: Vec<Ref>,
    /// Segment this decision belongs to.
    pub segment: Option<Ref>,
    /// The place where it happens (a room from `rooms.toml`).
    pub room: Option<Ref>,
    /// Cycle this decision belongs to (instead of a segment).
    pub cycle: Option<Ref>,
    /// Step (1-based) of the cycle.
    pub step: Option<Spanned<u8>>,
    /// Longer description for organizers.
    #[serde(default)]
    pub text: String,
    /// What players read about this decision in their destiny.
    #[serde(default)]
    pub brief: String,
    /// The decision can be made again (another option, or the same one when that changes
    /// something); by default it is made once.
    #[serde(default)]
    pub repeatable: bool,
    /// The possible outcomes, written as `[[decision.option]]`.
    #[serde(rename = "option", default)]
    pub options: Vec<DecisionOption>,
    /// How far the writing is (`draft`, `review`, `done`); unset means not tracked.
    pub status: Option<Status>,
    /// Who writes it, for the progress panel.
    pub writer: Option<String>,
}

/// One `[[decision.option]]`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionOption {
    /// What the option is called on the graph.
    pub label: String,
    /// Items or info required for this option; they stay.
    #[serde(default)]
    pub needs: Vec<Ref>,
    /// Items required and used up by this option.
    #[serde(default)]
    pub uses: Vec<Ref>,
    /// Items or info this option produces.
    #[serde(default)]
    pub gives: Vec<Ref>,
    /// How much this option adds to counters (negative to subtract), by counter id.
    #[serde(default)]
    pub change: Changes,
    /// Counter values this option needs, by counter id.
    #[serde(default)]
    pub require: Requires,
    /// After this option the same decision comes again (drawn as a loop over it); after an option
    /// without it the decision is closed, unless it is `repeatable`.
    #[serde(default)]
    pub back: bool,
}

impl Decision {
    /// The decision may come again: `repeatable`, or an option leads back to it (shown as ↻).
    #[must_use]
    pub fn again(&self) -> bool {
        self.repeatable || self.options.iter().any(|o| o.back)
    }
}

/// A range a counter must be in, as `{ at_least = 3 }`, `{ at_most = 1 }` or both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bound {
    /// Smallest allowed value.
    pub at_least: Option<i32>,
    /// Largest allowed value.
    pub at_most: Option<i32>,
}

impl Bound {
    /// True when `value` is within the range.
    #[must_use]
    pub fn allows(self, value: i32) -> bool {
        self.at_least.is_none_or(|l| value >= l) && self.at_most.is_none_or(|m| value <= m)
    }
}

/// One `[[counter]]` from `counters.toml`: a number that actions change and check, such as
/// suspicion, money or the hour. It stays within `min..=max`: a change past a bound stops there.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Counter {
    /// Id that actions use in `change` and `require`.
    pub id: Spanned<Id>,
    /// Display name.
    pub name: String,
    /// Value when the game starts (default 0).
    pub start: Option<Spanned<i32>>,
    /// Smallest value (default 0).
    pub min: Option<Spanned<i32>>,
    /// Largest value (default 10).
    pub max: Option<Spanned<i32>>,
    /// Notes for organizers.
    #[serde(default)]
    pub text: String,
}

impl Counter {
    /// Value when the game starts.
    #[must_use]
    pub fn start(&self) -> i32 {
        self.start.as_ref().map_or(0, |v| *v.get_ref())
    }

    /// Smallest value.
    #[must_use]
    pub fn min(&self) -> i32 {
        self.min.as_ref().map_or(0, |v| *v.get_ref())
    }

    /// Largest value.
    #[must_use]
    pub fn max(&self) -> i32 {
        self.max.as_ref().map_or(10, |v| *v.get_ref())
    }
}

/// One `[[block]]` from `blocks.toml`: a named text written once and used in many places.
///
/// Any text can include it as `[[id]]`. A block with `show` also appears as a section on those
/// people's sheets. A short block without a title works as a fact (a date, a name, a number).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Block {
    /// Id, used as `[[id]]` in texts.
    pub id: Spanned<Id>,
    /// Heading when the block is shown on a sheet.
    pub title: Option<String>,
    /// The text; may include other blocks.
    pub text: String,
    /// People whose sheets show this block as a section.
    #[serde(default)]
    pub show: Vec<Ref>,
    /// How far the writing is.
    pub status: Option<Status>,
    /// Who writes it.
    pub writer: Option<String>,
}

/// How far the writing of a node, person or other part is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Being written.
    Draft,
    /// Written, waiting for someone else to read it.
    Review,
    /// Finished.
    Done,
}

impl Status {
    /// The value as written in TOML.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Review => "review",
            Self::Done => "done",
        }
    }
}

/// Whether a person is played by a player, an organizer, or is a non-player character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Gets a player sheet.
    Player,
    /// Gets an organizer schedule.
    Organizer,
    /// Played by an organizer; appears on organizer sheets.
    Npc,
}

/// The `[person]` table.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Person {
    /// Display name.
    pub name: String,
    /// Who plays this person.
    pub role: Role,
    /// Color of this person's graph nodes, `#rrggbb`.
    pub color: Option<Spanned<String>>,
    /// What the person wants.
    #[serde(default)]
    pub goals: Vec<String>,
    /// What the person hides.
    #[serde(default)]
    pub secrets: Vec<String>,
    /// Free-form sheet sections: `backstory`, `whereabouts`, `appearance`, …
    #[serde(default)]
    pub sheet: BTreeMap<String, String>,
    /// How this person sees other people, written as `[[person.relation]]`.
    #[serde(rename = "relation", default)]
    pub relations: Vec<Relation>,
    /// Factions the person belongs to (`factions.toml`).
    #[serde(default)]
    pub factions: Vec<Ref>,
    /// Who plays this character: a player from `players.toml`, or an organizer (a person with
    /// `role = "organizer"`), as in an Evžentura.
    pub played_by: Option<Ref>,
    /// The segment where this character is, or [`ALL_SEGMENTS`] for a character that stays
    /// reachable the whole game.
    pub segment: Option<Ref>,
    /// The place (room) where the character stands, such as a floor of an Evžentura.
    pub room: Option<Ref>,
    /// The character gives hints from outside the game (it can also be a prop, such as a phone).
    #[serde(default)]
    pub hints: bool,
    /// First segment of the character's life; without it, the character exists from the start.
    pub enters: Option<Ref>,
    /// The character's life starts when this person dies (reincarnation); replaces `enters`.
    pub after: Option<Ref>,
    /// When the character dies; without it, they live to the end.
    pub dies: Option<Spanned<Death>>,
    /// The character works outside the hero's cycle (a boss, a director, a god).
    #[serde(default)]
    pub outside_cycle: bool,
    /// Sheet changes per segment, written as `[[person.phase]]`.
    #[serde(rename = "phase", default)]
    pub phases: Vec<Phase>,
    /// How far the writing is (`draft`, `review`, `done`); unset means not tracked.
    pub status: Option<Status>,
    /// Who writes it, for the progress panel.
    pub writer: Option<String>,
}

/// One `[[person.relation]]`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Relation {
    /// The other person.
    pub with: Ref,
    /// What this person thinks or knows about them.
    pub text: String,
}

/// One `[[faction]]` from `factions.toml`: a group of people (a family, a gang, a guild).
///
/// Members name it in their person file (`factions = ["montekove"]`). A faction can own actions
/// and items, which then belong to every member, and its goals, secrets and sheet sections appear
/// on every member's sheet.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Faction {
    /// Id.
    pub id: Spanned<Id>,
    /// Display name.
    pub name: String,
    /// Color as `#rrggbb`.
    pub color: Option<Spanned<String>>,
    /// Notes for organizers.
    #[serde(default)]
    pub text: String,
    /// Goals every member shares.
    #[serde(default)]
    pub goals: Vec<String>,
    /// Secrets every member knows.
    #[serde(default)]
    pub secrets: Vec<String>,
    /// More sheet sections for members, such as `history` or `rules`.
    #[serde(default)]
    pub sheet: BTreeMap<String, String>,
    /// How far the writing is.
    pub status: Option<Status>,
    /// Who writes it.
    pub writer: Option<String>,
}

impl Game {
    /// The steps cycle `c` goes through: those of its kind, or the game's `steps`. Empty when its
    /// kind is unknown.
    #[must_use]
    pub fn steps_of(&self, c: &Cycle) -> &[String] {
        match &c.kind {
            Some(k) => self
                .cycle_kinds
                .iter()
                .find(|x| x.id.get_ref() == k.get_ref())
                .map_or(&[][..], |x| x.steps.as_slice()),
            None => &self.meta.steps,
        }
    }

    /// The name of whoever `played_by` names: a player from `players.toml` or an organizer.
    /// Falls back to the id when it names neither.
    #[must_use]
    pub fn player_name(&self, id: &Id) -> String {
        self.players
            .iter()
            .find(|p| p.id.get_ref() == id)
            .map(|p| p.name.clone())
            .or_else(|| self.people.get(id).map(|p| p.name.clone()))
            .unwrap_or_else(|| id.to_string())
    }

    /// True when `owners` names `who` directly, or names a faction `who` belongs to.
    ///
    /// Use it wherever "does this person own that action or item" is asked, so faction
    /// ownership counts for every member.
    #[must_use]
    pub fn involves(&self, owners: &[Ref], who: &Id) -> bool {
        owners.iter().any(|o| {
            let o = o.get_ref();
            o == who
                || self
                    .people
                    .get(who)
                    .is_some_and(|p| p.factions.iter().any(|f| f.get_ref() == o))
        })
    }

    /// The members of faction `faction`, by id.
    pub fn members<'a>(&'a self, faction: &'a Id) -> impl Iterator<Item = &'a Id> + 'a {
        self.people
            .iter()
            .filter(move |(_, p)| p.factions.iter().any(|f| f.get_ref() == faction))
            .map(|(id, _)| id)
    }
}

/// One `[[room]]`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Room {
    /// Unique id.
    pub id: Spanned<Id>,
    /// Display name.
    pub name: String,
    /// Color of this room's graph nodes, `#rrggbb`.
    pub color: Option<Spanned<String>>,
    /// The place this one is part of (a subplace: the sacristy in the chapel, a room on a floor).
    pub parent: Option<Ref>,
    /// Item or info that unlocks the place, such as an elevator key: `check` warns about actions
    /// in it (and in its subplaces) that can happen without it.
    pub opened_by: Option<Ref>,
    /// Notes for organizers.
    #[serde(default)]
    pub text: String,
}

/// One `[[category]]` of items.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Category {
    /// Unique id.
    pub id: Spanned<Id>,
    /// Underline color of items in this category, `#rrggbb`.
    pub color: Option<Spanned<String>>,
}

/// One `[[rule]]` from `rules.toml`: a game rule or mechanic (a countdown, how teams may trade),
/// for organizers. Rules are text: they are not part of the action logic.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// Unique id.
    pub id: Spanned<Id>,
    /// Display name.
    pub name: String,
    /// The rule itself.
    #[serde(default)]
    pub text: String,
    /// Segment it applies to; the whole game when missing.
    pub segment: Option<Ref>,
}

/// One `[[item]]` or `[[info]]`: something actions need and give.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thing {
    /// Unique id.
    pub id: Spanned<Id>,
    /// Display name.
    pub name: String,
    /// Category id (items only, optional).
    pub category: Option<Ref>,
    /// People, rooms or factions that hold it at the start.
    #[serde(default)]
    pub owners: Vec<Ref>,
    /// Exists when the game starts, so nothing has to give it.
    #[serde(default)]
    pub starting: bool,
    /// Marks an outcome of the game, so nothing has to need it.
    #[serde(default)]
    pub ending: bool,
    /// Description for sheets.
    #[serde(default)]
    pub text: String,
    /// The physical prop organizers bring, such as "mosazný klíč, zrezivělý".
    pub prop: Option<String>,
    /// How many props are needed (default 1).
    pub quantity: Option<Spanned<u32>>,
    /// Room where it lies at the start, or where its prop waits until the game gives it.
    pub location: Option<Ref>,
    /// Text printed on a handout card for players (a letter, a note, a document).
    pub handout: Option<String>,
    /// Characters it takes out of the game when given (they die, the Nothing swallows them):
    /// `check` warns about their actions that can only happen after it.
    #[serde(default)]
    pub removes: Vec<Ref>,
    /// Only a connection drawn between two actions in the graph, not something players get:
    /// left out of sheets, knowledge and the item lists.
    #[serde(default)]
    pub link: bool,
}

impl Thing {
    /// How many props are needed: `quantity`, or 1.
    #[must_use]
    pub fn count(&self) -> u32 {
        self.quantity.as_ref().map_or(1, |q| *q.get_ref())
    }
}
