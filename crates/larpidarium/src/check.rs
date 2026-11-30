//! `larpidarium check`: read a game folder, validate it, print the problems.

use std::fs;
use std::path::Path;

use larp_model::model::Node;
use larp_model::{Checked, Diagnostic, Game, Playthroughs, Severity, SourceFile, Topic};
use miette::{
    IntoDiagnostic, LabeledSpan, MietteDiagnostic, NamedSource, Report, Result, WrapErr, miette,
};

/// Runs the `check` command on `dir`.
pub(crate) fn run(dir: &Path) -> Result<()> {
    let loaded = load_game(dir)?;
    print_loads(&loaded.game);
    print_progress(&loaded.game);
    let ideas = crate::drafts::open_ideas(dir);
    if ideas > 0 {
        println!("  ideas: {ideas} open draft(s) in drafts/ (see /writing in `larpidarium serve`)");
    }
    Ok(())
}

/// `progress: 12/30 done, 5 in review, 3 drafts (10 untracked) · Jana 4/6`, if anything has a status.
fn print_progress(game: &Game) {
    use std::fmt::Write as _;
    let p = larp_graph::progress(game);
    if p.is_untracked() {
        return;
    }
    let a = &p.all;
    let mut line = format!(
        "  progress: {}/{} done, {} in review, {} draft(s)",
        a.done,
        a.total(),
        a.review,
        a.draft
    );
    if a.untracked > 0 {
        let _ = write!(line, " ({} untracked)", a.untracked);
    }
    let writers: Vec<String> = p
        .writers
        .iter()
        .map(|(w, c)| format!("{w} {}/{}", c.done, c.total()))
        .collect();
    if !writers.is_empty() {
        let _ = write!(line, " · {}", writers.join(" · "));
    }
    println!("{line}");
}

/// A valid game with everything `check` found out about it.
pub(crate) struct Loaded {
    /// The game.
    pub(crate) game: Game,
    /// Warnings (a loaded game has no errors).
    pub(crate) diagnostics: Vec<Diagnostic>,
    /// Simulation result.
    pub(crate) playthroughs: Option<Playthroughs>,
}

/// Reads and validates `dir`, prints all diagnostics and a summary, returns the game if valid.
pub(crate) fn load_game(dir: &Path) -> Result<Loaded> {
    let files = read_game_dir(dir)?;
    let checked = load_with_images(dir, &files);
    // Grouped by kind (cycles, missing steps, wrong order, unused items, the rest).
    let mut sorted: Vec<&Diagnostic> = checked.diagnostics.iter().collect();
    sorted.sort_by_key(|d| (d.topic, std::cmp::Reverse(d.severity)));
    let mut topic = None;
    for diagnostic in sorted {
        if topic != Some(diagnostic.topic) {
            topic = Some(diagnostic.topic);
            eprintln!("── {} ──", topic_title(diagnostic.topic));
        }
        eprintln!("{:?}", to_report(diagnostic, &files));
    }
    let errors = checked.count(Severity::Error);
    let warnings = checked.count(Severity::Warning);
    let summary = checked.game.as_ref().map(|g| summary(g, &checked));
    match (checked.game, summary) {
        (Some(game), Some(summary)) => {
            println!("✔ {summary}");
            if let Some(p) = &checked.playthroughs {
                print_playthroughs(&game, p);
            }
            Ok(Loaded {
                game,
                diagnostics: checked.diagnostics,
                playthroughs: checked.playthroughs,
            })
        }
        _ => Err(miette!(
            "{} has {errors} error(s) and {warnings} warning(s)",
            dir.display()
        )),
    }
}

/// The picture files in `dir/images/` that pages can show, as `images/<name>`.
pub(crate) fn images(dir: &Path) -> std::collections::BTreeSet<String> {
    let Ok(entries) = fs::read_dir(dir.join("images")) else {
        return std::collections::BTreeSet::new();
    };
    entries
        .filter_map(std::result::Result::ok)
        .filter(|e| e.path().is_file())
        .map(|e| format!("images/{}", e.file_name().to_string_lossy()))
        .filter(|p| larp_model::model::is_image_path(p))
        .collect()
}

/// [`larp_model::load`] plus the pictures in `dir/images/` and warnings about missing ones.
pub(crate) fn load_with_images(dir: &Path, files: &[SourceFile]) -> Checked {
    let mut checked = larp_model::load(files);
    if let Some(game) = checked.game.as_mut() {
        game.images = images(dir);
        checked.diagnostics.extend(larp_model::missing_images(game));
    }
    checked
}

