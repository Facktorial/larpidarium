//! Checks that need the whole game: references, duplicate ids, plot holes, colors.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::ops::Range;

use toml::Spanned;

use crate::model::{ALL_SEGMENTS, Game, GameKind, Node, Person, Ref, Role, Thing};
use crate::playthrough::{self, Playthroughs};
use crate::{Diagnostic, Id, Severity, Topic};

mod blocks;
mod causality;
pub(crate) use causality::Explained;
mod counters;
mod knowledge;
mod lives;
mod map;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Action,
    Person,
    Room,
    Category,
    Segment,
    Cycle,
    /// A kind of cycle (`[[kind]]`), named after what it holds: a set of steps.
    StepSet,
    Player,
    Item,
    Info,
    Block,
    Faction,
    Counter,
    Rule,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Action => "an action",
            Self::Person => "a person",
            Self::Room => "a room",
            Self::Category => "a category",
            Self::Segment => "a segment",
            Self::Cycle => "a cycle",
            Self::StepSet => "a kind of cycle",
            Self::Player => "a player",
            Self::Item => "an item",
            Self::Info => "an info",
            Self::Block => "a block",
            Self::Faction => "a faction",
            Self::Counter => "a counter",
            Self::Rule => "a rule",
        })
    }
}

struct Entry {
    kind: Kind,
    file: String,
}

/// One action, or one option of a decision, as seen by the plot-flow checks.
struct Step<'a> {
    file: String,
    needs: &'a [Ref],
    uses: &'a [Ref],
    gives: &'a [Ref],
}

const OWNER: &[Kind] = &[Kind::Person, Kind::Room, Kind::Faction];
const THING: &[Kind] = &[Kind::Item, Kind::Info];

/// Runs all checks. Returns the playthrough summary when the game had no errors to simulate.
pub(crate) fn validate(game: &Game, diags: &mut Vec<Diagnostic>) -> Option<Playthroughs> {
    let registry = register_ids(game, diags);
    let steps = steps(game);

    for (id, node) in &game.nodes {
        let file = node_file(id);
        check_refs(node.owners(), &file, OWNER, "owner", &registry, diags);
        if let Some(segment) = node.segment() {
            check_refs(
                std::slice::from_ref(segment),
                &file,
                &[Kind::Segment],
                "segment",
                &registry,
                diags,
            );
        }
        if let Some(room) = node.room() {
            let place = std::slice::from_ref(room);
            check_refs(place, &file, &[Kind::Room], "place", &registry, diags);
        }
        if let Some((cycle, _)) = node.cycle() {
            check_refs(
                std::slice::from_ref(cycle),
                &file,
                &[Kind::Cycle],
                "cycle",
                &registry,
                diags,
            );
        }
    }
    for step in &steps {
        check_refs(step.needs, &step.file, THING, "need", &registry, diags);
        check_refs(
            step.uses,
            &step.file,
            &[Kind::Item],
            "use",
            &registry,
            diags,
        );
        check_refs(step.gives, &step.file, THING, "gift", &registry, diags);
    }
    check_person_refs(game, &registry, diags);
    check_casting(game, diags);
    check_newspaper(game, &registry, diags);
    check_thing_refs(game, &registry, diags);

    check_cycle_refs(game, &registry, diags);
    for block in &game.blocks {
        check_refs(
            &block.show,
            "blocks.toml",
            &[Kind::Person, Kind::Faction],
            "`show` entry",
            &registry,
            diags,
        );
    }
    blocks::check(game, &registry, diags);
    counters::check(game, &registry, diags);
    knowledge::check(game, diags);
    for faction in &game.factions {
        if game.members(faction.id.get_ref()).next().is_none() {
            diags.push(
                Diagnostic::warning(
                    "factions.toml",
                    Some(faction.id.span()),
                    format!("faction `{}` has no members", faction.id.get_ref()),
                )
                .with_help("add `factions = [\"id\"]` to the members' person files"),
            );
        }
    }

    check_state_refs(game, &registry, diags);
    check_back(game, diags);
    check_flow(game, &steps, diags);
    let explained = causality::check(game, diags);
    check_colors(game, diags);
    check_people(game, diags);
    check_relations(game, diags);
    lives::check(game, diags);
    map::check(game, diags);
    for id in game
        .layout
        .node
        .keys()
        .filter(|id| !game.nodes.contains_key(*id))
    {
        diags.push(Diagnostic::warning(
            "layout.toml",
            None,
            format!("position for unknown action `{id}`, ignored"),
        ));
    }

    // Level 3 only makes sense once every reference resolves and every need has a source.
    if diags.iter().any(|d| d.severity == Severity::Error) {
        None
    } else {
        Some(playthrough::check(game, &explained, diags))
    }
}

