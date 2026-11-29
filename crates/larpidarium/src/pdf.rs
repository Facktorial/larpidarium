//! `larpidarium pdf`: player sheets as LaTeX, compiled to PDF with tectonic.

use std::fs;
use std::path::Path;

use larp_model::model::Role;
use miette::{IntoDiagnostic, Result, WrapErr, miette};

use crate::build::read_named_template;
use crate::check::load_game;

/// File name of the document with every sheet; ids cannot start with `_`, so no player clashes.
const ALL: &str = "_all-players.tex";
/// The same for organizer sheets.
const ALL_ORGANIZERS: &str = "_all-organizers.tex";
/// Where a game keeps its own player LaTeX template.
const TEMPLATE: &str = "templates/player.tex.j2";
/// Where a game keeps its own organizer LaTeX template.
const ORGANIZER_TEMPLATE: &str = "templates/organizer.tex.j2";

/// What [`generate`] wrote.
#[derive(Debug)]
pub(crate) struct Report {
    /// The `.pdf` files (the `.tex` files with `tex_only`), in the order they were written.
    pub(crate) files: Vec<std::path::PathBuf>,
    /// Problems that did not stop the run, such as glyphs missing from a font (also passed to
    /// `say` as they happen).
    pub(crate) notes: Vec<String>,
}

/// Runs the `pdf` command: one `.tex` (and `.pdf`) per player plus `_all-players` with every sheet,
/// and the same for organizer sheets in `organizers/` and `_all-organizers`.
pub(crate) fn run(dir: &Path, out: &Path, tex_only: bool) -> Result<()> {
    let report = generate(dir, out, tex_only, &|line| println!("{line}"))?;
    let what = if tex_only { "LaTeX file(s)" } else { "PDF(s)" };
    println!("✔ wrote {} {what} in {}", report.files.len(), out.display());
    Ok(())
}

/// Writes the `.tex` files into `out` and, unless `tex_only`, compiles them; `say` gets progress
/// lines. Used by the `pdf` command and the print page of `serve`.
pub(crate) fn generate(
    dir: &Path,
    out: &Path,
    tex_only: bool,
    say: &dyn Fn(&str),
) -> Result<Report> {
    let loaded = load_game(dir)?;
    // Sheets show texts with `[[links]]` replaced.
    let shown = larp_model::text::expand(&loaded.game);
    let game = &shown;
    let graph = larp_graph::build(
        &loaded.game,
        &loaded.diagnostics,
        loaded.playthroughs.as_ref(),
    );
    let template = read_named_template(dir, TEMPLATE)?;
    let template_name = template.as_ref().map_or_else(
        || "the built-in LaTeX template".to_owned(),
        |_| dir.join(TEMPLATE).display().to_string(),
    );

    let players: Vec<_> = game
        .people
        .iter()
        .filter(|(_, p)| p.role == Role::Player)
        .map(|(id, _)| (id, larp_graph::destiny(game, &graph, id)))
        .collect();
    fs::create_dir_all(out)
        .into_diagnostic()
        .wrap_err_with(|| format!("cannot create {}", out.display()))?;

    let mut files = Vec::new();
    for (id, destiny) in &players {
        let tex = render(game, &[(id, destiny)], template.as_deref(), &template_name)?;
        files.push(write(&out.join(format!("{id}.tex")), &tex)?);
    }
    if !players.is_empty() {
        let all: Vec<_> = players.iter().map(|(id, d)| (*id, d)).collect();
        let tex = render(game, &all, template.as_deref(), &template_name)?;
        files.push(write(&out.join(ALL), &tex)?);
    }
    files.extend(organizers(dir, game, out)?);
    files.extend(packing(dir, game, out)?);
    files.extend(newspaper(dir, game, out)?);
    if files.is_empty() {
        return Err(miette!(
            "the game has no people or rooms, so there are no sheets to print"
        ));
    }

    if tex_only {
        return Ok(Report {
            files,
            notes: Vec::new(),
        });
    }
    if !larp_pdf::available() {
        return Err(miette!(
            help = larp_pdf::INSTALL_HINT,
            "`tectonic` was not found; the .tex files are in {} (use --tex-only to skip PDFs)",
            out.display()
        ));
    }
    say(&format!(
        "  compiling {} file(s) with tectonic (the first run downloads LaTeX packages)…",
        files.len()
    ));
    let mut failed = Vec::new();
    let mut pdfs = Vec::new();
    let mut notes = Vec::new();
    for file in &files {
        match larp_pdf::compile(file) {
            Ok(done) => {
                if !done.missing_glyphs.is_empty() {
                    let note = format!(
                        "{}: no glyph for {} (left out of the PDF)",
                        done.pdf.display(),
                        done.missing_glyphs.join(", ")
                    );
                    // Said at once, so it is seen even when another file fails later.
                    say(&format!("  ⚠ {note}"));
                    notes.push(note);
                }
                pdfs.push(done.pdf);
            }
            Err(e) => failed.push(e.to_string()),
        }
    }
    if !failed.is_empty() {
        return Err(miette!(
            "{} of {} file(s) failed to compile:\n\n{}",
            failed.len(),
            files.len(),
            failed.join("\n\n")
        ));
    }
    Ok(Report { files: pdfs, notes })
}

