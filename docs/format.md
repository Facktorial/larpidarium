# Game format (draft)

> `larpidarium check` implements this format. Keys may still change before version 1.0.
> A complete example: [`examples/lost-abbey/`](../examples/lost-abbey/).

A game is a folder. File names equal ids. Ids are lowercase ASCII, digits and single hyphens
(`abbey-gate`, `brother-anselm`). Names, titles and texts can be any language.

```text
my-game/
├── game.toml
├── actions/        one file per action or decision
├── people/         one file per person (character or organizer)
├── items.toml      items and their categories
├── rooms.toml
├── info.toml       pieces of information (rumors, secrets) that work like items
├── blocks.toml     optional: shared texts and facts, used as [[id]] in any text
├── factions.toml   optional: groups of people (families, gangs, guilds)
├── counters.toml   optional: numbers actions change and check (suspicion, money, the hour)
├── rules.toml      optional: game rules and mechanics for organizers (the Pravidla tab)
├── segments.toml   optional: acts, levels or side plots
├── players.toml    optional: real participants, when they play several characters in turn
├── cycles.toml     optional: hero cycles placed on the world timeline
├── map.toml        optional: floor plan and room tiles, written by the browser's map view
├── map-presets/    optional: saved floor plans, <id>.toml
├── newspaper/      optional: in-game newspaper issues, <id>.toml
├── images/         optional: pictures for the newspaper (.png, .jpg)
├── layout.toml     optional, written by "Save layout" in the browser ([node.<id>] x/y, [knees], [sides]: "a.0>b" = "top")
└── templates/      optional: your own page templates (player, organizer, profile, packing,
                    handouts, newspaper; .html.j2 and .tex.j2), see crates/larpidarium/README.md

All files can also be edited from the browser with `larpidarium serve` (see below). Hidden files
(`.taplo.toml`, `.schemas/`) are ignored; `larpidarium schema` writes them for editor autocomplete.
```

## game.toml

```toml
[game]
title    = "Ztracené opatství"
language = "cs"            # "cs" or "en": labels on sheets and pages
kind     = "larp"          # optional: "larp" (default), "evzentura" or "adventura"
```

`kind` says what sort of game this is:

- **larp**: player characters with sheets; everything below applies.
- **evzentura**: participants move through floors (segments) and meet characters, each standing
  for a place; organizers play several characters, one per floor (see *Casting* below). The viewer
  calls segments *Patra* (floors); `check` warns about a character without a floor or without an
  organizer who plays it.
- **adventura**: a team goes through stations (segments) solving puzzles. The viewer calls segments
  *Stanoviště* (stations); player characters need no `backstory`, `whereabouts` or `goals`.

The AI writers on the writing page are told the rules of the kind. These rules are built into
larpidarium (`crates/larpidarium/writers/_kind-*.md`); a game's own `writers/` folder cannot
replace them.

## Actions and decisions

- `needs`: must be present; **stays** afterwards (reading a letter).
- `uses`: must be present; **is gone** afterwards (burning a letter). Only items can be used up.
- `gives`: appears afterwards.
- `text` is for organizers, `brief` is what players read in their destiny.
- `room` (actions and decisions) is where it happens, `segment` when: the two are independent.
  The node shows 📍 and the place; the place's organizer sheet and the Místa tab list it, a
  locked place's key applies to it, and in a game shown by floors it decides the floor.

```toml
# actions/search-gate.toml
[action]
title  = "Prohledat bránu"
owners = ["brother-anselm"]       # people or rooms
room   = "gate"                   # optional: the place where it happens (rooms.toml)
needs  = []
gives  = ["rusty-key"]
text   = """
Prší. Brána je zamčená řetězem.
"""
brief  = "U brány se dá najít něco zajímavého."
```

```toml
# actions/crypt-door.toml
[decision]
title  = "Otevřít kryptu?"
owners = ["crypt"]

[[decision.option]]
label = "Otevřít"
needs = ["rusty-key"]
gives = ["abbot-bones"]

[[decision.option]]
label = "Spálit klíč v kovárně"
uses  = ["rusty-key"]          # the key is gone afterwards
gives = ["rumor-ghost"]
```

