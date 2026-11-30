# 0019: What starts a cycle

Status: accepted, built 2026-11-30

## Context

The author's decision ("continue or die") starts a hero's cycle, and they wanted to read that from
the graph. A cycle had only a place on the timeline (`from`, `to`), so nothing could point at it;
the only way to draw an arrow into it was to link to one of its actions, which an empty cycle does
not have.

## Decision

- `needs` on a `[[cycle]]`: items or infos that start it. The graph draws an arrow from every action
  or option that gives one of them into the top of the cycle's frame.
- It is only a statement for people reading the graph and the checks of references: `needs` counts
  as needed (no "never needed" warning) and unknown ids are errors, but the actions in the cycle do
  not implicitly need it, and the simulation does not gate the cycle on it. Making every action of
  the cycle wait for it would change which endings are reachable in existing games.
- Dropping a link on a cycle's frame (collapsed, or outside the step columns) sets it, with a new
  connection (`link = true` info). Before, such a drop opened a collapsed cycle; cycles open with
  their own buttons.

## Consequences

- A cycle that should not begin before its start can still have actions that happen earlier; if
  that matters, those actions need the start themselves.