/// Levels 4 and 5: every player has something to do and a complete sheet.
fn check_people(game: &Game, diags: &mut Vec<Diagnostic>) {
    for (id, person) in game.people.iter().filter(|(_, p)| p.role == Role::Player) {
        let file = person_file(id);
        let owned: Vec<&Node> = game
            .nodes
            .values()
            .filter(|n| game.involves(n.owners(), id))
            .collect();
        if owned.is_empty() {
            diags.push(
                Diagnostic::warning(
                    &file,
                    None,
                    "player owns no action or decision; their destiny would be empty",
                )
                .about(Topic::Characters)
                .with_help(format!(
                    "add \"{id}\" to `owners` of the actions this character takes part in"
                )),
            );
        } else if !owned.iter().any(|n| matches!(n, Node::Decision(_))) {
            diags.push(
                Diagnostic::warning(
                    &file,
                    None,
                    format!("{}: no decision of their own", person.name),
                )
                .with_help("players enjoy a game more when some choices are theirs")
                .about(Topic::Characters),
            );
        }
        // In an adventure the team plays as themselves; sheets are optional.
        if game.meta.kind != GameKind::Adventura {
            let blank = |key: &str| person.sheet.get(key).is_none_or(|v| v.trim().is_empty());
            let mut missing: Vec<&str> = ["backstory", "whereabouts"]
                .into_iter()
                .filter(|k| blank(k))
                .collect();
            if person.goals.is_empty() {
                missing.push("goals");
            }
            if !missing.is_empty() {
                diags.push(
                    Diagnostic::warning(
                        &file,
                        None,
                        format!("{}: the sheet has no {} yet", person.name, missing.join(", ")),
                    )
                    .with_help(
                        "write them in the person file (`goals = [...]`, `backstory` and \
                         `whereabouts` under [person.sheet]); goals also in the browser for a new person",
                    )
                    .about(Topic::Characters),
                );
            }
        }
    }
}

fn node_file(id: &Id) -> String {
    format!("actions/{id}.toml")
}

fn person_file(id: &Id) -> String {
    format!("people/{id}.toml")
}

fn things(game: &Game) -> impl Iterator<Item = (&Thing, &'static str)> {
    let items = game.items.iter().map(|t| (t, "items.toml"));
    let info = game.info.iter().map(|t| (t, "info.toml"));
    items.chain(info)
}

fn steps(game: &Game) -> Vec<Step<'_>> {
    let mut steps = Vec::new();
    for (id, node) in &game.nodes {
        match node {
            Node::Action(a) => steps.push(Step {
                file: node_file(id),
                needs: &a.needs,
                uses: &a.uses,
                gives: &a.gives,
            }),
            Node::Decision(d) => steps.extend(d.options.iter().map(|o| Step {
                file: node_file(id),
                needs: &o.needs,
                uses: &o.uses,
                gives: &o.gives,
            })),
        }
    }
    steps
}

/// Owners, location, quantity and category of items and info.
fn check_thing_refs(game: &Game, registry: &HashMap<Id, Entry>, diags: &mut Vec<Diagnostic>) {
    for (thing, file) in things(game) {
        check_refs(&thing.owners, file, OWNER, "owner", registry, diags);
        let location: Vec<Ref> = thing.location.iter().cloned().collect();
        check_refs(&location, file, &[Kind::Room], "location", registry, diags);
        if let Some(q) = &thing.quantity
            && *q.get_ref() == 0
        {
            diags.push(
                Diagnostic::error(file, Some(q.span()), "`quantity` must be at least 1")
                    .with_help("leave `quantity` out when one prop is enough"),
            );
        }
        if let Some(category) = &thing.category {
            check_refs(
                std::slice::from_ref(category),
                file,
                &[Kind::Category],
                "category",
                registry,
                diags,
            );
        }
    }
}

