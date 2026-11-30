# 0015: Printed files are outdated one by one, each game in its own folder

Status: accepted, built 2026-11-30

## Context

The print page listed every file in `dist/pdf`. That folder was shared by every game served from
the same place, and a whole run was "outdated" as soon as any game file changed. The author: "there
should be only pdf relevant for current game, warning sign should be at pdf generated for e.g.
characters whose profile was updated in meantime".

## Decision

- Under `serve`, each game prints into `dist/pdf/<game folder>-<short hash of its path>`: two games
  with the same folder name do not share one. The `pdf` command keeps `dist/pdf` (or `--out`).
- A run also writes `.game-sources.json`: the text of every game TOML file and LaTeX template and a
  hash of every picture, as they were when the run started. The page compares that with now, so
  an edit made while tectonic runs, in the same second, or a deleted file is noticed (file times
  are not used for this).
- A changed file outdates:
  - every `_…` document (they hold everything);
  - every sheet when it is shared (`game.toml`, `segments.toml`, `rooms.toml`, `rules.toml`,
    `factions.toml`, `cycles.toml`, `counters.toml`, `blocks.toml`) or a LaTeX template;
  - the sheet `<id>` when the file is its own (`people/<id>.toml`…), names `"<id>"` then or now
    (removing someone from an action counts), or is named by the sheet's own file (a relation shows
    the other person's name).
- Files left over from an earlier run are outdated; without `.game-sources.json` (files from an
  older larpidarium) the whole-game version decides, as before.

## Consequences

- The rule is textual: a file that mentions an id in prose only, or a quoted string that happens to
  be an id, outdates that sheet too. A false ⚠ costs one remake; a missed one would print old text.
- A change the rule cannot place (a new larpidarium version, which changes the built-in templates)
  shows one line on the page instead of marking files.
