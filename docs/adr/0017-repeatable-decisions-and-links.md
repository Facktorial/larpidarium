# 0017: Repeatable decisions, and connections that are not things

Status: accepted, built 2026-11-30

## Context

The author drew an option back into its own decision ("decision → itself") and wanted that to mean
the choice can come again. The format said a decision is taken once, so such a loop could only be a
cycle. The author also found "Dává/Potřebuje: zasnit se" on nodes misleading: dragging a line
between two actions made an info named after the action, which then showed as something players
get.

## Decision

- `repeatable = true` on a `[decision]` (off by default): the decision may be made again. The
  simulation keeps its options available after it was made and offers a repeat only when it
  changes the game state. Repeats are never required: a state with only repeats left counts as an
  end for endings (options that undo each other, trust +1 / −1, would otherwise never end), but is
  not reported as stuck, since deciding again may still lead on. The cycle check needs no change: a decision
  with one option that needs nothing from itself already counts as possible.
- `back = true` on an option: after it, the same decision comes again; after another option it is
  closed (the simulation leaves it open only for `back` options, offered while they change the
  state). Every option with `back` is a warning: the decision would never end. It is drawn as a loop (right, up, left, down into the node's top). Dragging an
  option onto its own decision sets it. A first version instead gave a new thing from the option
  and made the other options need it; that forced "continue" before "die", which the author did
  not mean, and needed a made-up info.
- `link = true` on an info: only a connection between actions. Nodes, details, sheets, profiles,
  PDFs, Znalosti and the item lists leave it out (`larp_model::text::for_sheets` drops it for every
  printed page); the graph still uses it for the arrow, and the editing form still lists it, so
  saving keeps it. A drag between nodes makes one. (At first a drag asked for a name and a name
  made a real info; authors typed names for the arrow and got infos listed as Dává, so a drag now
  always makes a connection, and cards show connections as Když/Tak with the actions at the other
  end.)

## Consequences

- Several repeatable decisions that change counters multiply the game states; past the
  simulation's limit (10 000 states) the "can never happen" warnings are not given.
- Deleting the last line of a connection also deletes its `[[info]]` entry (`POST
  /api/link/forget`, only for `link = true`); `link` on an item is an error.

- Connections stay ordinary `needs`/`gives` in the files, so every check (cycles, order, places,
  locks) treats them like any other info.
- A repeatable decision whose repeats change nothing is not offered again: the simulation cannot
  show "decide the same way twice" when it has no effect.