/// Relations, players and segments named by people.
fn check_person_refs(game: &Game, registry: &HashMap<Id, Entry>, diags: &mut Vec<Diagnostic>) {
    for (id, person) in &game.people {
        let file = person_file(id);
        let relations: Vec<Ref> = person.relations.iter().map(|r| r.with.clone()).collect();
        check_refs(
            &relations,
            &file,
            &[Kind::Person],
            "relation",
            registry,
            diags,
        );
        let after: Vec<Ref> = person.after.iter().cloned().collect();
        check_refs(
            &after,
            &file,
            &[Kind::Person],
            "predecessor",
            registry,
            diags,
        );
        check_refs(
            &person.factions,
            &file,
            &[Kind::Faction],
            "faction",
            registry,
            diags,
        );
        let player: Vec<Ref> = person.played_by.iter().cloned().collect();
        check_refs(
            &player,
            &file,
            &[Kind::Player, Kind::Person],
            "player",
            registry,
            diags,
        );
        if let Some(by) = &person.played_by
            && by.get_ref() == id
        {
            diags.push(Diagnostic::error(
                &file,
                Some(by.span()),
                "a person cannot play themselves",
            ));
        } else if let Some(by) = &person.played_by
            && let Some(who) = game.people.get(by.get_ref())
            && who.role != Role::Organizer
        {
            diags.push(
                Diagnostic::error(
                    &file,
                    Some(by.span()),
                    format!("is played by “{}”, who is not an organizer", who.name),
                )
                .with_help("`played_by` names a player from players.toml or an organizer"),
            );
        }
        let dies_in = person.dies.as_ref().and_then(|d| match d.get_ref() {
            crate::model::Death::Segment(id) => Some(Spanned::new(d.span(), id.clone())),
            crate::model::Death::Step(_) => None,
        });
        let segments: Vec<Ref> = person
            .enters
            .iter()
            .cloned()
            .chain(dies_in)
            .chain(person.phases.iter().filter_map(|p| p.segment.clone()))
            .chain(
                person
                    .segment
                    .iter()
                    .filter(|s| s.get_ref().as_str() != ALL_SEGMENTS)
                    .cloned(),
            )
            .collect();
        check_refs(
            &segments,
            &file,
            &[Kind::Segment],
            "segment",
            registry,
            diags,
        );
    }
}

/// Newspaper issues name existing segments and have something to read.
fn check_newspaper(game: &Game, registry: &HashMap<Id, Entry>, diags: &mut Vec<Diagnostic>) {
    for (id, issue) in &game.newspaper {
        let file = format!("newspaper/{id}.toml");
        let segment: Vec<Ref> = issue.segment.iter().cloned().collect();
        check_refs(
            &segment,
            &file,
            &[Kind::Segment],
            "segment",
            registry,
            diags,
        );
        let missing: String = issue
            .title
            .chars()
            .filter(|c| !c.is_ascii())
            .collect::<std::collections::BTreeSet<char>>()
            .into_iter()
            // Shows invisible ones (a no-break space) as `\u{a0}`.
            .flat_map(char::escape_debug)
            .collect();
        if !missing.is_empty() {
            diags.push(
                Diagnostic::warning(
                    &file,
                    None,
                    format!("the printed masthead font has no “{missing}”; those letters will be missing in the PDF"),
                )
                .with_help("write the masthead without accents (a blackletter title such as \"The Karlopolis: Times:\")"),
            );
        }
        if issue.articles.is_empty() {
            diags.push(
                Diagnostic::warning(&file, None, "the issue has no articles")
                    .with_help("add `[[issue.article]]` tables with a `headline` and `text`"),
            );
        }
        for image in issue.articles.iter().filter_map(|a| a.image.as_deref()) {
            if !crate::model::is_image_path(image) {
                diags.push(
                    Diagnostic::error(&file, None, format!("`{image}` is not a picture path"))
                        .with_help("pictures are `images/<name>.png` or `.jpg`; the name in lowercase letters, digits and `-`"),
                );
            }
        }
        if issue.articles.iter().any(|a| a.headline.trim().is_empty()) {
            diags.push(Diagnostic::error(
                &file,
                None,
                "an article has an empty `headline`",
            ));
        }
        if issue.articles.iter().filter(|a| a.lead).count() > 1 {
            diags.push(
                Diagnostic::warning(&file, None, "the issue has more than one `lead` article")
                    .with_help("only the front-page story has `lead = true`"),
            );
        }
    }
}

