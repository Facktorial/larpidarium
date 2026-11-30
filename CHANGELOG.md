# Changelog

Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versions: [SemVer](https://semver.org).

## Unreleased

### Changed

- A link dragged between actions is always a plain connection (no name prompt), and cards and
  details show connections as **Když:** / **Tak:** with the action, option or cycle at the other
  end; Potřebuje/Dává list only items and infos.
- The print page lists only the current game's PDFs (each game has `dist/pdf/<game folder>`) and
  marks ⚠ only the files whose sources changed since, e.g. the sheet of a character who was edited.
- Unfinished characters are one warning each ("Smrt: the sheet has no backstory, whereabouts, goals
  yet") in a new group, Nedopsané postavy, instead of a warning per missing part under Ostatní.
- Present characters of a segment: a character placed on a segment (`segment` on the person) only
  in that one, or in all with `"all"`; others by their life; organizers are left out.
- An Evžentura's floors are places (`rooms.toml`, locked one after another), not segments: segments
  are units of the story. `cargo larpidarium new` creates them so, and the viewer no longer calls
  segments floors.
- More helpful warnings for unfinished games, grouped by kind in `check` and in Problémy:
  - new: actions that wait for each other in a cycle (one warning naming the links and what is
    stuck behind them); something needed in a segment that only a later one gives; `starting`
    things nobody has that first appear mid-game;
  - new key `removes` on an item or info (warns about a character acting only after leaving the game);
  - info nobody needs is no longer reported: it may just be knowledge.
- GitHub Pages shows lost-abbey at `/larpidarium/` (was the Evžentura example) and the Evžentura
  of 29 November at `/larpidarium/evzentura/29_11/`.

### Fixed

- An opened cycle stays open after a save, so a link just drawn into it shows from node to node
  (it used to close when opened from the page address).
- With cycles, world cards placed by hand earlier (in this browser or in `layout.toml`) no longer
  land in another segment's colour when segments widen: they are kept inside their own segment.
- An opened cycle (columns view) no longer sticks out of its segment: segment columns widen to fit
  the cycles that run in them. In a game with cycles, world cards placed by hand may then sit left of
  their segment; drag them back, or drop their positions from `layout.toml`.

### Added

- The person form edits goals, secrets and every sheet section (backstory, whereabouts, appearance,
  new ones with + Sekce listu) of existing people too. Esc closes the editing form and the details panel.
- Example game `examples/evzentura2_0`: the old Evžentura 2.0 transcribed from its PDFs (characters,
  items by value, mechanics as rules, trades and the four ways to free Julie).
- A cycle can say what starts it: `needs` in `[[cycle]]`, drawn as an arrow from the action or
  option that gives it into the cycle's frame. Drop a link on a cycle's frame (collapsed, or outside
  its steps) to set it; click the arrow to delete it. `POST /api/cycle/needs`.
- **↦ Jen šipka** in a line's menu turns the info it carries into a plain connection (`link = true`,
  `POST /api/link/arrow`), so it leaves Dává/Potřebuje and the sheets; for links drawn before
  connections existed. Not offered for an info known from the start, an ending or a lock key.
- Lines into and out of an opened cycle go from node to node (clickable and deletable like any
  other), around the cards when the target lies back to the left; a link into a cycle keeps it open.
  Only a collapsed cycle gathers lines at its frame.
- A link dragged onto a cycle: a collapsed cycle opens, and dropped into an empty spot of a step
  it makes a new action there (owned by the hero), connected.
- Kinds of cycles: `[[kind]]` in `cycles.toml` with its own steps; a cycle picks one with `kind`
  (ADR 0018). **+ Cyklus** in the editor, and the Cykly tab lists kinds (with their steps) and
  cycles, each editable; a new kind starts with the 8 steps of the hero's journey.
- Places: ✎ next to each place in the side list, and a 📍 place picker in an action's or decision's
  details sets where it happens without opening the form (`POST /api/link` with `key = "room"`).
- Repeatable decisions: `repeatable = true` (a checkbox in the form, ↻ on the node) lets a decision
  be made again; the check simulates it. `back = true` on an option ("after it the decision comes
  again") is drawn as a loop over the node; dragging an option onto its own decision sets it and
  deleting the loop removes it (ADR 0017).
- Connections: a drag with an empty name links two actions with an info marked `link = true`, shown
  only as the arrow; Dává/Potřebuje on nodes, sheets, profiles, Znalosti and the item lists leave
  such info out.
- A clicked line is selected and the Delete key removes it. Lines from one node into every option of
  a decision are drawn as one line into the decision. An option that gives what its own decision needs
  is drawn as a loop over the node.
- Undo in the graph: **↶ Zpět** and Ctrl+Z take back the last layout change (a move, a bend, a
  line's side), else the last change of the files (a save, a delete, a link) while `serve` runs;
  never over a file changed since by a draft or an editor (ADR 0016).
- Click a line: make it enter its target from the top (arrow from the bottom) or the left, remembered with
  the layout and saved to `layout.toml` `[sides]` by **Uložit rozložení do hry**; or delete just
  that line.
- Consequences by dragging: under `serve`, drag the dot on an action or a decision option onto
  another action or decision; name the consequence (a new info, or an existing item or info) and
  the option gives it and the target needs it.
- Where an action or decision happens: `room = "<place>"`, independent of its segment (when). Set
  in the form (Kde se to děje), shown as 📍 on the node and in its details, listed in Místa and on
  the place's organizer sheet; a locked place's key and the floor view take it into account.
- Print page: PDFs made earlier stay listed after leaving the page, with when they were made,
  marked ⚠ outdated when the game changed since or when a file is left over from an earlier run.
- Places and subplaces: a place in `rooms.toml` can be part of another (`parent`) and locked
  (`opened_by`, such as an elevator key); characters stand in a place (`room`). **+ Místo** adds,
  edits and deletes places in the browser, Místa shows them as a tree and Přechody the locked ones.
  `check` warns about actions in a locked place that skip its key, keys got only inside the place
  they unlock, and keys nobody gives.
- Levels: a game without segments whose top-level places are locked (an Evžentura's floors) is
  shown by floor, as before: a band per floor in the graph (lines between floors cross), the Patra
  tab and per-floor Přechody. Organizer sheets and PDFs still go by segments.
- `rules.toml`: game rules and mechanics for organizers (`[[rule]]` with a name, text and an
  optional segment), shown in a new **Pravidla** tab.
- **Přechody** tab in an Evžentura or adventure: for each floor (station) the way in, the action
  that leads to the next one or to an ending, the steps to it, and ⚠ where no action leads on.
- `larpidarium new` creates a game, asking one by one for its name, folder, language, kind,
  number of parts and organizers (Enter takes the default; flags and `--yes` skip the questions).
  In the repository, `cargo larpidarium <command>` runs it without installing.
- Release workflow: a tag `v<version>` builds Linux, macOS and Windows archives and publishes a
  GitHub release with the changelog section as notes (`just release-prep`, `docs/releasing.md`).
- **+ Postava** under `serve`: add, edit (✎ in the legend) and delete people in the browser (name,
  role, color, who plays them, segment, hints; goals and secrets for new people).
- Example `current_evzentura`: the current Evžentura from the author's Google document, at
  `/larpidarium/evzentura/current/`. The document, lore and questions live in a private repo with a
  fetch script and a keeper agent.
- Interactive guide written as a game (`examples/guide`, on GitHub Pages at `/larpidarium/guide/`):
  chapters are stations, parts of the app are rooms, each step's rule is in its detail.
- Text guide (`guide.html`, **Návod** in the menu of every page; on GitHub Pages at
  `/larpidarium/about/`).
- Example `Evzentura_29_11`: the Evžentura of 29 November, made only from its notes.
- Newspaper pictures (`image`, `caption`; files in `images/`) on the page and in the PDF, and an
  editor on the newspaper page under `serve` (edit, add, reorder and delete articles and issues,
  upload pictures).
- One menu on every page (Graph · Writing · Print, hidden in print) and a print page
  (`print.html`) listing every printable; under `serve` it makes the PDFs with one click.
- In-game newspaper: `newspaper/<id>.toml` issues (before the game or at a segment) with news,
  rumors and ads, shown on `newspaper.html` and printed by `pdf` as `_newspaper.tex` in the style
  of the author's existing papers (CTAN `newspaper` package); a journalist writer on `/writing`.
- Writing page in `serve` (`/writing`): AI writers (plot, voice, puzzles and hints, NPCs and
  organizers, handouts and props) and critics (balance and agency, lore) work through copy and
  paste of a prompt; their answers become drafts in `drafts/` with a diff, a check and an Apply
  button. Unapplied drafts are a list of ideas, counted by `check`. Games can add writers in
  `writers/`.
- The writing page asks Claude directly when it can: through the `claude` command (Claude Code
  login) or the Claude API with `ANTHROPIC_API_KEY`, with Sonnet 5.5 or Opus 5.5.
- Game kinds: `kind = "larp" | "evzentura" | "adventura"` in `game.toml` changes what the viewer
  calls segments (floors, stations), which checks apply, and what the AI writers are told. People
  can be played by an organizer (`played_by`), sit in a segment (`segment`, or `"all"` for the whole
  game) and give hints (`hints = true`); organizer sheets list the characters they play per floor.
  The Evžentura example uses them.
- Rounds on the writing page: several writers and critics take turns on one draft (up to three
  times over), each building on the turns before; stop between turns, or go through them by copy
  and paste. With the `claude` command every writer can look things up in `world/`.
- Vztahy tab: clicking a line shows both characters' texts in a panel to the right of the graph;
  clicking a person lists all their relationships, to others and to them.
- Factions in `factions.toml`: members write `factions = [...]`, every member's sheet gets the
  faction's goals, secrets and sections, factions can own actions and items for all members, get
  an organizer sheet, and show up in the viewer (owner list, Frakce tab, People column).
- Relationships: `check` warns when a player character has a relation with another player character
  who has none back, and the viewer has a Vztahy tab with a relationship graph.
- Counters: `counters.toml` with numbers (suspicion, money, the hour) that actions and options
  `change` and `require`; the simulation follows them, check reports impossible requirements,
  and the viewer and organizer sheets show them. `≥`, `≤` and `−` now print in PDFs.
  The simulation now also tries both orders of two actions when one can lead to an action that
  takes something the other needs, so it finds more playthroughs; very large games may reach the
  simulation limit sooner.
- Balance tab in the viewer: player characters side by side (acts, decisions, goals, secrets,
  relations both ways, people met, knowledge, items, sheet words, idle segments), with numbers
  below half the median highlighted.
- Character profiles: `profiles/<id>.html` for every person, with relationships both ways and a
  timeline of their life, phases and actions (what they find out, are told, get and use up);
  linked from the viewer with 👤.
- Inventory and handouts: items and info take `prop`, `quantity`, `location` and `handout`; the
  viewer has an Inventář tab, `build` writes `packing.html` and `handouts.html`, and `pdf` writes
  `_packing` and `_handouts`.
- Who knows what: a Znalosti tab in the viewer shows for every info who knows it from the start,
  who finds it out and who is told, and when; `check` warns when a sheet or a brief names an info
  (`[[info-id]]`) before the reader can know it.
- The example game lost-abbey has a faction (Konvent), shared blocks and both-way relationships.
- Shared texts and facts in `blocks.toml`: write `[[id]]` in any text to include a block or show
  the name of a person, room, item or info. Blocks with `show` appear on those players' sheets.
  `check` reports unknown links, blocks that include themselves and unused blocks; the viewer has
  a Texty tab, and the editor keeps the links as written.
- Writing status: `status = "draft" | "review" | "done"` and `writer` on actions, decisions and
  people. `check` prints the progress; Game health shows a progress bar, writers and what is still
  open, and filters the graph by status or writer; the browser editor sets both.
- `larpidarium schema DIR`: JSON Schemas of every game file and a `.taplo.toml`, so editors with
  Taplo (VS Code: Even Better TOML) autocomplete keys and underline mistakes. The schemas are also
  in `schemas/`, applied to the examples, checked in CI (`just schemas`).
- Organizer sheets for every organizer, non-player character and room: load per segment, items to
  have ready, and the running order with who takes part, organizer text, what players read and who
  provides each needed thing. As HTML (`organizers/<id>.html`, 📋 in the viewer) and PDF
  (`pdf/organizers/`, `_all-organizers.pdf`). `check` prints the load of each.
- `larpidarium pdf`: player sheets as LaTeX documents (one per player and `_all-players`), compiled
  to PDF with tectonic; `--tex-only` writes just the `.tex`. Same three parts as the HTML sheet,
  with the destiny mini graph in TikZ (wide graphs split into rows); customizable with
  `<game>/templates/player.tex.j2`. In `_all-players.pdf` every sheet starts on a front page with
  page 1, for duplex printing. Missing glyphs are reported; CI compiles the example sheets.

### Removed

- The `import` command, which only said "not implemented": there are no taraxaplan saves to
  convert.

## phase-4 - 2026-11-27

### Added

- "From here on" in the graph: mark actions or decision options as happened (✓ in the details
  panel); what they needed and everything earlier in time is marked as past, impossible actions are
  greyed out, and with a character selected the bar lists what still awaits them.
- Map of the places (`map.toml`, **Mapa** tab): a floor plan with walls drawn along the grid lines
  and corridor tiles, rooms as draggable, resizable tiles; saved by `serve`, downloadable from the
  static site. Floor plans can be saved as presets (`map-presets/<id>.toml`) and loaded again. The drawing is
  kept in the browser until saved, and maps or presets can be loaded from a file.
- Viewer tabs: Places, Characters, Players (players × segments grid), Items & info, Segments and
  Problems tables next to the graph, sortable and filterable; rows link back into the graph.
- Hero cycles: `steps` in game.toml, `cycles.toml`, `cycle` + `step` on actions. A cycle is one
  hero's journey placed on the world timeline; several can overlap.
- Lives and reincarnation: `players.toml`, `played_by`, `enters`, `after`, `dies` (world segment
  or step of the hero's cycle), `outside_cycle` and `[[person.phase]]` (by segment or step) on
  people. `check` warns about acting outside a life, overlapping or missing characters of a player,
  heroes who do not die in their cycle and players who are never a hero; sheets show the life and a
  Part III with phases.
- Timeline layout for games with cycles: world segments as columns, cycles in lanes below,
  collapsible to a story-circle icon or opened as step columns or a story circle; merged lines with
  stubs between cycles and the world. Players tab as a timeline, new Cycles tab.
- `examples/evzentura`: transcript of the Evžentura design notes (five floors, characters and the interactions the notes describe); warnings mark what is still to be designed.
- Segments (`segments.toml`, `segment = "…"` on actions): acts, levels or loosely connected side
  plots. Each segment gets its own band and colored area in the graph, a filter in the sidebar
  that zooms to it, and dashed arrows where the plot crosses between segments.
- `larpidarium serve`: the graph on http://localhost with editing in the browser (actions,
  decisions, items, info, segments, saving the layout) and live reload. Edits keep comments in the
  TOML files.
- Character sheets: `build` writes `dist/players/<id>.html` per player. Part I from the person file,
  Part II "destiny" computed from the graph: timeline with sources ("you carry it", "you get it
  earlier", "you will receive or learn it") and a mini graph where other characters' nodes are
  anonymous. Template overridable per game via `templates/player.html.j2`. Linked from the graph
  sidebar (📄).
- `examples/flawed-abbey` (planted warnings) and `examples/broken-abbey` (planted error).
- Copywriter agents `copywriter-plot` and `copywriter-voice`, and the `/writers-room` command.
- Game logic level 3: `check` simulates every playthrough (all decision combinations, competing
  used-up items), prints reachable endings with an example route, and reports unreachable endings,
  stuck playthroughs, actions that never happen and options never chosen.
- Levels 4–5: warnings for players without actions, without own decisions, or with missing
  `backstory` / `whereabouts` / `goals`.
- Format: `uses` (item is used up), `brief` (text for players), `[[person.relation]]`,
  `sheet.whereabouts` / `sheet.appearance`.
- Browser: "Game health" panel with findings and reachable endings; "Uses up" lines on nodes;
  player and organizer text in the details panel.
- Example game: Marta's letter decision (show or burn), Hugo's verdict, third ending.
- `larpidarium build DIR [--out dist] [--open]`: static site with the action graph. Works offline
  (also as `file://`). Viewer adapted from taraxaplan: pan, zoom, drag nodes, bend lines,
  highlight a person's or item's storyline, details panel, Czech/English labels, light/dark mode.
- "Save layout.toml" in the browser; `build` uses saved positions and bends.
- `larp-graph`: edges derived from shared items, left-to-right layered layout.
- `larpidarium check DIR`: parses a game folder and reports errors and warnings with file, line,
  code snippet and fix hints (unknown references with "did you mean", duplicate ids, plot holes,
  loops, invalid colors).
- Game model in `larp-model`: actions, decisions, people, rooms, items, info, categories.
- Example game `examples/lost-abbey` (Czech).
- Workspace skeleton with five crates, CLI command stubs and `larp_model::Id`.
- Quality tooling: rustfmt, taplo, typos, clippy pedantic, cargo-deny, nextest, llvm-cov,
  machete, cargo-mutants; `justfile`, git hooks, GitHub Actions, Dependabot.
- Claude Code setup: `CLAUDE.md`, permissions, format hook, test-writer / reviewer / docs-keeper agents.
- Documentation: architecture, format draft, workflow guide, ADRs 0001–0005.