A decision is taken once, choosing one option, unless it has `repeatable = true`: then it may be
made again, with another option or with the same one when that changes something (the check
simulates it so). `back = true` on an option says that after it the same decision comes again
("Pokračovat?" → the decision once more): the graph draws a loop from that option over the node
into its top. After an option without `back` the decision is closed (unless `repeatable`), and a
decision whose every option has `back` gets a warning, since it never ends. Dragging an option's dot onto its own
decision sets it; deleting the loop removes it. An option may also need what another option of
the same decision gives; that is drawn as a loop too. Repeats are never required: the check counts a state
with only repeats left as a possible end. Many repeatable decisions changing counters can reach
the simulation's limit of states, after which some warnings are not given.

Both `[action]` and `[decision]` may have `segment = "<segment id>"` (see below).

## Segments

Segments split a game into parts: the acts of an evening, the levels of an adventure, or side
plots that barely touch the rest. They change nothing in the logic; they organize the graph:
every segment is laid out in its own horizontal band (in the order of `segments.toml`), drawn as
a colored area, and arrows that cross from one segment to another are dashed. Actions without a
segment form the last band.

```toml
# segments.toml
[[segment]]
id    = "arrival"
name  = "I. Příjezd"
color = "#5b8def"                # optional, #rrggbb
text  = "Večer prvního dne."     # optional, for organizers
group = "Cyklus 1"               # optional: segments with the same group belong together
```

Segments are units of the story (acts, cycles), not places: floors of a building, a sacristy in a
chapel or stations are places in `rooms.toml` (see Places).

```toml
# actions/read-letter.toml
[action]
segment = "arrival"
title   = "Přečíst dopis"
```

Segment ids share the id space with everything else: a segment cannot be called `crypt` if a room
already is.

## Editing in the browser

`larpidarium serve <game folder>` opens the graph with an editing panel. Each save rewrites only
the affected file (an action file, `people/<id>.toml`, `items.toml`, `info.toml`, `segments.toml`,
`rooms.toml` or `layout.toml`), keeping comments in front of keys and after values.

**+ Postava** (✎ next to a person in the legend) edits `name`, `role`, `color`, `played_by`,
`segment` (or `"all"`), `room`, `hints`, `goals`, `secrets` and the `[person.sheet]` sections
(backstory, whereabouts, appearance and any other; a text with line breaks is written as `"""`).
The rest of a person (relations, factions, phases) is written in the file and kept on every save. Deleting a person removes the file; what still refers to it shows up in the check.

**+ Místo** (✎ next to a place in the Místa tab) edits a place in `rooms.toml`: name, color,
the place it is part of (`parent`), what unlocks it (`opened_by`) and notes. Deleting a place is
refused while an action, item, info, person or subplace uses it; `[[links]]` to it show up in the
check. Categories are edited in the files.

## Drafts and writers (`drafts/`, `writers/`)

Two folders in the game folder are not part of the game; the game loader never reads them:

- `drafts/<topic>/` holds what the writers propose on the writing page of `serve`
  (`http://localhost:7878/writing`): `draft.toml` (`title`, `writer`, `status = "idea" | "applied" |
  "rejected"`, optional `remove = ["actions/old.toml"]`), `files/` with the proposed game files at
  their game paths, `base/` with the game files as the writer last saw them, and
  `chat.md` with the conversation. Drafts that are not applied are the list of ideas; `check` prints
  how many are open. Add `drafts/` to `.gitignore` if the game is in git and the drafts should stay
  private.
- `writers/<id>.md` adds a writer, or replaces a built-in one with the same id (`plot`, `voice`,
  `puzzles`, `npcs`, `handouts`, `balance`, `lore`). The file starts with a header, then the
  instructions:

```markdown
---
name: Písně
title: Songs and rhymes
kind: writer          # or critic: reviews only, gives no files
description: Songs the characters sing, in the game's language.
---

You write songs for …
```

`needs: world` offers the writer only when a `world/README.md` (the world canon) is in the game
folder or a folder above it.

## People

```toml
# people/brother-anselm.toml
[person]
name    = "Bratr Anselm"
role    = "player"             # "player", "organizer" or "npc"
color   = "#c0392b"
goals   = ["Udržet kryptu zavřenou"]
secrets = ["Pohřbil opata"]

[person.sheet]                 # Part I of the character sheet
appearance  = "Vysoký, shrbený."
whereabouts = "Na začátku hry jsi v kapli."   # where the character is when the game starts
backstory   = """..."""

[[person.relation]]            # one per person this character has an opinion about
with = "novice-marta"
text = "Bojíš se, co ví."
```