/// Pictures that articles name but `game.images` does not have. The caller lists `images/`
/// into `game.images` first (the model reads no folders); pages leave such pictures out.
#[must_use]
pub fn missing_images(game: &Game) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for (id, issue) in &game.newspaper {
        for image in issue.articles.iter().filter_map(|a| a.image.as_deref()) {
            if crate::model::is_image_path(image) && !game.images.contains(image) {
                diags.push(
                    Diagnostic::warning(
                        format!("newspaper/{id}.toml"),
                        None,
                        format!("there is no picture `{image}`; it is left out"),
                    )
                    .with_help("put the file into the game's images/ folder, or upload it in the newspaper editor"),
                );
            }
        }
    }
    diags
}

/// Organizers who play characters: no organizer plays two characters in the same segment, and
/// in an Evžentura every non-player character has a place and someone who plays it.
fn check_casting(game: &Game, diags: &mut Vec<Diagnostic>) {
    if let Some(s) = game
        .segments
        .iter()
        .find(|s| s.id.get_ref().as_str() == ALL_SEGMENTS)
    {
        diags.push(
            Diagnostic::error(
                "segments.toml",
                Some(s.id.span()),
                "the segment id `all` is reserved: a person's `segment = \"all\"` means every segment",
            )
            .with_help("rename the segment"),
        );
    }
    let mut seen: BTreeMap<(&Id, &Id), &Person> = BTreeMap::new();
    for (id, person) in &game.people {
        let file = person_file(id);
        let everywhere = person
            .segment
            .as_ref()
            .is_some_and(|s| s.get_ref().as_str() == ALL_SEGMENTS);
        let place = (person.room.as_ref().or(person.segment.as_ref())).filter(|_| !everywhere);
        if let (Some(by), Some(seg)) = (&person.played_by, place)
            && seg.get_ref().as_str() != ALL_SEGMENTS
            && game
                .people
                .get(by.get_ref())
                .is_some_and(|o| o.role == Role::Organizer)
            && let Some(other) = seen.insert((by.get_ref(), seg.get_ref()), person)
        {
            let segment = (game.segments.iter().map(|s| (&s.id, &s.name)))
                .chain(game.rooms.iter().map(|r| (&r.id, &r.name)))
                .find(|(id, _)| id.get_ref() == seg.get_ref())
                .map_or_else(|| seg.get_ref().to_string(), |(_, name)| name.clone());
            diags.push(
                Diagnostic::warning(
                    &file,
                    Some(seg.span()),
                    format!(
                        "{} already plays “{}” in “{segment}”",
                        game.player_name(by.get_ref()),
                        other.name
                    ),
                )
                .with_help("an organizer plays one character per place or segment"),
            );
        }
        if game.meta.kind == GameKind::Evzentura && person.role == Role::Npc {
            if person.segment.is_none() && person.room.is_none() {
                diags.push(
                    Diagnostic::warning(&file, None, "character has no place (`room`)")
                        .with_help("in an Evžentura every character stands somewhere, such as `room = \"patro-1\"`; use `segment = \"all\"` for one open the whole game"),
                );
            }
            if person.played_by.is_none() && !person.hints {
                diags.push(
                    Diagnostic::warning(&file, None, "no organizer plays this character")
                        .with_help("add `played_by = \"<organizer id>\"`"),
                );
            }
        }
    }
}

