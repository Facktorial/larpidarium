# 0014: Floors are places, segments are story

Status: accepted, built 2026-11-30

## Context

An Evžentura was modelled with one segment per floor: a character's `segment` said which floor
they stand on, and `opened_by` on a segment named what opens the floor. Segments, though, are
units of the story (acts, hero cycles): the checks treat them as time ("needed in segment 2, only
given in segment 4"). Floors are not time. Teams can walk back down, and a building has rooms
inside floors, a lift, a locked office.

## Decision

The author: "segments are not places, they are units of story; levels are no more, they are
places or subplaces, and can be locked".

- A place (`[[room]]` in `rooms.toml`) can be part of another (`parent`), as deep as needed, and
  locked (`opened_by`, an item or info). Characters stand in a place (`room` in the person file).
- `opened_by` moves from segments to places (it was added to segments in the same unreleased
  cycle). `check` warns about actions in a locked place or its subplaces that can happen without
  the key, a key got only inside the place it opens, and a key nobody gives.
- The three Evžentura examples and `larpidarium new` write floors as places, each above the first
  locked by an info. The viewer no longer calls segments floors.
- Places can be added, edited and deleted in the browser (**+ Místo**).

## Consequences

- The viewer still groups such a game by floor: in a game without segments, locked top-level
  places stand in for segments ("levels"): a band each in the graph, the **Patra** tab and the
  per-floor **Přechody** (way in = the floor's `opened_by`). The author wanted the floor view kept.

- The "needed in a later segment" check no longer reports floor paradoxes in an Evžentura with no
  segments (Odysseus apologising on floor 2 for something said on floor 4). When the order matters
  in the story, it belongs in segments, where the check finds it.
- A person's `segment` still works (and `"all"` still means the whole game) for games that place
  characters in time.
