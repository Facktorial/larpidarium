# How to use larpidarium

Practical recipes for every part of the tool, in one place. The details are in the linked
pages: commands in [`crates/larpidarium/README.md`](../crates/larpidarium/README.md), the file
format in [`format.md`](format.md), working with AI agents in [`workflow.md`](workflow.md).

All commands below are run from the repository root. `cargo run -p larpidarium --` is the same as
an installed `larpidarium`; `cargo install --path crates/larpidarium` installs it.

## Try things on a copy

The examples are test fixtures. To play with one without changing tracked files, copy it into
`target/` (ignored by git) and work there:

```sh
rm -rf target/abbey && cp -r examples/lost-abbey target/abbey
cargo run -p larpidarium -- serve target/abbey --open
```

Examples: `lost-abbey` (a small LARP, warning-free), `evzentura` (kind Evžentura, organizers play
characters on floors, which are locked places), `Evzentura_29_11` (the Evžentura of 29 November, made only from its notes
`EVŽENTURA_29_11.md`; its warnings are what the notes leave open), `current_evzentura` (the current Evžentura, following the author's Google document), `guide` (the interactive guide, written as a game), `kolobeh` (hero cycles and lives), `flawed-abbey` and `broken-abbey`
(planted warnings and errors).

## Start a new game

A game is a folder; only `game.toml` is required. Games live in `examples/` of this repository
(tracked by git: they become public when pushed). The `new` command asks the questions one by one and creates it; Enter
takes the answer in brackets. In this repository `cargo larpidarium` runs the program without
installing it (an alias in `.cargo/config.toml`):

```sh
cargo larpidarium new
```

```text
New game. Enter takes the answer in [brackets].

Name of the game [Moje hra]: Evžentura 2027
Folder to create it in [examples/evzentura-2027]:
Language of the game (cs, en) [cs]:
Kind of game [larp]: evzentura
How many floors (places Patro 1, Patro 2, …, each locked; 0 = none) [5]: 3
Organizers, separated by commas (empty = none): Evžen, Klátra
✔ created examples/evzentura-2027
Set up autocomplete for VS Code (Even Better TOML)? (Y/n):
Open it in the browser now (larpidarium serve)? (Y/n):
```

It writes `game.toml`, `segments.toml` (the parts) and `people/org-<name>.toml` for each
organizer. A folder on the command line (`cargo larpidarium new examples/x`) skips that question;
flags answer others in advance (`--title`, `--language`, `--kind`, `--segments`,
`--organizers`); `--yes` takes the defaults for the rest without asking (including the
autocomplete files, but not opening the browser). It refuses a folder that already has any of
the files it would write.

By hand, the same is:

```sh
mkdir -p examples/moje-hra
cat > examples/moje-hra/game.toml <<'TOML'
[game]
title = "Moje hra"
language = "cs"        # cs | en
# kind = "evzentura"   # larp (default) | evzentura | adventura
TOML
cargo larpidarium schema examples/moje-hra        # editor autocomplete (once)
cargo larpidarium serve examples/moje-hra --open  # http://localhost:7878
```

Then build the story in the browser: **+ Postava** for people (each is a file `people/<id>.toml`),
**+ Segment** for acts, **+ Předmět / info** for items and
information, **+ Akce** / **+ Rozhodnutí** for what happens; **Psaní** for AI writers, **Tisk** for
sheets, the newspaper and PDFs. To continue another day, run the same `serve` command again:
everything is in the folder's TOML files. Commit the folder to git if you want history.

## Check a game

```sh
cargo run -p larpidarium -- check my-game
```

Errors and warnings with file and line, playthroughs to each ending, the load per person and
writing progress. Errors stop `build` and `pdf`; warnings do not.

## Autocomplete in the editor

```sh
cargo run -p larpidarium -- schema my-game
```

Open the game folder in VS Code with **Even Better TOML**: keys are suggested and wrong values
underlined while you type. Run it again after updating larpidarium.

## Edit in the browser: `serve`

```sh
cargo run -p larpidarium -- serve my-game --open        # http://localhost:7878
cargo run -p larpidarium -- serve my-game --port 7999   # another port
```

| Page | What for |
| ---- | -------- |
| `http://localhost:7878/` | Graph, details, Editing panel, tabs (People, Inventory, Map, Balance, …) |
| `http://localhost:7878/writing` | AI writers and critics, drafts, Apply (✍ in the Editing panel) |
| `/players/<id>.html`, `/organizers/<id>.html`, `/profiles/<id>.html` | Sheets and profiles |
| `/packing.html`, `/handouts.html` | Packing list, handout cards (📦 and 🗒 in Inventory) |
| `/newspaper.html` | All newspaper issues (📰 in Inventory) |
| `/print.html` | Everything printable, and **Create PDFs** |
| `/guide.html` | The text guide (Czech), also at https://facktorial.github.io/larpidarium/about/; the interactive guide is the game `examples/guide`, at https://facktorial.github.io/larpidarium/guide/ |

The menu at the top of every page (Graph · Writing · Print · Guide, or Graf · Psaní · Tisk · Návod in a Czech game) switches between the graph, the writing
page and the print page. Changes in a text editor show in the browser within two seconds. Only 127.0.0.1 listens; stop
it with Ctrl+C (or `fuser -k 7878/tcp` when it runs in the background).

## Write with AI writers: `/writing`

1. Open `http://localhost:7878/writing`, pick a writer (plot, voice, puzzles and hints, NPCs and
   organizers, handouts and props, journalist) or a critic, and say what you want.
2. Without an AI backend: **copy the prompt** into any AI chat, **paste the answer** back.
   With one: press **Ask** (Sonnet 5.5 by default, or Opus 5.5).
3. The answer is a draft in `my-game/drafts/<topic>/`: read the diff and the check result, continue
   the conversation, then **Apply** (or **Reject**).
4. **Rounds** (*Kolo*): add more writers and critics; they take turns on the same draft
   (up to 3 times over, at most 12 turns). Stop works between turns.

Which backend `serve` uses is printed at startup:

| Backend | How to get it | Reads the world canon |
| ------- | ------------- | --------------------- |
| `claude` | Claude Code on `PATH`, logged in | yes |
| `api` | `ANTHROPIC_API_KEY` set (billed to that key) | no |
| `none` | neither: copy and paste | no |

Force one with `LARPIDARIUM_AI`:

```sh
LARPIDARIUM_AI=claude cargo run -p larpidarium -- serve my-game
LARPIDARIUM_AI=none   cargo run -p larpidarium -- serve my-game
```

Add your own writers or replace built-in ones in `my-game/writers/<id>.md` (see `format.md`).

## Write with the world canon

The Karlopolis canon is a **private** repo. Clone it as `world/` in the repository root (it is
ignored by git):

```sh
gh repo clone Facktorial/karlopolis-svet world
LARPIDARIUM_AI=claude cargo run -p larpidarium -- serve my-game
```

`serve` finds a `world/` folder with a `README.md` in the game folder or any folder above it.
With the `claude` backend, every writer may read it and the **lore** critic appears. Writers
are told not to copy canon passages or reveal its secrets, but check the diff before **Apply**
when the game is tracked in this public repo.

The keeper Actions in the private repos (karlopolis-svet, current-evzentura) need a Claude token.
Set it in both at once, in a normal terminal (it opens a browser to log in):

```sh
scripts/set-claude-token.sh
```

In Claude Code, the `lore-keeper` agent checks texts against the canon and files questions for
the author as issues in the private repo:

```text
Use lore-keeper to check examples/my-game against the canon.
```

## Write with Claude Code agents

```text
/writers-room examples/lost-abbey give Novicka Marta a stronger secret
Use copywriter-voice to write a newspaper issue for examples/lost-abbey into drafts/.
```

The copywriters write only into `drafts/`; the main session applies them to the game and runs
`check`. Details in [`workflow.md`](workflow.md).

## Publish a read-only site: `build`

```sh
cargo run -p larpidarium -- build my-game --open        # into dist/
cargo run -p larpidarium -- build my-game --out site/   # elsewhere
```

The same pages as `serve`, without editing; works offline, safe for game day.

## Print: `pdf` or the print page

Under `serve`, open **Tisk / Print** in the top menu and press **Create PDFs** (tick *only .tex* when
tectonic is not installed). The files land in `dist/pdf/<game folder>-<hash>` of the folder `serve`
was started from (each game its own; the `pdf` command below writes `dist/pdf`) and are linked on the page, also after a reload: the page says
when they were made and marks ⚠ each file whose sources changed since (a character's sheet: their
file, files that name them, the shared ones such as `game.toml`; a document with everything: any
file). Then press **Create again**. From the command line:

```sh
cargo run -p larpidarium -- pdf my-game                 # into dist/pdf/
cargo run -p larpidarium -- pdf my-game --tex-only      # only the .tex files
```

Needs [tectonic](https://tectonic-typesetting.github.io) (`cargo install tectonic`); the first run
downloads LaTeX packages. You get:

| File | What |
| ---- | ---- |
| `<player>.pdf`, `_all-players.pdf` | Player sheets |
| `organizers/<id>.pdf`, `_all-organizers.pdf` | Organizer, NPC, room and faction sheets (duplex-ready) |
| `_packing.pdf`, `_handouts.pdf` | Packing list, cards to cut out |
| `_newspaper.pdf` | Every newspaper issue |

## Change how a page looks

Copy a template from `crates/larp-render/templates/html/` or `tex/` into `my-game/templates/`
with the same file name and edit it: `player`, `organizer`, `profile`, `packing`, `handouts`,
`newspaper` (`.html.j2` and `.tex.j2`). All game text is escaped for you.

## Newspaper

Write issues in `my-game/newspaper/<id>.toml` (format in [`format.md`](format.md#newspaper-newspaper)),
or ask the **journalist** writer on `/writing`. An issue without `segment` is handed out before the
game; with one, at the start of that segment. One article has `lead = true` (the big headline);
`kind = "rumor"` and `kind = "ad"` print as boxes. The printed masthead uses a blackletter font
without Czech accents: write the title in ASCII (a colon after `s` gives a round s, as in
`"Hlas: Podhradi"`).

**Change texts and add pictures in the browser:** under `serve`, open the newspaper page (Tisk →
Noviny, or 📰 in the Inventory tab) and press **✎ Upravit** on an issue, or **+ Nové vydání** for
a new one. Each article has a picture field with **Nahrát…** (upload a PNG or JPEG into the game's
`images/` folder) and a caption. Save writes `newspaper/<id>.toml`; the page reloads.

## Kinds of games

`kind` in `game.toml`: `larp` (default), `evzentura` or `adventura`. It changes the viewer's words
(stations), the checks and the writers' hints. An Evžentura's floors are places in `rooms.toml`,
each locked by what players get below (`opened_by = "patro-2-odemceno"`); segments stay units of
the story. Give each character `played_by = "<organizer>"` and `room = "<floor>"` (or
`segment = "all"`), and the hint giver `hints = true`. See [`format.md`](format.md#casting).

The **Přechody** tab lists locked places (in any kind of game) with what opens them and which
actions give that key. In an Evžentura whose floors are locked places, and in an Evžentura or
adventure with several segments, it shows per floor (station) how players move on: the way in, the
way on and the steps to it; the graph has a band per floor.
The way in is what the most actions of the floor need from lower floors (`patro-2-odemceno`,
a key…; on a tie, a thing an action gives beats a `starting` one); the way on is the action that gives a higher floor's way in, or an ending; then the
actions on the floor that lead to it. Nothing extra goes into the TOML: give the unlocking item or
info from the last action of a floor and `needs` it on the next. ⚠ marks a floor nothing leads out
of and a way in that only `starting = true` gives.

## Develop larpidarium

```sh
./scripts/install-tools.sh   # once: just, taplo, typos, cargo-deny, nextest, …
just setup                   # once per clone: git hooks
just check                   # fast: fmt, typos, clippy, tests
just ci                      # everything CI runs
INSTA_UPDATE=always cargo nextest run -p larp-render       # accept changed snapshots
UPDATE_SCHEMAS=1 cargo nextest run -p larpidarium schema   # regenerate schemas/
```
