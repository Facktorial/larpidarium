# larpidarium

Write your LARP as a folder of TOML files. larpidarium checks it, draws the plot as an interactive
graph in the browser, and prints character sheets for players and schedules for organizers as
HTML and LaTeX PDFs. Czech and English.

> **Status:** `check`, `build`, `serve` (editing in the browser), `pdf` (player and organizer
> sheets) and `schema` (editor autocomplete) work; `import` is not implemented yet. See the roadmap.

## Try it

```sh
cargo run -- serve examples/lost-abbey --open   # graph in your browser, editable
cargo run -- build examples/lost-abbey --open   # read-only static site in dist/
cargo run -- check examples/lost-abbey          # just validate
cargo run -- check examples/flawed-abbey        # a game full of planted problems
```

Character sheets land in `dist/players/`; open them from the 📄 icons in the graph sidebar.
See [`examples/README.md`](examples/README.md) for what is planted where.
Recipes for every part (serve, AI writers, world canon, PDFs, templates, newspaper):
[`docs/usage.md`](docs/usage.md).

```text
✔ Ztracené opatství: 8 actions (3 decisions), 4 people, 3 rooms, 3 items, 9 info · 0 warning(s)
```

Now break something, for example change `"rusty-key"` to `"rusty-kee"` in
`examples/lost-abbey/actions/crypt-door.toml`, and run it again to see the error report.

## How it works

```mermaid
flowchart LR
    T["game folder<br/>*.toml"] --> P[parse] --> V[validate] --> M[(GameModel)]
    V -- errors --> E["file:line + hint"]
    M --> G["graph page<br/>(taraxaplan renderer)"]
    M --> H[sheets · HTML]
    M --> L["sheets · PDF<br/>(LaTeX, tectonic)"]
```

The plot is a graph of **actions**. Each action *needs* some items and *gives* others; when one
action gives what another needs, they are connected. **Decisions** are actions with options.
**People** and **rooms** own actions. Details: [`docs/format.md`](docs/format.md).

## Planned usage

```sh
larpidarium check  my-game/          # validate, show errors with file and line   (works)
larpidarium serve  my-game/          # edit in the browser, live reload           (works)
larpidarium build  my-game/ --open   # static site in dist/, works offline        (works)
larpidarium pdf    my-game/          # player and organizer PDFs, packing list  (works)
larpidarium schema my-game/          # JSON Schemas for editor autocomplete     (works)
larpidarium import plan.json         # convert a taraxaplan save to TOML
```

## Development

```sh
./scripts/install-tools.sh   # once: just, taplo, typos, cargo-deny, nextest, llvm-cov, machete, mutants
just setup                   # once per clone: enable git hooks
just                         # list all recipes
just ci                      # run everything CI runs
```

More in [`CONTRIBUTING.md`](CONTRIBUTING.md). AI agents follow [`CLAUDE.md`](CLAUDE.md); how the
AI-assisted workflow works is in [`docs/workflow.md`](docs/workflow.md).

## Roadmap

| Phase | Content                                                                          |
| ----- | -------------------------------------------------------------------------------- |
| 0 ✅  | Skeleton, checkers, CI, AI agent setup, docs                                     |
| 1 ✅  | TOML format, segments, logic levels 1–2, example games, `serve` + browser editing, JSON Schema |
| 2 🚧  | Graph: item edges ✅, auto layout ✅, viewer ✅, `build` ✅, summary tabs ✅, hero cycles + timeline ✅, map of the places ✅, "from here on" ✅, `import` |
| 3 ✅  | Game logic: playthroughs, endings, people, lives, "Game health" panel, load per organizer and room ([spec](docs/game-logic.md)) |
| 4 ✅  | Character sheets in HTML: Part I who you are, Part II destiny from the graph, Part III how you change ([spec](docs/sheets.md)) |
| 5 ✅  | PDF: LaTeX player sheets, TikZ destiny graph, `pdf` command with tectonic, CI compiles the examples |
| 6 🚧  | Organizer sheets ✅, mutation-testing cleanup ✅, release workflow ✅ ([docs/releasing.md](docs/releasing.md)), first release |
| 7 ✅  | Writing support: writing status ✅, shared text blocks and facts ✅, factions ✅, relationships graph ✅, who knows what (spoiler check) ✅, inventory and handouts ✅, character profiles with timeline ✅, balance report ✅, counters ✅ |
| 8 ✅  | Writers' chat in `serve`, on its own page: specialized writers (plot, voice, puzzles and hints, NPCs and organizers, handouts and props) and critics (balance and agency, lore) write only into drafts with a diff and an apply button; unapplied drafts stay as a list of ideas; writers and critics can take turns in rounds; works through Claude Code, an API key, or copy and paste |
| 9 ✅  | Game kinds: one tool for an adventure (adventura), an Evžentura and a LARP, with a preset per kind. Evžentura preset: an organizer plays several characters, each on a different level; every NPC stands for a place; a hint giver outside the game (usually an organizer's character, but it can be a prop, such as a phone); a place that stays open for the whole game across levels (like the Krb) |
| 10 ✅ | Newspaper generator: in-game newspapers (HTML and PDF) from the game's events, info and handouts |
| 11 ✅ | Site pages with one menu: the graph with its tabs, the writing page, and a print page that lists every printable and makes the PDFs |

## License

[WTFPL](LICENSE). The graph renderer in `web/` is adapted from
[taraxaplan](https://github.com/Karlord19/taraxaplan) by Karlord19 under the MIT license, which
is kept in `web/LICENSE-taraxaplan`.
