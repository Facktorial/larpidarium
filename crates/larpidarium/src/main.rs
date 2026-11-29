//! `larpidarium` command-line entry point.

mod ai;
mod build;
mod check;
mod drafts;
mod edit;
mod new;
mod pdf;
mod schema;
mod serve;
mod writers;

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use miette::Result;

/// Turn a LARP written in TOML into a graph web page and character sheets.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Create a new game folder, asking for its title, language, kind, parts and organizers.
    New {
        /// Folder to create (asked when missing).
        dir: Option<PathBuf>,
        /// Title of the game.
        #[arg(long)]
        title: Option<String>,
        /// Language of the game: cs or en.
        #[arg(long)]
        language: Option<String>,
        /// Kind of game: larp, evzentura or adventura.
        #[arg(long)]
        kind: Option<String>,
        /// Number of parts (acts, floors or stations), 0 to 20.
        #[arg(long)]
        segments: Option<u8>,
        /// Organizers, separated by commas.
        #[arg(long)]
        organizers: Option<String>,
        /// Take the defaults for everything not given, without asking.
        #[arg(short, long)]
        yes: bool,
    },
    /// Validate a game folder and report errors.
    Check {
        /// Folder containing `game.toml`.
        dir: PathBuf,
    },
    /// Set up editor autocomplete for a game: JSON Schemas in `.schemas/` and a `.taplo.toml`.
    Schema {
        /// Folder containing `game.toml`.
        #[arg(default_value = ".")]
        dir: PathBuf,
    },
    /// Generate the static site into `dist/`.
    Build {
        /// Folder containing `game.toml`.
        dir: PathBuf,
        /// Output folder.
        #[arg(short, long, default_value = "dist")]
        out: PathBuf,
        /// Open the generated page in the default browser.
        #[arg(long)]
        open: bool,
    },
    /// Serve the game on <http://localhost> with editing in the browser and live reload.
    Serve {
        /// Folder containing `game.toml`.
        dir: PathBuf,
        /// Port to listen on (only on 127.0.0.1).
        #[arg(short, long, default_value_t = 7878)]
        port: u16,
        /// Open the page in the default browser.
        #[arg(long)]
        open: bool,
    },
    /// Generate player and organizer sheets as PDF (LaTeX compiled by tectonic).
    Pdf {
        /// Folder containing `game.toml`.
        dir: PathBuf,
        /// Output folder.
        #[arg(short, long, default_value = "dist/pdf")]
        out: PathBuf,
        /// Only write the `.tex` files, do not run tectonic.
        #[arg(long)]
        tex_only: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::New {
            dir,
            title,
            language,
            kind,
            segments,
            organizers,
            yes,
        } => new::run(&new::Answers {
            dir,
            title,
            language,
            kind,
            segments,
            organizers,
            yes,
        }),
        Command::Check { dir } => check::run(&dir),
        Command::Schema { dir } => schema::run(&dir),
        Command::Build { dir, out, open } => build::run(&dir, &out, open),
        Command::Serve { dir, port, open } => serve::run(&dir, port, open),
        Command::Pdf { dir, out, tex_only } => pdf::run(&dir, &out, tex_only),
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::Cli;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }
}
