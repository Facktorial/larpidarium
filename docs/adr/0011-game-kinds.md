# 0011: Game kinds and casting

Status: accepted, built 2026-11-29

## Context

larpidarium should serve three kinds of games the author runs: a LARP, an Evžentura (organizers
play several characters each, one per floor; every character stands for a place; a hint giver
outside the game; a place open the whole game, like the Krb) and an adventure (adventura: a team
goes through stations solving puzzles). The Evžentura example listed each organizer's characters
by hand in `goals`, which nothing could check.

## Decision

- **One field:** `kind = "larp" | "evzentura" | "adventura"` in `[game]`, default `larp`. It is a
  preset, not a separate format: every game uses the same files, and a kind only changes
  - the words for segments in the viewer (floors, stations),
  - which checks apply (Evžentura: every character needs a floor and an organizer; adventura:
    player sheets and goals are optional),
  - the rules the AI writers get (`writers/_kind-<kind>.md`; nothing extra for a LARP).
- **Casting on the person,** for every kind: `played_by` may name an organizer as well as a player
  from `players.toml`; `segment` puts a character in a segment, with the reserved value `"all"`
  for the whole game; `hints = true` marks a hint giver, which may be a prop nobody plays.
  Organizer sheets list what they play; one organizer playing two characters in one segment is a
  warning in any kind.
- **No new commands** (`init --kind` was not wanted for now).

## Consequences

The Evžentura example states its casting in data, so the checks and organizer sheets follow it.
A segment can no longer be called `all`. More kinds later add a value, its words, its checks and a
`_kind-*.md` file.
