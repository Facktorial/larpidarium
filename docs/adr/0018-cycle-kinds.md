# 0018: Kinds of cycles, each with its own steps

Status: accepted, built 2026-11-30

## Context

Cycles went through the one list of `steps` in `game.toml`. The author wants a game with several
cycles where each can be of a different kind (an 8-step hero's journey, a shorter trial), and to
set it all up in the browser.

## Decision

- `[[kind]]` tables in `cycles.toml` (id, name, steps, text), next to the `[[cycle]]`s that use
  them through `kind = "<id>"`. A cycle without `kind` keeps the game's `steps`, so existing games
  stay valid; a cycle without either is an error.
- Kinds live in `cycles.toml`, not `game.toml`: they belong with the cycles, and the browser edits
  one file for both.
- Time: a world segment is now as many ticks as the least common multiple of every kind's step
  count (it was the number of steps), so every step of every kind is a whole number of ticks.
  Step numbers (`step`, `dies`, phases) are checked against the cycle's own kind.
- Browser: **+ Cyklus**, and the Cykly tab (always there when editing) for kinds and cycles. A new
  kind starts with the 8 steps of the hero's journey; a game with no kind and no `steps` gets that kind
  with its first cycle, in one undo step.

## Consequences

- Step counts with a large common multiple (say 7, 8 and 9 steps) make long tick axes; above 65 536
  ticks per segment a kind's steps round down instead.
- Viewers get each cycle's step names (`CycleView.steps`); `GraphData.steps` remains the game's
  default list.
