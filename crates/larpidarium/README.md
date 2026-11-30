# larpidarium (binary)

The command-line program. It is the only crate besides `larp-pdf` that does I/O: it reads the
game folder, calls the pure crates, and writes `dist/`.

| Command                  | Does                                                    | Phase |
| ------------------------ | ------------------------------------------------------- | ----- |
| `larpidarium new [DIR]`  | Create a game folder, asking for title, language, kind, parts, organizers (`--yes`); an Evžentura's parts are floors written as locked places in `rooms.toml` | ✅ |
| `larpidarium check DIR`  | Validate a game folder and print errors                 | ✅    |
| `larpidarium schema DIR` | Editor autocomplete: JSON Schemas + `.taplo.toml` in the game | ✅    |
| `larpidarium build DIR`  | Write the static site to `dist/` (`--open`, `--out`)    | ✅    |
| `larpidarium serve DIR`  | Edit in the browser, live reload (`--port`, `--open`)   | ✅    |
| `larpidarium pdf DIR`    | Player and organizer sheets as PDF via tectonic (`--out`, `--tex-only`) | ✅ |

## `build`: the static site

Writes into `dist/` (or `--out`):

- `index.html`: the graph viewer, with its tabs;
- `guide.html`: the user guide (Czech), linked as Návod/Guide in the menu;
- `print.html`: everything printable (sheets, profiles, packing list, handouts, newspaper);
- `players/<id>.html`: a character sheet per player character;
- `organizers/<id>.html`: an organizer sheet per organizer, NPC, room and faction;
- `profiles/<id>.html`: a profile per character, for organizers, with spoilers: goals, secrets,
  relationships both ways, sheet sections and a timeline of their life, phases and actions
  (what they find out, are told, get and use up at each);
- `packing.html` and `handouts.html`: the packing list and the handout cards.
- `newspaper.html`: every issue of the in-game newspaper, when the game has `newspaper/`, with the
  pictures it uses copied into `images/`.

`serve` shows the same pages, rendered from the files on every request. Every page has the same
menu at the top (Graph · Writing · Print · Guide, hidden when printing); Writing shows only under `serve`.

## `schema`: autocomplete in the editor

```sh
larpidarium schema my-game      # writes my-game/.schemas/*.schema.json and my-game/.taplo.toml
```

Open the game folder in VS Code with the **Even Better TOML** extension (or any editor using the
Taplo language server): keys are suggested with descriptions, and wrong keys or values (an unknown
`role`, a typo in a field name, a color that is not `#rrggbb`) are underlined while you type. An
existing `.taplo.toml` that larpidarium did not write is left alone; the command prints the rules to
add. Run it again after updating larpidarium. The schemas describe the structure; references between
files (does this person exist?) are still checked by `check`.

## `pdf`: printed sheets

```sh
larpidarium pdf examples/lost-abbey                 # dist/pdf/<id>.pdf + _all-players.pdf
larpidarium pdf examples/lost-abbey --tex-only      # only the .tex files, no tectonic needed
```

After a successful run the output folder also holds `.game-version`: which game, in which version,
the files were made from (the print page uses it to mark outdated files).