/// `organizers/<id>.tex` for every organizer, NPC and room, and `_all-organizers.tex`.
fn organizers(dir: &Path, game: &larp_model::Game, out: &Path) -> Result<Vec<std::path::PathBuf>> {
    let template = read_named_template(dir, ORGANIZER_TEMPLATE)?;
    let name = template.as_ref().map_or_else(
        || "the built-in organizer LaTeX template".to_owned(),
        |_| dir.join(ORGANIZER_TEMPLATE).display().to_string(),
    );
    let schedules: Vec<_> = larp_graph::schedule_owners(game)
        .into_iter()
        .map(|id| larp_graph::schedule(game, id))
        .collect();
    if schedules.is_empty() {
        return Ok(Vec::new());
    }
    let folder = out.join("organizers");
    fs::create_dir_all(&folder)
        .into_diagnostic()
        .wrap_err_with(|| format!("cannot create {}", folder.display()))?;
    let render = |list: &[&larp_graph::Schedule]| {
        larp_render::organizer_sheets_tex(game, list, template.as_deref())
            .map_err(|e| miette!("{e}"))
            .wrap_err_with(|| format!("cannot render the organizer sheets with {name}"))
    };
    let mut files = Vec::new();
    for s in &schedules {
        files.push(write(
            &folder.join(format!("{}.tex", s.id)),
            &render(&[s])?,
        )?);
    }
    let all: Vec<_> = schedules.iter().collect();
    files.push(write(&out.join(ALL_ORGANIZERS), &render(&all)?)?);
    Ok(files)
}

/// `_packing.tex` when the game has props to bring, `_handouts.tex` when it has handouts.
/// The leading underscore keeps them apart from player sheets, which are named by id.
fn packing(dir: &Path, game: &larp_model::Game, out: &Path) -> Result<Vec<std::path::PathBuf>> {
    let packing = larp_graph::packing(game);
    let mut files = Vec::new();
    for (page, file, name, wanted) in [
        (
            larp_render::Page::Packing,
            "_packing.tex",
            "templates/packing.tex.j2",
            !packing.before.is_empty() || !packing.during.is_empty(),
        ),
        (
            larp_render::Page::Handouts,
            "_handouts.tex",
            "templates/handouts.tex.j2",
            !packing.handouts.is_empty(),
        ),
    ] {
        if !wanted {
            continue;
        }
        let template = read_named_template(dir, name)?;
        let tex = larp_render::packing_tex(game, &packing, page, template.as_deref())
            .map_err(|e| miette!("{e}"))
            .wrap_err_with(|| format!("cannot render {file}"))?;
        files.push(write(&out.join(file), &tex)?);
    }
    Ok(files)
}

/// `_newspaper.tex` with every issue, when the game has a newspaper.
fn newspaper(
    dir: &Path,
    game: &larp_model::Game,
    out: &Path,
) -> Result<Option<std::path::PathBuf>> {
    if game.newspaper.is_empty() {
        return Ok(None);
    }
    // Pictures are found next to the .tex file, as `images/<name>`.
    crate::build::copy_images(dir, game, out)?;
    let template = read_named_template(dir, "templates/newspaper.tex.j2")?;
    let tex = larp_render::newspaper_tex(game, &larp_graph::newspaper(game), template.as_deref())
        .map_err(|e| miette!("{e}"))
        .wrap_err("cannot render _newspaper.tex")?;
    Ok(Some(write(&out.join("_newspaper.tex"), &tex)?))
}

fn render(
    game: &larp_model::Game,
    people: &[(&larp_model::Id, &larp_graph::Destiny)],
    template: Option<&str>,
    template_name: &str,
) -> Result<String> {
    larp_render::player_sheets_tex(game, people, template)
        .map_err(|e| miette!("{e}"))
        .wrap_err_with(|| format!("cannot render the LaTeX sheets with {template_name}"))
}

fn write(path: &Path, text: &str) -> Result<std::path::PathBuf> {
    fs::write(path, text)
        .into_diagnostic()
        .wrap_err_with(|| format!("cannot write {}", path.display()))?;
    Ok(path.to_owned())
}