/// Relationships between two player characters go both ways: if one has a view of the other,
/// the other should have one back, or one of them plays blind.
fn check_relations(game: &Game, diags: &mut Vec<Diagnostic>) {
    let is_player = |id: &Id| game.people.get(id).is_some_and(|p| p.role == Role::Player);
    for (id, person) in game.people.iter().filter(|(id, _)| is_player(id)) {
        for r in &person.relations {
            let other = r.with.get_ref();
            if other == id || !is_player(other) || !lives_overlap(game, id, other) {
                continue;
            }
            let back = game
                .people
                .get(other)
                .is_some_and(|o| o.relations.iter().any(|x| x.with.get_ref() == id));
            if !back {
                diags.push(
                    Diagnostic::warning(
                        person_file(id),
                        Some(r.with.span()),
                        format!(
                            "`{id}` has a relation with `{other}`, but not the other way round"
                        ),
                    )
                    .with_help(format!(
                        "add a [[person.relation]] with `with = \"{id}\"` to people/{other}.toml"
                    )),
                );
            }
        }
    }
}

/// Whether two people are alive at the same time; unknown lives count as overlapping.
fn lives_overlap(game: &Game, a: &Id, b: &Id) -> bool {
    // Without segments there is no time axis, so every life is unknown.
    if game.segments.is_empty() {
        return true;
    }
    let life = |id: &Id| {
        game.people
            .get(id)
            .and_then(|p| crate::time::life(game, id, p))
    };
    match (life(a), life(b)) {
        (Some(x), Some(y)) => x.overlaps(y),
        _ => true,
    }
}

/// Heroes and time ranges of cycles.
fn check_cycle_refs(game: &Game, registry: &HashMap<Id, Entry>, diags: &mut Vec<Diagnostic>) {
    for cycle in &game.cycles {
        let file = "cycles.toml";
        check_refs(
            std::slice::from_ref(&cycle.hero),
            file,
            &[Kind::Person],
            "hero",
            registry,
            diags,
        );
        let when: Vec<Ref> = std::iter::once(cycle.from.clone())
            .chain(cycle.to.clone())
            .collect();
        check_refs(&when, file, &[Kind::Segment], "segment", registry, diags);
        check_refs(&cycle.needs, file, THING, "item or info", registry, diags);
        if let Some(kind) = &cycle.kind {
            let kind = std::slice::from_ref(kind);
            check_refs(
                kind,
                file,
                &[Kind::StepSet],
                "kind of cycle",
                registry,
                diags,
            );
        }
    }
}

fn register_ids(game: &Game, diags: &mut Vec<Diagnostic>) -> HashMap<Id, Entry> {
    let mut registry: HashMap<Id, Entry> = HashMap::new();
    let mut add = |id: &Id, kind: Kind, file: String, span: Option<Range<usize>>| {
        if let Some(existing) = registry.get(id) {
            diags.push(
                Diagnostic::error(
                    &file,
                    span,
                    format!(
                        "id `{id}` is already used by {} in {}",
                        existing.kind, existing.file
                    ),
                )
                .with_help(
                    "ids must be unique across actions, people, rooms, factions, counters, rules, items, info and blocks",
                ),
            );
        } else {
            registry.insert(id.clone(), Entry { kind, file });
        }
    };

    for id in game.nodes.keys() {
        add(id, Kind::Action, node_file(id), None);
    }
    for id in game.people.keys() {
        add(id, Kind::Person, person_file(id), None);
    }
    for room in &game.rooms {
        add(
            room.id.get_ref(),
            Kind::Room,
            "rooms.toml".into(),
            Some(room.id.span()),
        );
    }
    let kinds = game.cycle_kinds.iter().map(|k| (&k.id, Kind::StepSet));
    for (id, kind) in kinds.chain(game.cycles.iter().map(|c| (&c.id, Kind::Cycle))) {
        add(id.get_ref(), kind, "cycles.toml".into(), Some(id.span()));
    }
    for player in &game.players {
        add(
            player.id.get_ref(),
            Kind::Player,
            "players.toml".into(),
            Some(player.id.span()),
        );
    }
    for segment in &game.segments {
        add(
            segment.id.get_ref(),
            Kind::Segment,
            "segments.toml".into(),
            Some(segment.id.span()),
        );
    }
    for category in &game.categories {
        add(
            category.id.get_ref(),
            Kind::Category,
            "items.toml".into(),
            Some(category.id.span()),
        );
    }
    for (thing, file) in things(game) {
        let kind = if file == "items.toml" {
            Kind::Item
        } else {
            Kind::Info
        };
        add(thing.id.get_ref(), kind, file.into(), Some(thing.id.span()));
    }
    for faction in &game.factions {
        add(
            faction.id.get_ref(),
            Kind::Faction,
            "factions.toml".into(),
            Some(faction.id.span()),
        );
    }
    let listed = (game
        .counters
        .iter()
        .map(|c| (&c.id, Kind::Counter, "counters.toml")))
    .chain(game.rules.iter().map(|r| (&r.id, Kind::Rule, "rules.toml")));
    for (id, kind, file) in listed {
        add(id.get_ref(), kind, file.into(), Some(id.span()));
    }
    for block in &game.blocks {
        add(
            block.id.get_ref(),
            Kind::Block,
            "blocks.toml".into(),
            Some(block.id.span()),
        );
    }
    registry
}

