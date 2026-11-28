# 0010: Writers' chat with drafts, ideas and three AI backends

Status: accepted, built 2026-11-28

## Context

Writing content with the copywriter agents only works inside Claude Code today. The writers' chat
in `serve` must also work for people who don't use Claude Code, and drafts the author does not
apply (for example ideas that still have warnings) must not get lost.

## Decision

- **Own page:** the chat lives at `/writing` in `serve`, not as another tab in the graph viewer.
  This is the first step towards specialized pages (roadmap row 11).
- **Drafts:** every draft is a folder `<game>/drafts/<topic>/` with `draft.toml` (title, writer,
  `status = "idea" | "applied" | "rejected"`, optional `remove`), `files/` mirroring the game folder
  (only `.toml` in the root, `actions/`, `people/`, `map-presets/`; no `..`, no hidden files),
  `base/` with the game files as the writer last saw them (updated on every answer), and the chat
  log (`chat.md`, turns marked with `<!-- turn: <writer> -->`). The game
  loader never reads `drafts/`, so drafts don't cause unknown-file warnings.
- **Ideas:** unapplied drafts are the list of ideas. `/writing` opens on that list. `check` prints
  the number of open ideas.
- **Apply:** the draft is overlaid on the game in memory and validated. Errors refuse the apply.
  New warnings need a confirmation. If a game file changed since `base/`, the apply is refused.
  Apply is all or nothing: replaced and removed files are moved aside as `*.larpidarium-old` and
  put back if any step fails. (If `serve` is killed mid-apply, such files may be left behind.)
- **Reply format:** writers answer in prose plus fenced blocks with a path, such as
  `` ```toml file=actions/x.toml ``. The same parser serves all backends.
- **Backends,** chosen at startup and printed:
  1. `claude` on PATH: `claude -p` with the whole prompt on stdin, JSON output, no saved session
     and no tools, except reading `world/` when it exists (every writer may look things up there; they
     are told never to copy canon or reveal its secrets, but a private canon next to a public
     game still needs the author's eye on the diff). It runs in the world folder or an empty
     folder, loads only the author's user settings, does not get `ANTHROPIC_API_KEY`, and is
     stopped after 10 minutes. The answer comes back as text and is saved by larpidarium like any
     other, so Claude Code never writes files itself.
  2. `ANTHROPIC_API_KEY`: the Messages API through `ureq` with rustls. The default model is Sonnet
     5.5, and Opus 5.5 can be chosen. The instructions, format and game go into a cached system
     block; draft, chat and request into the user message. Server-side refusal fallback is on.
  3. Neither: Copy prompt and Paste answer.
- **Writers:** plot, voice, puzzles and hints, NPCs and organizers, handouts and props. **Critics:**
  balance and agency, and lore (only when `world/` exists and the backend is `claude`, the only
  one that can read it). They are markdown files built into
  larpidarium, and a game can add or override them in `<game>/writers/`. `.claude/agents` uses the
  same text.
- **Concurrency:** `serve` answers each request on its own thread, so a writer that takes minutes
  does not stop the rest of the site. One process-wide lock serializes every write; asking a writer
  takes it only to save the answer, not while the AI writes.
- **Rounds:** several writers and critics can take turns on one draft (at most 12 turns). The page
  drives the round: it asks one writer at a time through the same `/api/ask` (or leads the author
  through copy and paste), so the server needs no long-running job, and the author can stop
  between turns. Later turns get a standard request (`ROUND_NOTE`), shown short in the chat.

## Consequences

Anyone can use the chat, even without an AI account (copy and paste). Game folders that are
tracked in git should ignore `drafts/`. The line diff is hand-written to avoid another dependency.