Writes a LaTeX document per player character and `_all-players` with every sheet, and the same
for organizer sheets (organizers, non-player characters, rooms and factions) in `organizers/` and
`_all-organizers` (every sheet in one document, each starting on an odd page for duplex printing),
plus `_packing` (the packing list) when the game has items and `_handouts` (cards to cut out) when
something has a `handout`, and `_newspaper` (every issue, the CTAN `newspaper` package) when
the game has a newspaper, then compiles them with [tectonic](https://tectonic-typesetting.github.io).
The first run downloads the LaTeX packages it needs, later runs work offline. Without tectonic the
command stops with an install hint; the `.tex` files are already written.

The sheet has the same parts as the HTML one: who you are, destiny (with the mini graph drawn in
TikZ) and how you change. To restyle, copy a template from `crates/larp-render/templates/` into
`<game>/templates/`: `tex/player.tex.j2` → `player.tex.j2`, `tex/organizer.tex.j2` →
`organizer.tex.j2`, `packing.tex.j2`, `handouts.tex.j2`, `newspaper.tex.j2`, and likewise
`player.html.j2`, `organizer.html.j2`, `profile.html.j2`, `packing.html.j2`, `handouts.html.j2`
and `newspaper.html.j2` for the web pages. All game
text is escaped for you.

## `serve`: editing in the browser

```sh
larpidarium serve examples/lost-abbey --open     # http://localhost:7878
```

The same graph page as `build`, plus an **Editing** panel: new actions, decisions, items, info,
segments, people (**+ Person**; ✎ next to a person edits or deletes it, with goals, secrets and
every `[person.sheet]` section, read from `GET /api/person/<id>`; Esc closes the form) and places (**+ Place**,
✎ in the Places tab; a place can be part of another and locked), links (drag the dot on an action or a decision option onto another node: a plain connection,
`link = true`, which the source gives and the target needs, `POST /api/link`, shown on cards as
Když/Tak; onto a decision, every option needs it;
click a line to make it enter from the top or the left, kept with the layout, or delete just that
line, also with the Delete key; an option dragged onto its own decision gets `back = true`, a loop
back to it), **↶ Undo** / Ctrl+Z (the last layout change, else the last change of the files,
`POST /api/undo`; **+ Cyklus** and the Cykly tab write cycles and their kinds to `cycles.toml`
(`POST /api/cycle`, `/api/cycle-kind`, with `/delete`); a link dropped into a step of an opened cycle makes a new action there, and one dropped on a
cycle's frame makes it start the cycle (`POST /api/cycle/needs`); **↦ Jen šipka** in a line's
menu makes its info a plain connection (`POST /api/link/arrow`); the 📍 picker in a node's details sets its
place (`POST /api/link` with `key = "room"`); it remembers the last 300 file writes while `serve` runs, a link's writes undone
together, and refuses when a file changed since; ADR 0016), and **Edit** / **Delete**
in the details of every node. Each save writes the TOML file
(comments and formatting of untouched lines are kept), checks the game again and reloads the page
with the number of errors and warnings. Changes made in a text editor appear in the browser
within two seconds.

- Listens on 127.0.0.1 only. Writes need an `X-Larpidarium` header and a `localhost` Host, so other
  web pages cannot change your files.
- A game with errors is still shown, with the errors in "Game health", so you can fix it step by
  step. Only an unreadable `game.toml` shows a plain list of problems.
- "Save layout into the game" merges the nodes you moved into `layout.toml`; the rest keep the
  automatic layout.
- "Save map" in the **Mapa** tab writes `map.toml` as a whole: hand-written comments in that file
  are not kept. "Save floor plan as preset" writes `map-presets/<name>.toml`. In the static site
  both buttons download the file instead.
- Character sheets need a game without errors; while there are errors they show a message.
- Other web pages can neither change nor read your game while `serve` runs.
- People, rooms and categories are still edited in the TOML files. Ids cannot be renamed in the
  browser.

The page from `build` stays read-only: nothing on game day can change the game by accident.

### Newspaper editor

Under `serve`, `newspaper.html` has **✎ Edit** on every issue and **+ New issue**: a form for the
masthead and the articles (add, remove, reorder, picture and caption) that writes
`newspaper/<id>.toml`, and uploads PNG or JPEG pictures into the game's `images/`.

### Print page

`http://localhost:7878/print.html` lists every printable page and has a **Create PDFs** button
(optionally only the `.tex` files). It runs what `larpidarium pdf` runs, into
`dist/pdf/<game folder name>-<short hash of its path>` of the folder `serve` was started from
(printed at startup; the `pdf` command keeps `dist/pdf` unless `--out`), and links each file. Files made earlier for this game stay listed with when they were made
(`GET /api/pdfs`); each is marked outdated when a file it is made from changed since the run
(compared with `.game-sources.json`, what the files held then): a sheet depends on its own file,
files naming its id then or now, files its own file names, `game.toml`, `segments.toml`,
`rooms.toml` and other shared files and LaTeX templates; a `_…` document on any file;
`layout.toml` never. A file left over from an earlier run is outdated too. See ADR 0015. While it compiles,
editing goes on; a second click waits for the first.

### Writing page

`http://localhost:7878/writing` (✍ in the Editing panel) is for writing with AI writers. Pick a
writer (plot, voice, puzzles and hints, NPCs and organizers, handouts and props, journalist) or a critic
(balance and agency; lore when the world canon is there and `claude` is used, see below), say what to do, **copy the prompt** into
any AI chat (claude.ai or another) and **paste the answer** back. The answer becomes a draft in
`drafts/<topic>/`. The page shows:

- the open ideas (drafts not applied yet) and the applied and rejected ones;
- for a draft: the diff of every file against the game, errors and warnings with the draft applied,
  and the conversation; continue it with the same or another writer;
- **Apply** copies the draft into the game. It is refused when the game would have errors or when
  a game file changed since the draft was written; new warnings need a second click.

Writers are defined in `crates/larpidarium/writers/`; a game can add or replace them in its own
`writers/` folder (see `docs/format.md`).

**Asking directly.** At startup `serve` looks for a way to ask Claude itself and prints which one
it found; the page then shows **Ask** with a choice of model (Sonnet 5.5 by default, or Opus 5.5):

1. the `claude` command (Claude Code) on `PATH`, with your Claude Code login (`ANTHROPIC_API_KEY`
   is not passed to it). It gets the prompt on standard input and no tools, except reading
   `world/` (the world canon) when there is one: every writer may look things up there, and is
   told never to copy canon passages or reveal canon secrets. If the canon is private and the
   game folder is tracked in a public repository, check the diff before **Apply**. It runs in the canon folder (or an empty one when there is
   none) with only your user settings, and is stopped after 10 minutes;
2. otherwise `ANTHROPIC_API_KEY`: the Claude API with your own key (billed to that key);
3. otherwise copy and paste only.

**Rounds.** Under *Kolo* (*Round*) add more writers and critics and how many times over (1–3,
at most 12 turns); after the first
writer they take turns on the same draft, each seeing the turns before. **Ask** runs the round
with a Stop button between turns; with copy and paste the page sets up the next writer for you.
Apply stays manual.

`LARPIDARIUM_AI=claude|api|none` picks one explicitly. An answer that cannot be saved (a bad file
path, files from a critic) comes back into the paste box so you can fix it by hand. A draft is
stale when a game file changed after the writer saw it; asking again (or pasting a new answer)
with the current game clears that.