fn check_refs(
    refs: &[Ref],
    file: &str,
    allowed: &[Kind],
    role: &str,
    registry: &HashMap<Id, Entry>,
    diags: &mut Vec<Diagnostic>,
) {
    let expected = allowed
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(" or ");
    for r in refs {
        let id = r.get_ref();
        match registry.get(id) {
            Some(entry) if allowed.contains(&entry.kind) => {}
            Some(entry) => diags.push(Diagnostic::error(
                file,
                Some(r.span()),
                format!("`{id}` is {}, but a {role} must be {expected}", entry.kind),
            )),
            None => {
                let mut d = Diagnostic::error(
                    file,
                    Some(r.span()),
                    format!("unknown {role} `{id}`, expected {expected}"),
                );
                let candidates = registry
                    .iter()
                    .filter(|(_, e)| allowed.contains(&e.kind))
                    .map(|(k, _)| k);
                if let Some(similar) = closest(id, candidates) {
                    d = d.with_help(format!("did you mean `{similar}`?"));
                }
                diags.push(d);
            }
        }
    }
}

/// A decision whose every option leads back to it never ends.
fn check_back(game: &Game, diags: &mut Vec<Diagnostic>) {
    for (id, node) in &game.nodes {
        let Node::Decision(d) = node else { continue };
        if !d.options.is_empty() && d.options.iter().all(|o| o.back) {
            diags.push(
                Diagnostic::warning(
                    node_file(id),
                    None,
                    format!(
                        "every option of “{}” leads back to it: the decision never ends",
                        d.title
                    ),
                )
                .with_help("remove `back = true` from an option that moves the game on"),
            );
        }
    }
}

/// `removes` of items and info, `segment` of rules, `parent` and `opened_by` of places, `room`
/// of people.
fn check_state_refs(game: &Game, registry: &HashMap<Id, Entry>, diags: &mut Vec<Diagnostic>) {
    for item in game.items.iter().filter(|i| i.link) {
        diags.push(
            Diagnostic::error(
                "items.toml",
                Some(item.id.span()),
                format!(
                    "`{}` has `link = true`, but only an info can be a connection",
                    item.id.get_ref()
                ),
            )
            .with_help("move it to info.toml, or remove `link`"),
        );
    }
    for thing in game.items.iter().chain(&game.info) {
        let file = if game.items.iter().any(|i| i.id == thing.id) {
            "items.toml"
        } else {
            "info.toml"
        };
        check_refs(
            &thing.removes,
            file,
            &[Kind::Person],
            "removed character",
            registry,
            diags,
        );
    }
    for rule in &game.rules {
        if let Some(segment) = &rule.segment {
            check_refs(
                std::slice::from_ref(segment),
                "rules.toml",
                &[Kind::Segment],
                "segment",
                registry,
                diags,
            );
        }
    }
    for room in &game.rooms {
        let parent = room.parent.iter().cloned().collect::<Vec<_>>();
        check_refs(
            &parent,
            "rooms.toml",
            &[Kind::Room],
            "parent place",
            registry,
            diags,
        );
        let lock = room.opened_by.iter().cloned().collect::<Vec<_>>();
        check_refs(&lock, "rooms.toml", THING, "`opened_by`", registry, diags);
    }
    for (id, person) in &game.people {
        let room = person.room.iter().cloned().collect::<Vec<_>>();
        check_refs(
            &room,
            &person_file(id),
            &[Kind::Room],
            "place",
            registry,
            diags,
        );
    }
    check_room_tree(game, diags);
}