Players need `backstory`, `whereabouts` and `goals`; `check` warns when one is missing (not in an
`adventura`).

### Casting

```toml
# people/atreyu.toml (an Evžentura)
[person]
name      = "Atreyu"
role      = "npc"
played_by = "org-evzen"   # an organizer (a person with role = "organizer") or a player
room      = "patro-1"     # the place where the character stands
# segment = "all"         # or: reachable the whole game
# hints   = true          # gives hints from outside the game (may be a prop nobody plays)
```

An organizer's sheet lists the characters they play, the whole-game ones first and then place by
place; a character's sheet says who plays it. In an Evžentura `check` warns about a character with
no `room` (or `segment = "all"`), and when one organizer plays two characters in the same place, and reports an error when `played_by` names a person who is not an organizer.
The segment id `all` is reserved.

Relationships between two player characters should go both ways: when one has a
`[[person.relation]]` about the other and the other has none back, `check` warns (relationships
with NPCs and organizers, or between characters whose lives never overlap, may be one-sided). The viewer's **Vztahy** tab draws all relationships as a
graph: a solid line where both have a view of each other, a dashed arrow where only one does; hover a
line for the texts, click a person to show only their relationships.

## Hero cycles, lives and reincarnation

For games where small personal stories run inside a bigger world: the **world** is laid out on world
segments (its time), and a **cycle** is one hero's journey through fixed **steps**, placed on the world
timeline. Several cycles can run at the same time; other characters can join a cycle as helpers.

```toml
# game.toml
[game]
title = "Koloběh"
language = "cs"
steps = ["Ty", "Potřeba", "Odchod", "Hledání", "Nález", "Cena", "Návrat", "Změna"]
```

```toml
# cycles.toml
[[cycle]]
id    = "c-dokar"
name  = "Dokařův cyklus"
hero  = "dokar"        # the character who goes through it
from  = "noc-1"        # world segment where it starts
to    = "noc-2"        # optional, where it ends (default: from)
needs = ["vyhazov"]    # optional, what starts it: given by an action or option
color = "#c0392b"      # optional, default: the hero's color
text  = "…"            # optional, for organizers
```

```toml
# actions/dokar-odchod.toml
[action]
cycle = "c-dokar"      # instead of `segment`
step  = 3              # 1 … number of steps
title = "Odchod z přístavu"
owners = ["dokar", "don"]
```

A cycle spanning `n` world segments divides them evenly between its steps, so "step 6 of a cycle in
night 2" is a definite moment on the world timeline.

