# Grid example

Question: can GPUI replace SlickGrid for query results, and what must we write ourselves? Standalone, nothing in
the app imports it. Built on `gpui-component` 1.1.0 `DataTable` (virtual rows and columns, header, resize,
fixed gutter). Selection, copy, paste, editing and paging are our code.

## Run

From `apps/kira-space-gpui`, shots under lavapipe:

```sh
scripts/run-headless.sh grid grid-top -- --rows 1000000 --scroll top      # also middle, bottom
scripts/run-headless.sh grid grid-selection -- --state selection
scripts/run-headless.sh grid grid-editor -- --state editor
xvfb-run -a "$(scripts/cargo.sh target-dir)/debug/grid" --check                       # scripted checks, exit 0 or 1
bun test apps/kira-space-gpui/specs                                                  # real mouse and key input through the hook
bun apps/kira-space-gpui/specs/compare.ts                                            # against the web app, see ../../README.md
```

| Argument | Meaning |
|---|---|
| `--rows N` | synthetic source, default 1,000,000, 20 columns computed from the row index (nothing stored) |
| `--sidecar URL` | rows from the Go sidecar instead |
| `--scroll top\|middle\|bottom`, `--state selection\|editor` | start position and state, for shots |
| `--fixture FILE` | rows from a JSON page (`columns`, `rows`) such as `testdata/spike-grid.json` and `big-rows.json`, the pages the web app is shown |
| `--no-status` | hides the status bar, as the web grid region has none |
| `--select R,C:R,C`, `--edit R,C` | start with a range selected, or the cell editor open (0-based, data columns) |
| `--check` | five scripted steps through the real actions, see below |
| `--bench` | needs `--features bench`: frame build timings |


Sidecar, from the repo root (`apps/kira-space/cmd/gridsidecar`, serves pages through the app's own
`adapterhost.Dispatcher`, read-only, loopback only; no SELECT in Go or Rust here):

```sh
db="$(mktemp -d)/rows.db" && touch "$db"
go run ./apps/kira-space/cmd/gridsidecar -db "$db" -seed 1000000      # 2.8 s
go run ./apps/kira-space/cmd/gridsidecar -db "$db" &                  # 127.0.0.1:7071
scripts/cargo.sh run --locked -p grid -- --sidecar http://127.0.0.1:7071
```

Pages of 1000 rows. A neighbour of a loaded page uses the keyset token, a jump uses an offset. One request runs at
a time; when it ends the pages the current view needs are chosen again, so a fast scroll skips passed pages. 32
pages kept. Unloaded cells paint `…`. A failed request shows `sidecar error: …` in the status line and stops
fetching until the next scroll.

## Shots

`apps/kira-space-gpui/shots/`: `grid-top.png`, `grid-middle.png`, `grid-bottom.png` (1M rows, rows 1, 500,001 and 999,980 to
1,000,000 at the top), `grid-selection.png`, `grid-editor.png`, `grid-sidecar.png` (rows from 500,001 through the
sidecar), `grid-sidecar-down.png` (sidecar stopped after the first page: `…` cells and the error in the status
line). All opened and checked by eye. The two sidecar shots predate the restyle and are not refreshed.

Seen: header stays put; gutter stays put when scrolling right; NULL in muted italics; selection fill sits under the
text and stays legible; last row of 1M rows reachable. Styled from the app's tokens and measured against the web
grid (`../../README.md`). Defects seen:

- Right-aligned text that overflows loses its start, not its end. The sidecar's REAL values come as
  `1.249995e+06`, so the `amount` column shows `.2499975e+06`.
- Initial widths come from the first 50 rows only (SlickGrid too), so a later longer value is cut.

## `--check` output (software Vulkan, debug build)

```
ok   copy 3x3 range as TSV, NULL empty, two-line cell quoted
ok   paste 3 lines x 2 columns with a quoted line break and an empty field
ok   paste two lines inside the editor keeps them in one cell
ok   open and leave a NULL cell, still NULL
ok   select the last row, it is inside the visible range
0 failed
```

Copy and paste go through `Window::dispatch_action` with the grid focused, so key context and action wiring are
exercised, but not the key bindings or the mouse. `scripts/cargo.sh test -p grid`: 7 tests of the TSV and CSV parser (rules
ported from `shared/clipboardFormats.ts`, plus an empty line inside a column).

## Measurements

Container: 4 shared cores, llvmpipe, debug build with dependencies at `opt-level = 1`, window 1024x640 at scale 2,
2026-12-22. Times are `Window::draw` (render, layout, prepaint, paint into the scene) from GPUI's `profiler`
feature: 600 frames after 60 warm-up frames, per case. Present and GPU work are not included.

Cells built per frame: 178 in every case (about 22 rows x 8 columns).