/// A place may not end up inside itself through its `parent`s.
fn check_room_tree(game: &Game, diags: &mut Vec<Diagnostic>) {
    let parent: HashMap<&Id, &Id> = game
        .rooms
        .iter()
        .filter_map(|r| Some((r.id.get_ref(), r.parent.as_ref()?.get_ref())))
        .collect();
    for room in &game.rooms {
        let me = room.id.get_ref();
        let mut at = me;
        for _ in 0..=game.rooms.len() {
            match parent.get(at) {
                Some(&up) if up == me => {
                    let span = room.parent.as_ref().map(Spanned::span);
                    diags.push(
                        Diagnostic::error(
                            "rooms.toml",
                            span,
                            format!("place `{me}` is inside itself through `parent`"),
                        )
                        .with_help("a place's parents must lead to a top-level place"),
                    );
                    break;
                }
                Some(&up) => at = up,
                None => break,
            }
        }
    }
}

/// Warns at every cycle `needs` naming `id`, which nothing gives.
fn cycle_start_not_given(game: &Game, id: &Id, diags: &mut Vec<Diagnostic>) {
    for cycle in &game.cycles {
        for r in cycle.needs.iter().filter(|r| r.get_ref() == id) {
            diags.push(
                Diagnostic::warning(
                    "cycles.toml",
                    Some(r.span()),
                    format!(
                        "`{id}` starts the cycle `{}`, but nothing gives it",
                        cycle.id.get_ref()
                    ),
                )
                .about(Topic::Missing)
                .with_help(format!(
                    "add `{id}` to `gives` of the action that starts it, or remove it from the cycle's `needs`"
                )),
            );
        }
    }
}

