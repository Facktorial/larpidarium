//! Cycles, missing steps and bad causality, worked out from `needs`, `uses` and `gives` alone.
//!
//! The base is a reachability fixpoint: starting things are there, an action (or a decision
//! option) can happen once everything it needs and uses is there, and then what it gives is
//! there too. Items being used up, counters and decisions excluding each other are ignored, so
//! everything reported here is a problem in every playthrough. Each check reruns the fixpoint
//! with one thing withheld to see what depends on it.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::model::{Game, Node, Ref};
use crate::{Diagnostic, Id, Topic};

/// One action, or one decision with its options as alternatives.
struct Flow<'a> {
    file: String,
    title: &'a str,
    owners: &'a [Ref],
    /// Index of its segment in the game's order, if it is in one.
    segment: Option<usize>,
    /// The action itself, or one entry per option: (what it needs and uses, what it gives, the
    /// option's label).
    parts: Vec<(Vec<&'a Ref>, &'a [Ref], Option<&'a str>)>,
}

fn flows(game: &Game) -> Vec<Flow<'_>> {
    let index: HashMap<&Id, usize> = game
        .segments
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id.get_ref(), i))
        .collect();
    game.nodes
        .iter()
        .map(|(id, node)| {
            let parts = match node {
                Node::Action(a) => {
                    vec![(a.needs.iter().chain(&a.uses).collect(), &a.gives[..], None)]
                }
                Node::Decision(d) => d
                    .options
                    .iter()
                    .map(|o| {
                        (
                            o.needs.iter().chain(&o.uses).collect(),
                            &o.gives[..],
                            Some(o.label.as_str()),
                        )
                    })
                    .collect(),
            };
            Flow {
                file: format!("actions/{id}.toml"),
                title: node.title(),
                owners: node.owners(),
                segment: node.segment().and_then(|s| index.get(s.get_ref()).copied()),
                parts,
            }
        })
        .collect()
}

/// Which flows can happen, given the starting things and with `withheld` never appearing.
fn reach<'a>(
    flows: &[Flow<'a>],
    start: &HashSet<&'a Id>,
    withheld: Option<&Id>,
) -> (Vec<bool>, HashSet<&'a Id>) {
    let mut there: HashSet<&Id> = start
        .iter()
        .copied()
        .filter(|t| Some(*t) != withheld)
        .collect();
    let mut ready = vec![false; flows.len()];
    loop {
        let mut changed = false;
        for (i, f) in flows.iter().enumerate() {
            for (needs, gives, _) in &f.parts {
                if needs.iter().all(|r| there.contains(r.get_ref())) {
                    ready[i] = true;
                    for g in gives.iter().map(toml::Spanned::get_ref) {
                        if Some(g) != withheld && there.insert(g) {
                            changed = true;
                        }
                    }
                }
            }
        }
        if !changed {
            return (ready, there);
        }
    }
}

pub(super) fn check(game: &Game, diags: &mut Vec<Diagnostic>) -> Explained {
    let flows = flows(game);
    let by_thing = givers_of(&flows);
    let start: HashSet<&Id> = game
        .items
        .iter()
        .chain(&game.info)
        .filter(|t| t.starting)
        .map(|t| t.id.get_ref())
        .collect();
    let (base, there) = reach(&flows, &start, None);
    let explained = cycles(&flows, &by_thing, &there, &base, diags);
    order(game, &flows, &by_thing, &start, diags);
    gates(game, &flows, &by_thing, &start, &base, diags);
    removals(game, &flows, &start, &base, diags);
    nobody_has(game, &flows, &by_thing, diags);
    explained
}

/// For every thing, the flows that give it.
type Givers<'a> = HashMap<&'a Id, Vec<usize>>;