| Rows | Case | p50 ms | p95 ms | max ms | RSS MiB |
|---|---|---|---|---|---|
| 100k | 28 px per frame | 9.13 | 11.75 | 34.73 | 218 |
| 100k | 456 px per frame | 13.99 | 17.27 | 25.61 | 219 |
| 100k | jump 1/600 of the grid per frame | 16.11 | 19.09 | 21.09 | 219 |
| 100k | idle repaint | 9.72 | 11.66 | 17.14 | 219 |
| 1M | 28 px per frame | 10.44 | 12.19 | 15.28 | 218 |
| 1M | 456 px per frame | 14.94 | 17.35 | 28.16 | 220 |
| 1M | jump 1/600 of the grid per frame | 15.94 | 19.64 | 27.82 | 220 |
| 1M | idle repaint | 9.94 | 11.67 | 19.40 | 220 |

Same p50 within about 1 ms for 100k and 1M rows: frame build cost does not depend on row count, and RSS does not
grow with it (nothing is stored per row). The 456 px and jump cases cost more per frame than 28 px (about 5 to 6
ms), unexplained; not investigated. Max values are single spikes.

Sidecar page times seen from the grid (1000 rows x 5 columns, request, JSON, base64 decode, 1 ms to 6 ms):
page 999 and 998 by offset 1.5 and 1.2 ms, pages 500 and 499 by offset 1.7 and 1.5 ms, neighbour by token 2.2 and
5.7 ms. Seed 2.8 s for 1M rows. Count 31 to 34 ms (measured while planning, not repeated).

Build: `--features bench` compiles `gpui` and `gpui-component` again: 2 min 14 s, target dir 2.4 to 3.2 GB.

Not measurable here: frames per second, GPU time, dropped frames, real RAM (software rendering keeps textures in
process memory, so 218 MiB is not a number to compare with the app), idle CPU. Run on real hardware from
`apps/kira-space-gpui` (not run by us):

```sh
scripts/cargo.sh run --release --locked -p grid -- --rows 1000000
scripts/cargo.sh run --release --locked -p grid --features bench -- --rows 1000000 --bench
MTL_HUD_ENABLED=1 scripts/cargo.sh run --release --locked -p grid          # macOS: live frame rate and GPU time
ps -o rss=,%cpu= -p "$(pgrep -x grid)"                          # RAM in KiB and CPU, idle and while scrolling
footprint "$(pgrep -x grid)"                                    # macOS: memory as Activity Monitor counts it
go run ./apps/kira-space/cmd/g1measure                          # repo root: same RAM figure for the app
```

`g1measure` counts the app's helper processes too: compare it with the grid's RSS only as whole app against one
grid window.

## Gap table against SlickGrid

