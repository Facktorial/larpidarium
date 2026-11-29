# 0013: Site pages and the print page

Status: accepted, built 2026-11-29

## Context

The viewer grew to 14 tabs on one page, while writing, sheets, packing list, handouts and the
newspaper were separate pages without a way back except "← back". Roadmap row 11 asked to split
the site into pages with their own URLs.

## Decision

The author chose a lighter split than one page per tab:

- **The graph keeps its tabs.** Places, people, relations, inventory and the rest describe the
  graph and link into it; they stay one page (`index.html`, `#tab=` in the URL as before).
- **Writing** stays its own page (`/writing`, only under `serve`).
- **Printing gets its own page** (`print.html`): every player sheet, organizer sheet, profile, the
  packing list, handouts and newspaper, from `graph-data.js`. Under `serve` a button runs the same
  code as `larpidarium pdf` (`POST /api/pdf`) and links the files (`GET /pdf/<file>`, only `.pdf`
  and `.tex`, plain names, at most one folder deep).
- **One menu on every page**, from one script (`assets/nav.js`) that each page includes with its
  way back to the site root. Templates stay pure (larp-render prints a `<script>` tag). The menu is
  hidden when printing; "Writing" appears only when `/api/version` answers, i.e. under `serve`.

PDFs from `serve` go to `dist/pdf` of the folder `serve` started in, like the `pdf` command's
default, so the files are where the command would put them. Compiling holds its own lock, not the
write lock, so editing goes on during the minutes tectonic may take. The price: a click during a
browser edit may read a half-written file and report a parse error; clicking again fixes it.

## Consequences

- A game's own HTML template has no menu unless it adds the `<script>` line.
- More pages (one per tab) remain possible later without changing the menu.