fn check_flow(game: &Game, steps: &[Step<'_>], diags: &mut Vec<Diagnostic>) {
    let given: HashSet<&Id> = steps
        .iter()
        .flat_map(|s| s.gives)
        .map(Spanned::get_ref)
        .collect();
    // What starts a cycle is needed too.
    let needed: HashSet<&Id> = steps
        .iter()
        .flat_map(|s| s.needs.iter().chain(s.uses))
        .chain(game.cycles.iter().flat_map(|c| &c.needs))
        .map(Spanned::get_ref)
        .collect();
    let starting: HashSet<&Id> = things(game)
        .filter(|(t, _)| t.starting)
        .map(|(t, _)| t.id.get_ref())
        .collect();

    for (thing, file) in things(game) {
        let id = thing.id.get_ref();
        let available = starting.contains(id) || given.contains(id);
        let unlocks: Vec<&str> = game
            .rooms
            .iter()
            .filter(|r| r.opened_by.as_ref().is_some_and(|o| o.get_ref() == id))
            .map(|r| r.name.as_str())
            .collect();
        if !unlocks.is_empty() && !available {
            let waiting: Vec<&str> = steps
                .iter()
                .filter(|s| s.needs.iter().chain(s.uses).any(|r| r.get_ref() == id))
                .map(|s| s.file.as_str())
                .collect();
            let mut help = format!("add `{id}` to `gives` of the action that opens the way");
            if !waiting.is_empty() {
                help = format!("{help}; it is also needed in {}", waiting.join(", "));
            }
            diags.push(
                Diagnostic::warning(
                    file,
                    Some(thing.id.span()),
                    format!(
                        "`{id}` unlocks {}, but no action gives it",
                        unlocks.join(", ")
                    ),
                )
                .with_help(help)
                .about(Topic::Missing),
            );
        } else if !unlocks.is_empty() && !needed.contains(id) {
            // The key to a place is used by the place itself.
        } else if needed.contains(id) && !available {
            for step in steps {
                for r in step
                    .needs
                    .iter()
                    .chain(step.uses)
                    .filter(|r| r.get_ref() == id)
                {
                    diags.push(
                        Diagnostic::error(
                            &step.file,
                            Some(r.span()),
                            format!("`{id}` is needed here, but nothing gives it"),
                        )
                        .about(Topic::Missing)
                        .with_help(format!(
                            "add `{id}` to `gives` of some action, or set `starting = true` in {file}"
                        )),
                    );
                }
            }
            cycle_start_not_given(game, id, diags);
        } else if file == "info.toml" && (available || !thing.owners.is_empty()) {
            // Info is knowledge: it may just be said or shown, with no action needing it.
        } else if available && !needed.contains(id) && !thing.ending {
            diags.push(
                Diagnostic::warning(
                    file,
                    Some(thing.id.span()),
                    format!("`{id}` is never needed by any action"),
                )
                .with_help("add it to some `needs`, or set `ending = true` if it is an outcome")
                .about(Topic::Unused),
            );
        } else if !available && !needed.contains(id) {
            diags.push(
                Diagnostic::warning(
                    file,
                    Some(thing.id.span()),
                    format!("`{id}` is not used by any action"),
                )
                .about(Topic::Unused),
            );
        }
    }
}

fn check_colors(game: &Game, diags: &mut Vec<Diagnostic>) {
    let mut check = |color: Option<&Spanned<String>>, file: &str| {
        if let Some(c) = color
            && !is_hex_color(c.get_ref())
        {
            diags.push(
                Diagnostic::error(
                    file,
                    Some(c.span()),
                    format!("`{}` is not a color", c.get_ref()),
                )
                .with_help("write colors as #rrggbb, e.g. \"#c0392b\""),
            );
        }
    };
    for (id, person) in &game.people {
        check(person.color.as_ref(), &person_file(id));
    }
    for room in &game.rooms {
        check(room.color.as_ref(), "rooms.toml");
    }
    for category in &game.categories {
        check(category.color.as_ref(), "items.toml");
    }
    for segment in &game.segments {
        check(segment.color.as_ref(), "segments.toml");
    }
    for cycle in &game.cycles {
        check(cycle.color.as_ref(), "cycles.toml");
    }
    for faction in &game.factions {
        check(faction.color.as_ref(), "factions.toml");
    }
}

fn is_hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// The candidate with the smallest edit distance to `id`, if it is close enough to be a typo.
fn closest<'a>(id: &Id, candidates: impl Iterator<Item = &'a Id>) -> Option<&'a Id> {
    let target = id.as_str();
    candidates
        .map(|c| (edit_distance(target, c.as_str()), c))
        .filter(|(d, c)| *d <= 2.max(c.as_str().len() / 4))
        .min_by(|(d1, c1), (d2, c2)| d1.cmp(d2).then_with(|| c1.cmp(c2)))
        .map(|(_, c)| c)
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != *cb);
            cur.push((prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_distance_counts_single_edits() {
        assert_eq!(edit_distance("rusty-key", "rusty-key"), 0);
        assert_eq!(edit_distance("rusty-kee", "rusty-key"), 1);
        assert_eq!(edit_distance("rusty-ke", "rusty-key"), 1);
        assert_eq!(edit_distance("", "abc"), 3);
    }

    #[test]
    fn closest_ignores_unrelated_ids() {
        let ids: Vec<Id> = ["rusty-key", "sealed-letter"]
            .iter()
            .map(|s| Id::parse(s).unwrap())
            .collect();
        let typo = Id::parse("rusty-kee").unwrap();
        assert_eq!(closest(&typo, ids.iter()).unwrap().as_str(), "rusty-key");
        let unrelated = Id::parse("dragon").unwrap();
        assert!(closest(&unrelated, ids.iter()).is_none());
    }

    #[test]
    fn hex_colors() {
        assert!(is_hex_color("#c0392B"));
        assert!(!is_hex_color("c0392b"));
        assert!(!is_hex_color("#c039"));
        assert!(!is_hex_color("#gggggg"));
    }
}