Source: library = `gpui-component` or GPUI as is; own = written here; missing = not written. Evidence: PNG, `--check`
step, bench, source line, or "not tried" (no input device here; xdotool is not installed; real input is the next
phase's scenario). Cost to close: small, medium or large.

| Behaviour | SlickGrid today | GPUI example | Source | Evidence | Cost to close |
|---|---|---|---|---|---|
| Fixed header | yes | yes | library | `grid-bottom.png`: header over rows 999,980+ | none |
| Pinned gutter, row number | 56 px, pinned | 56 px fixed-left column, subtle row number, not resizable | library + own | `grid-selection.png` (stays when scrolled right); `grid-bottom.png` shows `1000000` whole | none |
| Column resize | yes, 64 to 480 px | min 64, max 480 set; drag handles from the table | library | not tried | small to verify |
| Autofit | double click | `fit_column` measures visible rows with a mono-font width estimate; double click is the table's | own + library | not tried | small: real text measurement |
| Minimum width that fits the header | yes (first width at least 96) | initial width fits header and first 50 rows (at least 96); resize minimum is 64, not the header | own | source `build_columns` | small |
| Horizontal virtual columns | no (all columns in DOM) | yes | library | `grid-selection.png` scrolled to column 8 of 20 | none |
| Vertical scroll, 100k | page of at most 10,000 rows | 100k rows, constant frame cost | library | bench: p50 9 to 16 ms | none |
| Vertical scroll, 1M and 2 px steps | never done: pages of 10,000 | 1M rows scroll by script. Scroll offset is `f32`: past about row 599,000 (16.7M px) it moves in 2 px steps | library | bench, `grid-middle.png`; 2 px steps not seen (no wheel input), read from source | medium: split the offset (row plus pixel) or page |
| Last row reachable | guarded by `slick-grid.spec.ts` | yes | library | `grid-bottom.png`, `--check` step 5 | none |
| Blank areas on fast scroll | guarded by spec | no blank cells from the synthetic source at 456 px per frame (bench), not looked at per frame; sidecar paints `…` until the page arrives | library + own | `grid-sidecar-down.png`; bench has no images | small to check |
| Cell selection | click, anchor, lead | mouse down, lead outline, fill under text | own | `--check` steps 1 and 3, `grid-selection.png`; mouse clicks and Shift clicks through the hook (`specs/grid-copy.spec.ts`) | none |
| Range by drag | yes | implemented (mouse move while pressed) | own | not tried | small to verify |
| Range by keyboard | arrows, shift, page, home, end | arrows, shift+arrows, home, end, page up and down, least-distance scroll | own | not tried (actions bound under `KiraGrid && !Input`) | small to verify |
| Drag auto-scroll | yes | no: dragging past the edge does not scroll | missing | none | medium: timer while pressed |
| Row and column selection | gutter and header click | gutter click selects the row, header click the column, shift extends | own | gutter click and Shift click through the hook (`specs/grid-copy.spec.ts`); header click not tried | small to verify |
| Select all | ctrl+a | ctrl or cmd+a selects 1M x 20 cells; copy then refuses (limit 100,000 cells) | own | not tried | small |
| Copy as TSV | yes, NULL empty | yes, full text, quoted by the app's rules; refuses over 100,000 cells or an unloaded row, says so in the status line | own | `--check` step 1 | none |
| Copy as CSV, JSON, INSERT | yes | no | missing | none | medium: port `clipboardFormats.ts` |
| Paste TSV | yes, from anchor | yes, from the top-left selected cell, clipped at the last row and column (count in status line) | own | `--check` step 2 | none |
| Paste CSV | yes | parser handles it (rectangular CSV only); through the UI not tried | own | `scripts/cargo.sh test -p grid` | none |
| Paste past the last row | rows become inserts | clipped, no inserts | missing | source `paste` | large: needs the staged-insert model |
| Multi-line paste in one cell | yes | yes, in grid (quoted field) and in the open editor | own + library | `--check` steps 2 and 3 | none |
| Editor open and close | double click, enter, f2; enter, tab, escape, blur | same bindings; commit stores a staged edit; blur commits | own + library | open: `grid-editor.png`; commit and NULL kept: `--check` steps 3 and 4; Enter commit with typed text: `specs/grid-copy.spec.ts`; blur, text selected on open: not tried (selection not visible in the shot) | small to verify |
| Editor scrolled out of view | grid keeps it | not tried: the editor element is not built off-screen, blur may commit | library | not tried | unknown |
| Shift+Enter | blocked | adds a line break (library behaviour); the app blocks it | library | not tried | small |
| NULL display | `cell-null` style | muted italic `NULL` | own | `grid-top.png` | none |
| NULL against empty text | distinct | distinct: empty paste gives NULL in a nullable column, an untouched NULL stays NULL | own | `--check` steps 2 and 4 | none |
| Long text cut | 2,000 characters | cut at 2,000 plus `…`, line breaks as a space | own | source `display_text`; cut not visible (column at most 480 px) | none |
| Dirty marker | 2 px warn rail on the gutter, staged values drawn | rail on the gutter and warn-coloured text | own | source; no shot of an edited row | small to verify |
| Truncated and masked markers | yes | no | missing | none | medium |
| Key badges in header | yes | yes, `PK` badge in the key colour | own | `shots/compare/side-grid.png`, source `grid.rs` header cell | none |
| Foreign key navigation | yes | no | missing | none | medium |
| Sort | yes | no (library supports header sort) | missing | none | medium: sort through the sidecar |
| Filter with staged inserts | yes | no | missing | none | large |
| Context menu | yes | no (library has a row menu hook) | missing | none | medium |
| Compact row height | 22 px | row height read from `--kira-row-height` (28); compact not wired | own | source | small |
| Type colours | yes | number, boolean and temporal colours from the app tokens | own | `shots/compare/side-grid.png`, source `grid.rs` `type_color` | none |
| Screen reader roles | grid roles | not checked; selection is our own state, so the table cannot expose it | own | not tried | unknown |
| Text shaping at 13 px | browser | looks fine at scale 2 in lavapipe; scale 1 and real GPUs not seen | library | all shots at scale 2 (`GPUI_X11_SCALE_FACTOR=2`) | unknown |

Other differences found: the table's own hover highlight paints a row under the pointer (visible in every shot);
the library's built-in cell selection is switched off because it paints an opaque layer over the text in this
theme.

## New crates

Added to `Cargo.lock`, all from crates.io, none `lint:licenses` covers (Go and JS only):

| Crate | Version | Licence | Why |
|---|---|---|---|
| `ureq` | 3.6.0, no default features | MIT OR Apache-2.0 | blocking HTTP to the sidecar, plain HTTP, no TLS |
| `ureq-proto` | 0.7.2 | MIT OR Apache-2.0 | `ureq` |
| `utf8-zero` | 0.8.1 | MIT OR Apache-2.0 | `ureq` |
| `hdrhistogram` | 7.6.0, feature `bench` only | MIT/Apache-2.0 | reads GPUI's frame histograms |
| `serde`, `serde_json`, `base64` | 1.0.230, 1.0.157, 0.23.1 | MIT OR Apache-2.0 | already in the lock |

`cargo tree -p grid -e normal --prefix none | sort -u | wc -l` gives 648 lines.