fn givers_of<'a>(flows: &[Flow<'a>]) -> Givers<'a> {
    let mut map: Givers<'a> = HashMap::new();
    for (i, f) in flows.iter().enumerate() {
        for g in f.parts.iter().flat_map(|(_, gives, _)| gives.iter()) {
            let list = map.entry(g.get_ref()).or_default();
            if !list.contains(&i) {
                list.push(i);
            }
        }
    }
    map
}

fn givers<'m>(map: &'m Givers<'_>, thing: &Id) -> impl Iterator<Item = usize> + 'm {
    map.get(thing).into_iter().flatten().copied()
}

/// What the cycle check already explained, so the simulation does not report it again: action
/// files, and decision options as (file, option index).
#[derive(Default)]
pub(crate) struct Explained {
    /// Files of actions and decisions that can never happen.
    pub(crate) files: HashSet<String>,
    /// Options that can never be chosen.
    pub(crate) options: HashSet<(String, usize)>,
}

/// For every blocked flow, the blocked flows that give something it lacks: (flow, thing).
fn waits<'a>(
    flows: &[Flow<'a>],
    by_thing: &Givers<'_>,
    there: &HashSet<&Id>,
    base: &[bool],
) -> Vec<Vec<(usize, &'a Id)>> {
    // A blocked flow waits for the blocked flows that give something it lacks: (flow, thing).
    flows
        .iter()
        .enumerate()
        .map(|(i, f)| {
            if base[i] {
                return Vec::new();
            }
            let mut w = Vec::new();
            for (needs, _, _) in &f.parts {
                for r in needs.iter().filter(|r| !there.contains(r.get_ref())) {
                    for g in givers(by_thing, r.get_ref()).filter(|g| !base[*g]) {
                        if !w.iter().any(|(x, t)| *x == g && *t == r.get_ref()) {
                            w.push((g, r.get_ref()));
                        }
                    }
                }
            }
            w
        })
        .collect()
}