A game can have several **kinds** of cycles, each with its own steps (e.g. the 8 steps of the
hero's journey and a 4-step trial). A cycle picks one with `kind`; without it, it goes through
`steps` from `game.toml` (which a game with kinds may leave out):

```toml
# cycles.toml
[[kind]]
id    = "cesta-hrdiny"
name  = "Cesta hrdiny"
steps = ["Ty", "Potřeba", "Odchod", "Hledání", "Nález", "Cena", "Návrat", "Změna"]

[[cycle]]
id   = "c-karel"
name = "Karlův cyklus"
kind = "cesta-hrdiny"
hero = "karel"
from = "noc-1"
```

`step`, `dies = <step>` and phases count the steps of the hero's own cycle. In the browser,
**+ Cyklus** adds a cycle (in a game with no kind and no `steps`, it also makes the kind "Cesta hrdiny" with 8 steps), and the
**Cykly** tab lists kinds with their steps and cycles, each with ✎ to edit (delete in the form: a
kind once no cycle uses it, a cycle once nothing depends on it). A cycle's `needs` say what starts
it: the graph draws an arrow from the action or option that gives it into the cycle's frame
(`needs` counts as needed, and is not required by the actions in the cycle). Dragging a link onto a
cycle's frame (collapsed, or outside its steps) sets this, with a new connection; dropped into an
empty spot of a step of an opened cycle, it makes a new action there, connected. An opened cycle
fits its time: the segments it runs in are widened for its step columns, and cards placed by hand
are put back inside their segment when the page loads. A `needs` that nothing gives is a warning.

### Lives

```toml
# players.toml
[[player]]
id   = "hrac-4"
name = "Hráč 4"
```

```toml
# people/zlodejka.toml
[person]
name          = "Markéta „Kavka“ Šimková"
role          = "player"
played_by     = "hrac-4"
after         = "dokar"     # starts when that character dies (reincarnation)
# enters      = "noc-2"     # …or from the start of a world segment; omit both = from the start
dies          = 6           # step of their own cycle; or a world segment id: dies = "noc-3"
outside_cycle = false       # true: never a hero (a boss, a god)

[[person.phase]]            # the sheet from this moment on
step    = 4                 # a step of their own cycle, or: segment = "noc-2"
goals   = ["Vrátit klíč"]   # optional, replaces goals
secrets = ["…"]             # optional, replaces secrets
[person.phase.sheet]        # optional, replaces or adds sheet sections
whereabouts = "Schováváš se v přístavu."
```

Player and cycle ids share the id space with everything else. `check` reports:

- errors: a cycle action without `step` or with both `segment` and `cycle`, a step that does not
  exist, cycles without `steps`, `dies = <step>` for a character who is not a hero, a death before the
  entry, both `enters` and `after`;
- warnings: acting outside one's life, phases outside it or twice at one moment, a hero who does not
  die in their cycle or is the hero of several, a player playing two characters at once or having no
  character at some moment, a player who is never a hero (when the game has cycles), `after` someone
  who never dies or is played by someone else.

### How it is shown

With cycles the graph switches to a **timeline layout**: world segments are columns left to right,
world actions on top, and below them each cycle sits in a lane under the time it happens. A cycle is
**collapsed** to a small story-circle icon (filled slices = steps with actions, † = the hero's death);
its buttons open it as **step columns** (for editing, nodes can be dragged) or as a **story circle**
(for presenting). Lines between a cycle and the world are merged at the cycle's frame; inside an open
cycle, labelled stubs continue to the nodes. `#cycles=c-dokar:columns,c-don:ring` in the URL opens
cycles directly.

The **Hráči** tab shows a timeline: players × world time, a bar per character, the cycle as a block
with one tick per step, † at the death. The **Cykly** tab lists cycles with hero, time, death and
helpers. Sheets show who plays the character, when they enter and die, and Part III "How you change"
with the phases in time order.

## Items, rooms, info

```toml
# items.toml
[[category]]
id    = "key"
color = "#d4a017"

[[item]]
id       = "rusty-key"
name     = "Rezavý klíč"
category = "key"
owners   = ["brother-anselm"]
starting = true                # exists at game start, no action needs to give it
text     = "Velký železný klíč od krypty."
```

Item keys: `id`, `name` (required), `category`, `owners`, `starting`, `ending`, `text`, `removes`,
and for preparing the game `prop`, `quantity`, `location`, `handout`.
`ending = true` marks an outcome of the game, so nothing has to need it.
`link = true` (on an info) makes it only a connection between two actions, drawn as an arrow: it
is not listed as Dává/Potřebuje, in sheets, profiles, Znalosti or the item lists; cards and details
show it as **Když:** (the action or option it comes from) and **Tak:** (the action, option or cycle
it leads to). Dragging from one node to another in the browser always makes one
(`po-<from>-<to>`); items and infos players get are added in the action's form. Deleting its last
line deletes it, and **↦ Jen šipka** in a line's menu makes an existing info one. Only an info can be a connection (`link` on an item is an error).
`removes = ["kun"]` (usually on an info such as "Nicota pohltila koně") takes those characters out
of the game once it is given; `check` warns about their actions that can only happen after it.
Info does not have to be needed by anything: it may just be knowledge someone says or shows.

```toml
[[item]]
id       = "sealed-letter"
name     = "Zapečetěný dopis"
owners   = ["novice-marta"]
starting = true
prop     = "obálka zapečetěná voskem"   # what organizers bring
quantity = 1                            # how many props per holder or room (default 1)
location = "library"                    # room where it lies, or where its prop waits
handout  = """
Excelence, píši Vám v tísni…
"""                                     # printed on a card for players
```

- **Inventory.** The viewer's **Inventář** tab lists every item (and every info with a `prop` or
  `handout`): the prop, where it lies, who has it at the start, and which acts give it, need it
  and use it up.
- **Packing list.** `build` writes `packing.html` and `pdf` writes `_packing`.
  - Before the game: what goes into each room (`location`) or to each holder (a faction's things
    list its members), the props that wait in a room until an act hands them out, and starting
    things nobody holds (under "Nikdo to nemá").
  - During the game: what each act hands out, option by option, and where its prop waits; acts in
    world-time order (same time: by id).
- **Handouts.** `build` writes `handouts.html` and `pdf` writes `_handouts`: one card per item or
  info with a `handout`, to print and cut out. Line breaks are kept; a card grows with its text
  but cannot be longer than a page. `[[links]]` work in handouts too.

### Places (`rooms.toml`)

Places are where things happen: rooms, floors of a building, a lift. A place can be part of
another (`parent`), as deep as needed, and can be locked (`opened_by`): nobody gets in without that
item or info. Actions and items belong to a place through `owners`, characters stand in one with
`room` in their person file.

```toml
# rooms.toml
[[room]]
id    = "patro-4"
name  = "Patro 4"
color = "#7aa36b"                  # optional
opened_by = "vytah-funguje"        # optional: the item or info that unlocks it

[[room]]
id     = "kancelar"
name   = "Kancelář"
parent = "patro-4"                 # optional: a subplace
text   = "Za skleněnými dveřmi."   # optional, for organizers
```

`check` reports an unknown `parent` or `opened_by`, and a place inside itself, as errors. It warns
about actions in a locked place (or its subplaces) that can happen without its key, about a key that
can only be got inside the place it unlocks, and about a key no action gives (or a `starting` key
nobody has). The **Místa** tab shows places as a tree; **Přechody** lists the locked ones with what
opens them.

**Levels.** A game without segments whose top-level places are locked (an Evžentura's floors)
is shown by those places as it would be by segments: the graph has a band per top-level place (in
`rooms.toml` order), the Segments tab becomes **Patra** and **Přechody** shows per floor the way in
(its `opened_by`), the way on and the steps to it. An action is on the floor of its owners: a
place, or where a character stands (the last floor when owners stand on several). The first segment in `segments.toml` ends this:
the game is then shown by segments. Organizer sheets and PDFs still go by segments.

`info.toml` uses `[[info]]` with the same keys as items; info can be needed and given exactly like items (a letter's content as a `handout`).

```toml
# info.toml
[[info]]
id     = "ending-confession"
name   = "Konec: přiznání"
text   = "Anselm se přizná a je předán biskupovi."
ending = true
```

## Map of the places

`map.toml` is a floor plan on a square grid: **walls** along the grid lines, **corridor** tiles, and
where each room sits. The **Mapa** tab draws it (black background, dotted grid, white walls, grey
corridors) and edits it: drag rooms, drag a room's corner to resize it, draw walls by dragging along
grid lines, paint corridors, erase both. With `serve` the map is saved into `map.toml` (the whole
file is rewritten, so comments in it are not kept); the static site offers it as a download. Rooms
that are not on the map yet are placed in a row below it.

While you draw, the map is kept in the browser (per game title), so closing the tab loses nothing;
"Zahodit rozkreslené" goes back to the game's `map.toml`. "Načíst ze souboru…" opens a downloaded
`map.toml` or preset file, so on the static site you can store a map as a file and continue later.

```toml
# map.toml
[map]
cells = [               # rows top to bottom: `.` empty, `=` corridor
  "",
  ".....=",
]
walls = [               # [x1, y1, x2, y2] between grid points, horizontal or vertical
  [1, 1, 13, 1],
  [1, 1, 1, 6],
]

[map.rooms]             # x, y = top-left cell; w, h = size in cells (default 1)
bar     = { x = 2, y = 2, w = 3, h = 2 }
pristav = { x = 6, y = 2, w = 3, h = 2 }
```

### Floor plan presets

A floor plan (walls and corridors, no rooms) can be saved as a preset and loaded again, e.g. the
venue's layout. Presets are files in the game folder, `map-presets/<id>.toml`, with the same `[map]`
table without `rooms`. "Uložit půdorys jako předlohu" in the Mapa tab writes one (with `serve`; the
static site downloads it), "Načíst půdorys…" replaces the current walls and corridors with a preset
and keeps the rooms. Copy the file to another game's `map-presets/` to reuse it.

`check` reports unknown tiles, walls that are not horizontal or vertical (also in presets) and
unknown rooms as errors, overlapping rooms as warnings.

## Factions (`factions.toml`)

A faction is a group of people: a family, a gang, a guild, a crew.

```toml
[[faction]]
id = "montekove"
name = "Montekové"
color = "#2c3e50"
text = "Pro organizátory: drží přístav, dluží Kapuletům."
goals = ["Udržet přístav v rodině."]
secrets = ["Otec Montek prodal sklad Kapuletům."]

[faction.sheet]
history = "Montekové drží přístav od dob prvního majáku…"
```

```toml
# people/romeo.toml
[person]
name = "Romeo"
role = "player"
factions = ["montekove"]
```

- **Members** name the faction in their person file. A person can be in several factions.
- **Sheets.** Every member's sheet gets a "Tvá frakce" section: the other members, shared goals,
  shared secrets and the faction's `sheet` sections.
- **Ownership.** A faction can be an owner of actions, decisions and items (`owners =
  ["montekove"]`): it counts for every member, so the action is in every member's destiny and the
  item on every member's sheet. Blocks can be shown to a faction (`show = ["montekove"]`).
- **Organizer sheet.** Each faction gets one (`organizers/<id>.html`, PDF too): the nodes it owns.
- **Viewer.** Factions are in the owner list (filtering by a faction shows its own nodes and its
  members' nodes; filtering by a person also shows their factions' nodes), a **Frakce** tab lists
  members, and the People tab has a Frakce column. `[[faction-id]]` in a text shows its name.
- **Checks.** Unknown factions in `factions` are errors; a faction without members is a warning.

## Rules (`rules.toml`)

Game rules and mechanics for organizers: how the Nothing's countdown works, what teams may trade,
when players act as interpreters. They are text, not part of the action logic (use counters for
numbers the actions check). The viewer shows them in the **Pravidla** tab, the whole game first,
then by segment.

```toml
# rules.toml
[[rule]]
id   = "casomira-nicoty"
name = "Časomíra Nicoty"
text = "Nicota postupně pohlcuje hru: mizí postavy od prvního patra k poslednímu."

[[rule]]
id      = "tlumocnici"
name    = "Hráči jako tlumočníci"
segment = "patro-2"          # optional: the segment it applies to
text    = "Postavy spolu mluví jen přes hráče."
```

Rule ids share the id space with everything else. An unknown `segment` is an error.

## Counters (`counters.toml`)

Some things are amounts rather than items: how much the inspector suspects, how much money a
gang has, how many hours have passed. A counter is a number that actions change and check.

```toml
# counters.toml
[[counter]]
id    = "suspicion"
name  = "Podezření"
start = 0        # default 0
min   = 0        # default 0
max   = 5        # default 10
text  = "Jak moc inspektor tuší, že Anselm lže."
```

Actions and decision options take two keys:

- `change = { suspicion = 2 }` adds to the counter; a negative number subtracts. The value never
  leaves `min..=max`: a change past a bound stops there.
- `require = { suspicion = { at_least = 3 } }` (or `at_most`, or both): the action or option
  happens only while the counter is in that range. Like `needs`, a plain action happens as soon
  as every requirement is met.

```toml
# actions/hugo-verdict.toml
[decision]
title = "Verdikt inspektora"

[[decision.option]]
label   = "Obvinit Anselma"
require = { suspicion = { at_least = 3 } }

[[decision.option]]
label  = "Uzavřít to jako nehodu"
change = { suspicion = -2 }
```

The simulation follows the counters, so `check` finds endings that no amount of suspicion can
reach and options that can never be chosen. Two ready actions are a choice of order when one
changes a counter the other requires, when both change a required counter that can hit its `min`
or `max`, or when what one of them leads to depends on the other. A counter that nothing requires
is only shown, never simulated, so it cannot slow `check` down. The viewer shows counters on the nodes, and
organizer sheets list them for each act ("Podezření ≥ 3", "Podezření +2"). Players never see
counters.

## Shared texts and facts (`blocks.toml`)

Write a text once and use it in many places:

```toml
[[block]]
id = "zvesti-z-pristavu"
title = "Zvěsti z přístavu"     # heading when shown on a sheet
text = """
V přístavu se šeptá, že [[don]] zaplatil celou stráž.
"""
show = ["barmanka", "taxikar"]  # these people's sheets get it as a section

[[block]]
id = "datum-vrazdy"             # a fact: short, no title, only used inside other texts
text = "13. března"
```

- **Links.** In any text (`text`, `brief`, goals, secrets, `[person.sheet]`, relations, phases,
  item, info, segment, cycle and block texts) `[[id]]` is replaced by:
  - a block's text (blocks may include blocks);
  - the name of a person, room, faction, item or piece of info.

  Change the block or the name once and every sheet changes. Brackets around anything that is not
  an id (`[[ poznámka ]]`) stay as they are.
- **On sheets.** A block with `show` appears on those players' sheets as its own section (titled
  by `title`, or "Co víš s ostatními").
- **Editing.** Sheets and the viewer show the expanded text; the browser editor shows and saves the
  text as written. The **Texty** tab lists every block, where it is used and whose sheets show it.
- **Checks.** An unknown `[[id]]` or a link to an action or segment is an error (with a "did you
  mean"); a block that includes itself is an error, and so is a chain of 16 or more blocks including each other or a block that grows past 200 000 bytes when expanded; a block used nowhere and shown to nobody is a
  warning. Blocks can have `status` and `writer` like everything else.

## Who knows what, and when

`check` and the viewer work out, for every person and every piece of info, when they can know it:

- **from the start**: the info is `starting` and they (or one of their factions) own it;
- **finds it out**: one of their own actions or decision options `gives` it;
- **is told**: one of their own actions or options `needs` it, so someone tells them by then.

The viewer's **Znalosti** tab is a table: one row per info, one column per person; each cell shows
the first moment (● start, 🔍 finds out, 💬 is told, with the segment or cycle step), "?" when it
happens only after some decision. Hover a cell for every way.

**Spoiler check.** When a text names an info with `[[info-id]]`, `check` warns if the reader can't
know it yet (organizers know the whole plot and are not checked):

- a person's sheet (goals, secrets, sections, relations, blocks shown to them, and their factions'
  goals, secrets and sections) is read before the game, so it may only name info they know from
  the start. The warning points at the file the text is written in (`people/…`, `blocks.toml`,
  `factions.toml`) and names the reader;
- the brief of one of their own actions may also name info they learn at that very action, or
  surely learn (not only after some decision option) at an action in an earlier segment. In a game
  without segments, any such action counts.

Phases are not checked. Names written as plain text are not checked; link the info to get the
check.

## Newspaper (`newspaper/`)

An in-game newspaper: one file per issue, handed out before the game or at the start of a
segment. `build` and `serve` show every issue on `newspaper.html` (📰 in the Inventory tab),
`pdf` writes `_newspaper.tex` in the style of the CTAN `newspaper` package (blackletter
masthead, three columns).

```toml
# newspaper/po-noci.toml
[issue]
title = "Hlas: Podhradi"      # masthead; the print font has no Czech accents ("s:" = round s)
header = "Hlas Podhradi"      # optional: running header on later pages (default: title without ":")
date = "14. března, za svítání" # optional, in-game text
number = 2                    # optional: default is one more than the issue before
segment = "verdict"           # optional: handed out at the start of this segment; none = before the game
location = "Opatství"         # optional
slogan = "Pravda i drby"      # optional
price = "2 krejcary"          # optional
status = "review"             # optional, see Writing status
writer = "Petra"

[[issue.article]]
headline = "Krypta otevřena"
text = """Viděl to [[brother-anselm]]…"""   # [[links]] are expanded
author = "Řehoř"              # optional byline
lead = true                   # optional: the front-page story, headline across the page
kind = "news"                 # news (default) | rumor | ad
image = "images/krypta.jpg"   # optional picture from the game's images/ folder
caption = "Krypta v noci"     # optional caption under it
```

Issues are ordered: before the game first, then by segment, then by file name. `[[links]]` work
in headlines, texts and bylines. One article per issue should be the `lead`. The **journalist**
writer on `/writing` drafts issues from the game's public events.

**Pictures** live in `images/` next to `game.toml`: PNG or JPEG, the file name in lowercase
letters, digits and `-` (`images/krypta-v-noci.jpg`). The lead article's picture goes across the
page under its headline, others into their column. `build` and `pdf` copy the pictures they need.

**Editing in the browser:** under `serve`, the newspaper page has **✎ Upravit / Edit** on every
issue and **+ Nové vydání / New issue** at the top. The form edits the masthead and the articles
(add, remove, move up and down) and uploads pictures into `images/` (PNG or JPEG up to 10 MB; a
name already taken gets `-2`). Saving keeps comments and keys the form does not show
(`status`, `writer`) on the parts that stay. When the file changed after the form was opened (a hand edit, an
applied draft), saving is refused: reload the page and edit again. A game with errors still shows
the newspaper page, so a broken issue can be fixed there.

## Character profiles

`build` writes `profiles/<id>.html` for every person, for organizers (it has spoilers): goals,
secrets, what they have and know at the start, relationships both ways (what they think of others
and what others think of them), sheet sections, and a **timeline** in world-time order: entering
the game, sheet phases, every action and decision they take part in (directly or through a
faction) with who else is there, what they find out, are told, get and use up, and their death.
The viewer links each person's profile with 👤 (owner list and People tab).

## Balance between players

The viewer's **Rovnováha / Balance** tab (shown when the game has two or more player characters)
compares them: actions and decisions they take part in (directly or through a faction), goals and
secrets (with their factions'), relations to others and from others, how many other people they
meet in their acts, info known at the start and learned during the game, items held or received,
words of their own sheet text (with phases, without their factions'), and segments they live in
with nothing to do (left empty when one of their acts has no time). Numbers below half
the median are highlighted. It is information only: `check` never warns about it.

## Writing status

Any action, decision, person, block or faction can say how far it is written and who writes it:

```toml
[action]
title = "Ohledání kostí"
status = "review"   # draft | review | done
writer = "Petra"
```

Both keys are optional. `check` prints a `progress:` line once anything has a status (done out of
all, in review, drafts, untracked, and per writer). Game health in the viewer shows the same as a
bar; click a colour or a writer to show only those nodes, click an open part to jump to it. The
node editor in `serve` can set both.

## What `check` reports

| Problem                                                       | Level   |
| ------------------------------------------------------------- | ------- |
| TOML syntax error, unknown key, missing required key           | error   |
| File name that is not a valid id                               | error   |
| Action file with both or neither `[action]` / `[decision]`     | error   |
| Reference to an unknown id (with "did you mean" suggestion)    | error   |
| Reference of the wrong kind (a person used as an item, …)      | error   |
| The same id used twice                                         | error   |
| Item or info needed, but no action gives it and not `starting` | error   |
| Color not in `#rrggbb` form                                    | error   |
| Item (not info) given but never needed, and not `ending`       | warning |
| Item not used by any action; info nobody gives, owns or needs  | warning |
| Actions that wait for each other in a cycle (and what waits for them) | warning |
| Something needed in a segment that only a later segment gives  | warning |
| Action in a locked place (or a subplace) that can happen without its `opened_by`; the key got only inside the place; a key nobody gives | warning |
| Unknown `parent` or `opened_by` of a place, a place inside itself, unknown `room` of a person | error |
| Action of a character that can only happen after a `removes` takes them out | warning |
| `starting` thing nobody has (no `owners`, `location`) first needed after the first segment or inside a locked place | warning |
| Ending that no playthrough can reach                            | error   |
| Playthrough that gets stuck without any ending                  | warning |
| Action that never happens / option never chosen in any playthrough | warning |
| Player with no action, or no decision of their own              | warning |
| Player sheet missing `backstory`, `whereabouts` or `goals`      | warning |
| `played_by` names a person who is not an organizer, or the person itself | error |
| An organizer plays two characters in the same segment          | warning |
| Evžentura character without `segment` or organizer             | warning |
| A segment with the reserved id `all`                           | error   |
| Newspaper issue at an unknown segment                          | error   |
| Article `image` that is not `images/<name>.png` or `.jpg`        | error   |
| Article picture missing from `images/` (left out of pages)      | warning |
| Newspaper issue without articles, or masthead with letters the print font lacks | warning |
| Unknown file in the game folder                                | warning |
| One-sided relationship between player characters               | warning |
| Faction without members                                        | warning |
| Unknown `[[link]]`, block loop, too deep or too big block       | error   |
| Block used nowhere and shown to nobody                         | warning |
| `[[info]]` in a text a person reads before they know the info  | warning |
| Counter with `min` above `max`, or `start` outside them         | error   |
| `require` without bounds, `at_least` above `at_most`, or out of the counter's range | error |
| Counter that no action or option changes                        | warning |
| Unknown counter in `change`/`require`, or an id that is not a counter | error |

Warnings don't stop the game from being generated; errors do. `check` and the viewer group
problems by kind: cycles, missing steps, wrong order and logic, unused items, and the rest.
