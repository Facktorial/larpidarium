# 0016: Undo is an in-memory history of the server's own writes

Status: accepted, built 2026-11-30

## Context

The author missed undo (a button and Ctrl+Z) while editing in the graph. Every edit in the browser
is a write of a TOML file by `serve`; the page reloads after each one. Node moves, bends and line
sides stay in the browser until "Save layout".

## Decision

- The browser undoes its own layout changes first (moves, bends, sides, reset), from a list kept
  while the page is open.
- Otherwise `POST /api/undo` takes back the newest group of file writes `serve` made for this game:
  saves, deletes, links. Writes of one gesture send the same `?group=` and are undone together (a
  link writes up to three files).
- `serve` keeps the history in memory (the last 300 writes): it ends with the process. A write that
  fails or changes nothing is not remembered.
- Each step stores the text before and after. Undo refuses, changing nothing, when a file no
  longer holds what `serve` wrote (a draft applied, an edit in a text editor), so it never
  overwrites newer work.
- Drafts are applied and rejected on the writing page and are not part of this history.

## Consequences

- No redo, and no undo after restarting `serve`; git is the long-term history.
- Undo stops at the first file changed from outside; older steps stay until that is resolved.