/// Actions that can never happen because they wait for each other. Returns the files of every
/// action this explains (the cycle and what waits for it), so the simulation does not report
/// them again without a reason.
fn cycles(
    flows: &[Flow<'_>],
    by_thing: &Givers<'_>,
    there: &HashSet<&Id>,
    base: &[bool],
    diags: &mut Vec<Diagnostic>,
) -> Explained {
    let waits = waits(flows, by_thing, there, base);
    let reaches = |from: usize| -> Vec<bool> {
        let mut seen = vec![false; flows.len()];
        let mut todo: Vec<usize> = waits[from].iter().map(|(g, _)| *g).collect();
        while let Some(n) = todo.pop() {
            if !seen[n] {
                seen[n] = true;
                todo.extend(waits[n].iter().map(|(g, _)| *g));
            }
        }
        seen
    };
    let reach_of: Vec<Vec<bool>> = (0..flows.len()).map(reaches).collect();
    let mut explained = Explained::default();
    let mut done = vec![false; flows.len()];
    for i in 0..flows.len() {
        if done[i] || !reach_of[i][i] {
            continue;
        }
        // The cycle: every flow that i reaches and that reaches i back.
        let ring: Vec<usize> = (0..flows.len())
            .filter(|&j| j == i || (reach_of[i][j] && reach_of[j][i]))
            .collect();
        for &j in &ring {
            done[j] = true;
        }
        let links: Vec<String> = ring
            .iter()
            .flat_map(|&j| {
                waits[j]
                    .iter()
                    .filter(|(g, _)| ring.contains(g))
                    .map(move |(g, t)| {
                        format!(
                            "“{}” waits for `{t}` from “{}”",
                            flows[j].title, flows[*g].title
                        )
                    })
            })
            .collect();
        let stuck = |j: usize| ring.contains(&j) || ring.iter().any(|&r| reach_of[j][r]);
        let mut behind: Vec<String> = (0..flows.len())
            .filter(|&j| !ring.contains(&j) && stuck(j))
            .map(|j| format!("“{}”", flows[j].title))
            .collect();
        // Options of decisions that do happen, but need something only the cycle gives.
        for (j, f) in flows.iter().enumerate().filter(|(j, _)| base[*j]) {
            for (k, (needs, _, label)) in f.parts.iter().enumerate() {
                let blocked = needs.iter().any(|r| {
                    !there.contains(r.get_ref()) && givers(by_thing, r.get_ref()).any(&stuck)
                });
                if let (true, Some(label)) = (blocked, label) {
                    behind.push(format!("option “{} → {label}”", f.title));
                    explained.options.insert((flows[j].file.clone(), k));
                }
            }
        }
        let mut message = format!(
            "actions wait for each other, so none of them can happen: {}",
            links.join("; ")
        );
        if !behind.is_empty() {
            message = format!(
                "{message}. Because of it these never happen either: {}",
                behind.join(", ")
            );
        }
        // Point at what the first action of the cycle waits for.
        let span = flows[i]
            .parts
            .iter()
            .flat_map(|(needs, _, _)| needs.iter())
            .find(|r| {
                givers(by_thing, r.get_ref()).any(|g| ring.contains(&g))
                    && !there.contains(r.get_ref())
            })
            .map(|r| r.span());
        diags.push(
            Diagnostic::warning(&flows[i].file, span, message)
                .with_help("break the circle: one of these things has to come from somewhere else (another action, or `starting`)")
                .about(Topic::Cycle),
        );
        for j in (0..flows.len()).filter(|&j| stuck(j)) {
            explained.files.insert(flows[j].file.clone());
        }
    }
    explained
}

/// A segment needs something that only a later segment gives.
fn order(
    game: &Game,
    flows: &[Flow<'_>],
    by_thing: &Givers<'_>,
    start: &HashSet<&Id>,
    diags: &mut Vec<Diagnostic>,
) {
    for f in flows {
        let Some(here) = f.segment else { continue };
        let mut reported = BTreeSet::new();
        for (needs, _, _) in &f.parts {
            for r in needs {
                let thing = r.get_ref();
                if start.contains(thing) || !reported.insert(thing.clone()) {
                    continue;
                }
                let from: Vec<&Flow<'_>> = givers(by_thing, thing).map(|g| &flows[g]).collect();
                let all_later =
                    !from.is_empty() && from.iter().all(|g| g.segment.is_some_and(|s| s > here));
                if all_later {
                    let names: Vec<String> = from
                        .iter()
                        .map(|g| {
                            format!(
                                "“{}” ({})",
                                g.title,
                                game.segments[g.segment.unwrap_or(here)].name
                            )
                        })
                        .collect();
                    diags.push(
                        Diagnostic::warning(
                            &f.file,
                            Some(r.span()),
                            format!(
                                "`{thing}` is needed in {}, but only a later segment gives it: {}",
                                game.segments[here].name,
                                names.join(", ")
                            ),
                        )
                        .with_help("move the action that gives it earlier, or this one later")
                        .about(Topic::Causality),
                    );
                }
            }
        }
    }
}

/// Actions of a segment that can happen before the segment opens.
fn gates(
    game: &Game,
    flows: &[Flow<'_>],
    by_thing: &Givers<'_>,
    start: &HashSet<&Id>,
    base: &[bool],
    diags: &mut Vec<Diagnostic>,
) {
    for (i, seg) in game.segments.iter().enumerate() {
        let Some(opener) = &seg.opened_by else {
            continue;
        };
        let gate_id = opener.get_ref();
        let (without, _) = reach(flows, start, Some(gate_id));
        let early: Vec<&str> = flows
            .iter()
            .enumerate()
            .filter(|(j, f)| {
                f.segment == Some(i)
                    && base[*j]
                    && without[*j]
                    && !givers(by_thing, gate_id).any(|g| g == *j)
            })
            .map(|(_, f)| f.title)
            .collect();
        if !early.is_empty() {
            diags.push(
                Diagnostic::warning(
                    "segments.toml",
                    Some(opener.span()),
                    format!(
                        "{} opens with `{gate_id}`, but these of its actions can happen without it: “{}”",
                        seg.name,
                        early.join("”, “")
                    ),
                )
                .with_help(format!("add `{gate_id}` to their `needs` (or to something they need)"))
                .about(Topic::Causality),
            );
        }
        let from: Vec<&Flow<'_>> = givers(by_thing, gate_id).map(|g| &flows[g]).collect();
        if !from.is_empty() && from.iter().all(|g| g.segment.is_some_and(|s| s >= i)) {
            let by: Vec<&str> = from.iter().map(|g| g.title).collect();
            diags.push(
                Diagnostic::warning(
                    "segments.toml",
                    Some(opener.span()),
                    format!(
                        "`{gate_id}` opens {}, but it is given only in it or later (by “{}”)",
                        seg.name,
                        by.join("”, “")
                    ),
                )
                .with_help("the action that opens a segment belongs to an earlier one")
                .about(Topic::Causality),
            );
        }
    }
}

/// Actions of a character that can only happen after something took them out of the game.
fn removals(
    game: &Game,
    flows: &[Flow<'_>],
    start: &HashSet<&Id>,
    base: &[bool],
    diags: &mut Vec<Diagnostic>,
) {
    for thing in game.items.iter().chain(&game.info) {
        if thing.removes.is_empty() {
            continue;
        }
        let id = thing.id.get_ref();
        let (without, _) = reach(flows, start, Some(id));
        let removed = |o: &Ref| thing.removes.iter().any(|g| g.get_ref() == o.get_ref());
        for (j, f) in flows.iter().enumerate() {
            // A shared action is fine while someone who is still in the game can do it.
            let all_gone = !f.owners.is_empty() && f.owners.iter().all(removed);
            if all_gone && base[j] && !without[j] {
                let who: Vec<String> = f
                    .owners
                    .iter()
                    .map(|o| {
                        game.people
                            .get(o.get_ref())
                            .map_or_else(|| o.get_ref().to_string(), |p| p.name.clone())
                    })
                    .collect();
                diags.push(
                    Diagnostic::warning(
                        &f.file,
                        None,
                        format!(
                            "“{}” can only happen after `{id}`, which takes {} out of the game",
                            f.title,
                            who.join(", ")
                        ),
                    )
                    .with_help(format!(
                        "let it happen before `{id}`, or give it to someone else"
                    ))
                    .about(Topic::Causality),
                );
            }
        }
    }
}

/// `starting` things that no one holds and that are first needed after the first segment: a gap
/// in the middle of the story marked as if it were filled.
fn nobody_has(game: &Game, flows: &[Flow<'_>], by_thing: &Givers<'_>, diags: &mut Vec<Diagnostic>) {
    let mut first: HashMap<&Id, usize> = HashMap::new();
    for f in flows {
        let Some(seg) = f.segment else { continue };
        for r in f.parts.iter().flat_map(|(needs, _, _)| needs) {
            let e = first.entry(r.get_ref()).or_insert(seg);
            *e = (*e).min(seg);
        }
    }
    for (thing, file) in game
        .items
        .iter()
        .map(|t| (t, "items.toml"))
        .chain(game.info.iter().map(|t| (t, "info.toml")))
    {
        let id = thing.id.get_ref();
        let Some(&seg) = first.get(id) else { continue };
        let given = by_thing.contains_key(id);
        if thing.starting
            && !given
            && thing.owners.is_empty()
            && thing.location.is_none()
            && seg > 0
        {
            diags.push(
                Diagnostic::warning(
                    file,
                    Some(thing.id.span()),
                    format!(
                        "`{id}` is first needed in {}, but it is `starting` and nobody has it: where does it come from?",
                        game.segments[seg].name
                    ),
                )
                .with_help("let an action in an earlier segment give it, or name who has it in `owners`")
                .about(Topic::Missing),
            );
        }
    }
}
