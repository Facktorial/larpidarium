# Example games

| Folder           | Purpose                                                                 |
| ---------------- | ----------------------------------------------------------------------- |
| `lost-abbey/`    | Clean reference game: passes `check` with no warnings, 3 endings.        |
| `kolobeh/`      | Koloběh: a noir port town of the mafia and a corporation over 4 nights; 8 players, 15 characters, 9 overlapping hero cycles (8-step story circle) placed on the world timeline. Shows `players.toml`, `cycles.toml`, `cycle`/`step` actions, `dies = <step>`, `after` (reincarnation), a character outside the cycles and sheet phases by step. Warning-free. |
| `evzentura/`    | Transcript of the Evžentura design notes as they are now: 5 floors, the characters with their organizers, only the interactions the notes describe. The warnings are the gaps still to design. |
| `Evzentura_29_11/` | The Evžentura of 29 November, made only from its notes (`EVŽENTURA_29_11.md`); the warnings are what the notes leave open. Published at `/larpidarium/evzentura/29_11/`. |
| `evzentura2_0/` | Evžentura 2.0, the old (played) game, transcribed from its PDFs in `zdroj/`: 9 circles of hell, 45 characters of 5 organizers (their texts word for word on the organizer sheets), items by value, the game mechanics and plot lines as rules, the trades as actions and the four ways to free Julie as the ending. The 5 warnings are gaps of the original. Published at `/larpidarium/evzentura/2_0/`. |
| `current_evzentura/` | The current Evžentura, from the author's Google document (kept with its lore and questions in the private repo Facktorial/current-evzentura). Published at `/larpidarium/evzentura/current/`. |
| `guide/`        | The interactive user guide written as a game: chapters are stations, parts of the app are rooms, concepts are info. Warning-free; published at `/larpidarium/guide/`. |
| `flawed-abbey/`  | Same game with planted **warnings**. Builds; see them in "Stav hry".     |
| `broken-abbey/`  | `flawed-abbey` plus one planted **error**. `check` and `build` refuse it. |

Planted issues are marked with `# PLANTED ISSUE` comments in the files:

| Issue                         | Where                                         | Level |
| ----------------------------- | --------------------------------------------- | ----- |
| Unknown file                  | `notes.toml`                                  | warning |
| Item nobody needs or gives    | `items.toml` → `silver-chalice`               | warning |
| Player without own decision, whereabouts, goals | `people/brother-tomas.toml`   | warning |
| Stuck playthrough             | `actions/crypt-door.toml` → option "Odejít"   | warning |
| Cycle (actions wait on each other) | `actions/forge-key.toml`, `take-imprint.toml` | warning |
| Option that can never be chosen | `actions/hugo-verdict.toml` → "Zatknout padělatele" | warning |
| Unreachable ending (broken only) | `actions/pilgrimage.toml`                 | error |

```sh
cargo run -- check examples/flawed-abbey
cargo run -- build examples/flawed-abbey --open
cargo run -- check examples/broken-abbey
```