/// Reads every `.toml` file in `dir` and its `actions/`, `people/`, `map-presets/` and
/// `newspaper/` folders, sorted by path.
pub(crate) fn read_game_dir(dir: &Path) -> Result<Vec<SourceFile>> {
    if !dir.is_dir() {
        return Err(miette!("{} is not a folder", dir.display()));
    }
    let mut files = Vec::new();
    for sub in ["", "actions", "people", "map-presets", "newspaper"] {
        let folder = dir.join(sub);
        if !folder.is_dir() {
            continue;
        }
        let entries = fs::read_dir(&folder)
            .into_diagnostic()
            .wrap_err_with(|| format!("cannot list {}", folder.display()))?;
        for entry in entries {
            let path = entry.into_diagnostic()?.path();
            // Hidden files (`.taplo.toml` from `larpidarium schema`) are editor settings, not game.
            let hidden = path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'));
            if path.is_file() && !hidden && path.extension().is_some_and(|e| e == "toml") {
                let text = fs::read_to_string(&path)
                    .into_diagnostic()
                    .wrap_err_with(|| format!("cannot read {}", path.display()))?;
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let rel = if sub.is_empty() {
                    name.into_owned()
                } else {
                    format!("{sub}/{name}")
                };
                files.push(SourceFile { path: rel, text });
            }
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

fn topic_title(topic: Topic) -> &'static str {
    match topic {
        Topic::Cycle => "Cycles: actions that wait for each other",
        Topic::Missing => "Missing steps",
        Topic::Causality => "Wrong order and logic",
        Topic::Unused => "Unused items",
        Topic::Characters => "Characters still being written",
        Topic::Other => "Other",
    }
}

fn to_report(d: &Diagnostic, files: &[SourceFile]) -> Report {
    let severity = match d.severity {
        Severity::Error => miette::Severity::Error,
        Severity::Warning => miette::Severity::Warning,
    };
    let message = if d.span.is_some() {
        d.message.clone()
    } else {
        format!("{}: {}", d.file, d.message)
    };
    let mut diag = MietteDiagnostic::new(message).with_severity(severity);
    if let Some(help) = &d.help {
        diag = diag.with_help(help);
    }
    if let Some(span) = &d.span {
        diag = diag.with_label(LabeledSpan::at(span.clone(), "here"));
    }
    let report = Report::new(diag);
    match files.iter().find(|f| f.path == d.file) {
        Some(f) if d.span.is_some() => {
            report.with_source_code(NamedSource::new(&f.path, f.text.clone()).with_language("toml"))
        }
        _ => report,
    }
}

/// One line per organizer, NPC and room that runs something: total and busiest segment.
fn print_loads(game: &Game) {
    let lines: Vec<String> = larp_graph::loads(game)
        .into_iter()
        .filter(|(_, l)| l.total > 0)
        .map(|(name, l)| match l.peak {
            Some((seg, n)) if game.segments.len() > 1 && n > 1 => {
                format!("{name} {} (peak {seg}: {n})", l.total)
            }
            _ => format!("{name} {}", l.total),
        })
        .collect();
    if !lines.is_empty() {
        println!("  load: {}", lines.join(" · "));
    }
}

fn print_playthroughs(game: &Game, p: &Playthroughs) {
    let name = |id: &larp_model::Id| {
        game.items
            .iter()
            .chain(&game.info)
            .find(|t| t.id.get_ref() == id)
            .map_or_else(|| id.to_string(), |t| t.name.clone())
    };
    let limit = if p.truncated { " (stopped early)" } else { "" };
    println!(
        "  playthroughs: {} possible outcomes{limit}, {} reachable ending(s)",
        p.end_states,
        p.endings.len()
    );
    for (id, path) in &p.endings {
        let route = if path.is_empty() {
            "no decision needed".to_owned()
        } else {
            path.join("; ")
        };
        println!("  • {}: {route}", name(id));
    }
}

fn summary(game: &Game, checked: &Checked) -> String {
    let decisions = game
        .nodes
        .values()
        .filter(|n| matches!(n, Node::Decision(_)))
        .count();
    format!(
        "{}: {} actions ({decisions} decisions), {} people, {} rooms, {} items, {} info · {} warning(s)",
        game.meta.title,
        game.nodes.len(),
        game.people.len(),
        game.rooms.len(),
        game.items.len(),
        game.info.len(),
        checked.count(Severity::Warning),
    )
}
