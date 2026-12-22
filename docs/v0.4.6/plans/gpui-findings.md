# GPUI experiment: findings

Base: chapter v0.4.6, phases P952 to P955, [`poc/gpui/`](../../../poc/gpui/README.md). Counted 2026-12-22 in this repo.
Commands: section 12.

## 1. Answer

**No-go on the full rewrite now. Not a dead end.** Facts behind it:

1. No measured gain: nothing compares GPUI and the app on one machine. Frame rate, GPU, RAM and CPU are not measurable in
   this container (section 8).
2. Cost: the desktop web surface is 191,465 TS and Vue lines (counted); the phone UI stays web, so two UIs live on
   (section 10). Terminal, git graph and charts are not tested; macOS was never built.
3. Libraries are young: `gpui-component` 1.0.0 is from 2026-12-14, `gpui` 0.3.0 from 2026-12-09 (source: crates.io index,
   read 2026-12-22 by the planner).

Grid and editor both work, the look matches the app, Go stays the backend, no licence blocks. Next experiment: owner
runs section 9 on a Mac, no new code. Decision belongs to the owner; chapter stays open.

| Label | Meaning |
|---|---|
| (measured) | Run in this container; phase named |
| (counted) | Output of a command in section 12 |
| (source) | Read in a crate or repo file, not run |
| (estimate) | Arithmetic on stated inputs |
| not tested | Nobody ran it |

## 2. What worked

- Harness renders the app's tokens headless; `hello` (measured, P952).
- Grid, 1M rows: draw p50 9 to 16 ms, 178 cells per frame, same cost for 100k and 1M (measured, P953; debug build, llvmpipe).
  Detail: [grid README](../../../poc/gpui/examples/grid/README.md).
- Grid input: copy, quoted paste, multi-line paste, NULL kept, last row visible (`--check`, 5 steps, measured P953, re-run
  on the release binary in P956: `0 failed`); click, Shift click and typed edit through the hook (measured, P955).
- Go stays the backend: the sidecar pages through `adapterhost.Dispatcher` in 1 to 6 ms per page (measured, P953).
- Editor: SQL colours, multi-cursor, undo, find, read-only, markers, split and unified diff with folds (measured, P954).
- 5 MB text: state in 0.2 s, colours in 1.7 to 2.5 s, 364 to 471 MB RSS; one typed character 0.6 ms dispatch (measured,
  P954; debug, llvmpipe).
- Look: 613 values compared with the web app, 601 equal within 1 px, 12 accepted with a reason, 0 differ (measured, P955).
  Does not mean parity: 4 states of 2 screens (grid, grid selection, grid cell editor, console).
- Test: one Playwright scenario half translated; `bun test poc/gpui/specs` runs headless in about 6 s and was seen to
  fail on a broken copy (measured, P955). Input enters below X decoding, so X events, grabs, IME and focus are not tested.

## 3. Screenshots

All rendered under llvmpipe (software Vulkan), not a GPU. Each image was opened before its caption was written.
`grid-sidecar*.png` predate the restyle and are not linked.

| Image | Shows |
|---|---|
| [`grid-top.png`](../../../poc/gpui/shots/grid-top.png) | 1M rows, rows 1 to 21, `PK` badge, per-type colours, right-aligned numbers, muted italic `NULL`, row 11 hover, status line `1000000 rows x 20 columns` |
| [`grid-bottom.png`](../../../poc/gpui/shots/grid-bottom.png) | Rows 999,980 to 1,000,000, last row `1000000` whole, scrollbar at the right edge |
| [`grid-selection.png`](../../../poc/gpui/shots/grid-selection.png) | Scrolled right, 4 x 4 range filled under the text, status `4 x 4 selected`, gutter fixed |
| [`editor-sql.png`](../../../poc/gpui/shots/editor-sql.png) | App syntax colours, muted blame text after line 5, red squiggle under line 35 |
| [`editor-cursors.png`](../../../poc/gpui/shots/editor-cursors.png) | `abc` typed on lines 1 to 3; carets not drawn (blink-off frame) |
| [`editor-diff.png`](../../../poc/gpui/shots/editor-diff.png) | Split diff, `6` and `17 unchanged lines` folds, word emphasis `customer`/`client`, blame block under line 15 |
| [`editor-5mb.png`](../../../poc/gpui/shots/editor-5mb.png) | Lines 177,389 to 177,423 of a 5 MB text, coloured, caret on the last line |
| [`side-grid.png`](../../../poc/gpui/shots/compare/side-grid.png) | Web left, GPUI right. Web has sort arrows and a scrollbar strip; GPUI shows a 15th partial row |
| [`side-grid-selection.png`](../../../poc/gpui/shots/compare/side-grid-selection.png) | Same selection fill in both; sort arrows only in the web |
| [`side-grid-editor.png`](../../../poc/gpui/shots/compare/side-grid-editor.png) | Cell editor box at the same place in both; no caret visible in either image |
| [`side-console.png`](../../../poc/gpui/shots/compare/side-console.png) | Web shows Monaco defaults (`count`, `sum`, `max` in magenta, brackets in gold, overview ruler); GPUI uses the app tokens |

## 4. Gaps per area

Open rows only. "Missing" means built nowhere; "not tested" means nobody ran it. Full tables:
[grid](../../../poc/gpui/examples/grid/README.md), [editor](../../../poc/gpui/examples/editor/README.md); phase results in
[SPEC.md](../SPEC.md). Sizes S, M, L are the README's own cost guesses (estimate), not measurements.

### Grid

| Behaviour | State | Cost |
|---|---|---|
| Paste past the last row, filter with staged inserts | Missing; paste clips at the last row | L |
| Sort | Missing (library supports header sort) | M |
| Context menu | Missing (library has a row menu hook) | M |
| Copy as CSV, JSON, INSERT | Missing | M |
| Foreign key navigation | Missing | M |
| Truncated and masked markers | Missing | M |
| Drag auto-scroll | Missing | M |
| Vertical scroll past row 599,000 | Offset is `f32`: 2 px steps; read from source, not seen | M |
| Compact row height (22 px) | Row height read from `--kira-row-height` (28); compact not wired | S |
| Resize, autofit, range by drag and keyboard, select all, header click | Written, not tried through input | S each |
| Editor scrolled out of view, Shift+Enter | Not tested | unknown |
| REAL values in a narrow right-aligned column | Start of text is cut (measured, P953) | S |

### Editor and diff

| Behaviour | State | Cost |
|---|---|---|
| Mongo and Redis languages | Missing, no grammar | L |
| Completion, hover | Missing | M |
| Find in diff | Not tested | M |
| Regex find | Missing, no toggle | M |
| Blame at end of line in diff, blame following the cursor | Missing: block beneath line only, no cursor refetch | M |
| Ctrl+D, comment toggle, move line, `shift-alt-up` | No binding or not tested | S each |
| Diff of two 5 MB texts | Patch 6.4 s split, 7.6 s unified on a background thread (measured, P954); first render not measured | - |
| Column selection, Cut, `replace_all`, many annotations | Not tested | - |

### Test and platform

| Behaviour | State |
|---|---|
| Input below the hook: X decoding, pointer grabs, IME, window focus | Not tested |
| Accessibility | Roles exist for the table; our own range selection is not exposed; no reader tried |
| macOS, Metal, real GPU, HiDPI other than scale 2 | Not tested |
| `playwright` specs against GPUI | 1 scenario half translated; context-menu lines not translated (no menu) |

### Ranked

1. Paste past the last row and filter with staged inserts (L): the staged-insert model is absent.
2. Mongo and Redis languages (L): no grammar.
3. Sort, context menu, CSV, JSON and INSERT copy, foreign keys, truncated and masked markers, drag auto-scroll (M each).
4. Completion and hover, find in diff, blame at end of line in diff and following the cursor, regex find (M each).
5. `f32` scroll offset: 2 px steps past row 599,000. The app pages at 10,000 rows, so it bites only if paging goes.
6. Input below the hook: X decoding, pointer grabs, IME, focus. All not tested.
7. Accessibility: roles exist for the table, own range selection is not exposed; no reader tried.
8. Small items: missing key bindings, compact rows, Shift+Enter block, resize and autofit checks.
9. Diff of two 5 MB texts: patch takes 6.4 to 7.6 s on a background thread; first render not measured.
10. REAL values lose their start in a narrow right-aligned column.

Closed by P955, no longer gaps: key badges in the header (`examples/grid/src/grid.rs:840`) and type colours (`:164-166`).

### SQL colour follow-up

Columns and table names look equal in GPUI and in the app (one name colour). `tree-sitter-sequel` `highlights.scm` tags
tables `@type`, columns `@field`, aliases `@variable` (source). `examples/editor/src/syntax.rs` renames `@field` to
`@property` and maps `property`, `variable` and `type` to one token. Monaco's SQL grammar also gives every name the token
`identifier` (source: `monaco-editor/esm/vs/languages/definitions/sql/sql.js`), so GPUI could show more than the app.
Follow-up: point `type` or `property` at another token in `highlight_style`, which needs a new app colour (owner choice);
a query override is needed only for names the query leaves out, which ones: not tested.

### App-side finding from P955

The web console shows Monaco `vs-dark` defaults through the app theme: `#ff00ff` function names, `#ffd700` brackets,
`#778899` operators, `#c6c6c6` active line number (measured, P955). An app matter, independent of GPUI.

## 5. Lines written against reused

**Written.** `git ls-files poc/gpui | grep -E '\.(rs|ts|sh)$' | xargs wc -l`, blank and comment lines included (counted):

| Group | Lines |
|---|---|
| `harness` | 622 |
| `examples/grid` | 2,272 (of which `grid`, `clipboard`, `source`, `sidecar`, `main`: 1,952) |
| `examples/editor` | 699 |
| `examples/hello` | 104 |
| `scripts` | 96 |
| `specs` | 653 |
| Total `poc/gpui` | 4,446 |
| `apps/kira-space/cmd/gridsidecar/main.go` | 210 |
| `apps/kira-space/tests/screenshots/gpui-reference.shot.ts` | 319 |

**Library.** `find <crate>/src -name '*.rs' | xargs cat | wc -l` in `~/.cargo/registry/src/*/` (counted):

| Crate or module | Lines |
|---|---|
| `gpui` 0.3.0 | 103,892 |
| `gpui_platform_linux` 0.3.0 | 17,729 |
| `gpui_renderer_wgpu` 0.3.0 | 7,175 |
| `gpui-base` 1.1.0 | 185,117 |
| `gpui-component` 1.1.0 | 147,670 |
| of which `table` | 8,357 |
| of which `input` | 11,872 |
| of which `highlighter` | 8,949 |
| of which `diff` | 11,252 |

Library lines are what the crates ship, tests included. They are not the lines we run and not lines saved; no reuse
percentage is printed.

**Reused or written, per grid behaviour.** Source column of the grid gap table, 39 rows, after P955 (counted): 9 library,
5 mixed (library and own), 17 own, 8 missing. 31 of 39 behaviours exist; the large ones are missing (paste inserts,
filter, sort).

## 6. Licences

Direct crates, from `cargo metadata` (counted). Versions as locked; licence strings as the crates declare.

| Crate | Version | Licence | Used by |
|---|---|---|---|
| `gpui` | 0.3.0 | Apache-2.0 | editor, grid, harness, hello |
| `gpui_platform` | 0.3.0 | Apache-2.0 | harness |
| `gpui-component` | 1.1.0 | Apache-2.0 | editor, grid, harness, hello |
| `gpui-kit-assets` | 1.1.0 | Apache-2.0 | harness |
| `anyhow` | 1.0.105 | MIT OR Apache-2.0 | editor, harness |
| `async-channel` | 2.5.0 | Apache-2.0 OR MIT | harness |
| `base64` | 0.23.1 (0.22.1 also in the lock) | MIT OR Apache-2.0 | grid |
| `hdrhistogram` | 7.6.0 | MIT/Apache-2.0 | grid, optional (`bench`); only in `--all-features` metadata |
| `lsp-types` | 0.97.0 | MIT | editor |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | grid |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | editor, grid, harness |
| `similar` | 2.7.0 | Apache-2.0 | editor |
| `tree-sitter` | 0.27.3 | MIT | editor |
| `tree-sitter-sequel` | 0.3.13 | MIT | editor |
| `ureq` | 3.6.0 | MIT OR Apache-2.0 | grid |

Whole graph: 752 packages from crates.io, 4 workspace crates (default features; `--all-features` adds `hdrhistogram`, 753).
No git source. No package is GPL-only, LGPL-only, AGPL or without a licence (counted).

- Copyleft only as an `OR` choice: `self_cell` 1.3.0 (Apache-2.0 OR GPL-2.0-only), `r-efi` 5.3.0 and 7.2.0 (MIT OR
  Apache-2.0 OR LGPL-2.1-or-later). Take the permissive side.
- MPL-2.0: `option-ext` 0.2.0, `cbindgen` 0.28.0, `dwrote` 0.11.5. `scripts/checks/licensePolicy.json` values MPL-2.0 as `review`.
- Boost: `xxhash-rust` 0.8.21 (BSL-1.0, not BUSL); `ryu` 1.0.23 (Apache-2.0 OR BSL-1.0).
- `gpui`, `gpui-base` and `gpui-component` carry `LICENSE-APACHE` in the registry source (copyright Zed Industries for
  `gpui`); `gpui-kit-assets` carries only `LICENSE-LUCIDE` (source).
- Zed's own editor, terminal and git panel crates are GPL-3.0-or-later (source: Zed `Cargo.toml` on `main`, read by the
  planner 2026-12-22, not re-read). Do not use; none is in our lock.
- Fonts Inter and JetBrains Mono are OFL-1.1, from Debian packages; none committed, the app ships neither.
- Gap: `lint:licenses` reads Go and JS, not Cargo. A Rust UI needs it extended.

## 7. Build and CI cost

Toolchain 1.100.1, 4 cores. `[profile.release]` is unset: Cargo defaults (`opt-level` 3, no debug info, `incremental`
false). Dev profile: dependencies at `opt-level = 1`, `debug = false`. "Rebuild" below means dependencies cached, changed
crate rebuilt and linked.

| Build | Time | Target dir | Label |
|---|---|---|---|
| Dev, cold, `-p hello` | 10 min 18 s | 1.9 GB | measured, P952 |
| Dev, rebuild harness and one example | 2 to 4 s | | measured, P952 |
| Dev, `bench` feature | 2 min 14 s | 2.4 to 3.2 GB | measured, P953 |
| (a) Release, cold, `-p grid`, registry warm | 8 min 29 s real, 31 min 20 s user, 1 min 9 s sys | | measured, P956 (load 0.07 at start) |
| (b) Release target dir | | 2.0 GB | measured, P956 |
| (b) Release binary | | 55,211,744 B; stripped copy 40,076,696 B | measured, P956 |
| (c) Release, no-op | 0.5 s real | | measured, P956 |
| (d) Release, after `touch examples/grid/src/grid.rs` | 9.6 s, 10.5 s, 10.3 s real (user 26.9, 29.4, 28.7 s) | | measured, P956, 3 runs |
| (e) Release, after `touch harness/src/lib.rs` | 11.5 s, 11.7 s, 12.5 s real (user 31.7, 32.0, 31.9 s) | | measured, P956, 3 runs |
| (f) Release binary `--check` under xvfb, lavapipe | `0 failed`, 5 steps ok | | measured, P956 |
| (g) Release target dir, tar piped to `gzip -1` | | 714,326,067 B (681 MiB) | measured, P956 |
| (g) `~/.cargo/registry/cache` | | 148,540,619 B (144 MB), already compressed | measured, P956 |

Release rebuilds relink a 55 MB binary with whole-program optimisation of the changed crate, hence 10 s against 2 to 4 s in
dev.

- Day to day you wait for a rebuild, (d), not for a cold build.
- A cold build comes back on a new toolchain, changed profile or feature flags, or an empty cache. A `Cargo.lock` change
  rebuilds the changed crates and whatever depends on them, so a `gpui` bump is close to cold and a leaf crate is not
  (source: Cargo; not measured here).
- Nothing here shows faster execution than the app: no side-by-side run exists.

CI cache (estimate): one Linux release entry is about 0.68 GiB compressed with gzip level 1 (g); CI caches use zstd, so
this is a rough stand-in. The repo limit is 10 GB ([`PACKAGING.md`](../../PACKAGING.md)). Release builds run on macOS and
nobody built this there: macOS size and time are not tested. No CI job times are given.

## 8. Not measurable here

Frame rate, GPU time, dropped frames, input lag, idle CPU, real RAM (software textures sit in process memory), power,
macOS build, Metal, IME, trackpad scroll, HiDPI other than scale 2. llvmpipe paints on the CPU of a 4-core container, so
none of these figures says anything about a GPU.

## 9. Commands for the owner

Run in order on macOS from the repo root. Not run by us on macOS; a failure at any step is itself a result.

1. Setup: Xcode command line tools (or the `gpui_platform` feature `runtime_shaders` if the Metal compiler is missing),
   `rustup`; the first `cargo` call in `poc/gpui` installs 1.100.1. The Linux `apt-get` line is in
   [`poc/gpui/README.md`](../../../poc/gpui/README.md).
2. Build: `cd poc/gpui && time cargo build --release --locked -p grid -p editor`
3. Grid by hand, with the Metal HUD and process numbers:
   ```sh
   MTL_HUD_ENABLED=1 cargo run --release --locked -p grid -- --rows 1000000
   ps -o rss=,%cpu= -p "$(pgrep -x grid)"        # idle, then while scrolling
   footprint "$(pgrep -x grid)"                  # memory as Activity Monitor counts it
   cargo run --release --locked -p grid --features bench -- --rows 1000000 --bench   # second build
   ```
   The bench times CPU frame build only; read it with the HUD.
4. Grid on real SQLite pages: the sidecar block in the [grid README](../../../poc/gpui/examples/grid/README.md) (seed,
   start `gridsidecar`, `cargo run --locked -p grid -- --sidecar http://127.0.0.1:7071`).
5. Editor: the "Owner commands" block in the [editor README](../../../poc/gpui/examples/editor/README.md); open the
   `--dump` file in Kira Space.
6. App side, repo root: `go run ./apps/kira-space/cmd/g1measure`. It counts the app's helper processes: compare it with
   the grid's RSS only as whole app against one window.
7. Result sheet: build ok, build time, p50 and p95, max, RSS idle and scrolling, CPU idle, typing lag by eye, notes.
8. Clean up: `rm -rf poc/gpui/target`, or the `CARGO_TARGET_DIR` used.

## 10. Cost of the rest of the rewrite

### Inventory (counted)

| Part | Vue files | TS and Vue lines, tests excluded |
|---|---|---|
| `apps/kira-space/frontend/src` | 374 | 110,533 |
| `packages/workbench` | 154 | 27,771 |
| `packages/git-ui` | 46 | 19,451 |
| `packages/theme` | 157 | 7,342 |
| `packages/docker-ui` | 38 | 6,524 |
| `git-core`, `git-ipc`, `api-core`, `shared` (logic, no views) | 0 | 19,844 |
| Total | 769 | 191,465 |

- Vue files only: 403 files and 56,889 lines under `apps/kira-space/frontend` (`mobile/` included), 395 and 34,706 under `packages`.
- Phone web is 3,373 lines but imports `@theme` (103), `@ade` (70), `@workbench` (47) and `@shared` (14). It stays web, so
  those Vue parts stay too. A desktop rewrite adds a second UI; it does not delete the first.
- Logic packages are TS. Rust cannot call them: port to Rust or move to Go.
- Tests: `tests/ui` 429 `.spec.ts` files (241 top level, 188 under `studio/`), 80,387 lines, 2,065 lines that open with
  `test(`; `visual` 31, `e2e-real` 8, `mobile` 27 (mobile stays).

### Needs per view

Joined with the pieces below. Grep counts include wrappers and comment mentions; unfiltered.

| View | Web owners (counted) | GPUI piece | Evidence |
|---|---|---|---|
| Data grid | `KiraSlickGrid`, `SlickGridHost.vue`, `ConsoleSlickGrid.vue`; 7,871 lines in `views/grid` and `views/shared/slick` | `gpui-component` `DataTable` (Apache-2.0) | `grid` example |
| Text editor | 38 Vue files mention Monaco, 12 import or wrap it | `gpui-component` `Editor` | `editor` example |
| Diff | 9 Vue files name `useDiffEditor`, `MonacoDiff` or `createDiffEditor` | `gpui-component` `Diff` | `editor` example |
| Terminal | `useTerminalMount` (3 files), `TerminalHostView.vue` | `alacritty_terminal` 0.26.0 (Apache-2.0, parser and screen state, no drawing); `gpui-terminal` 0.1.0 needs `gpui` 0.2.2, not 0.3 (source) | not tested |
| Commit grid, git graph | `CommitGrid`, `RepoGraphView.vue`, `git-ui` `App.vue` | GPUI `PathBuilder` to draw; no commit graph component in `gpui-component` (source) | not tested |
| Charts | one SVG polyline sparkline, `StatsSparkline.vue` (in `StatsView.vue`, `EngineOverview.vue`) | `gpui-component` `chart`: line, area, bar, pie, candlestick, radar, sankey (source) | not tested |
| Dock, tabs, tree, menus, dialogs | many | `gpui-component` `dock`, `tab`, `tree`, `menu`, `dialog` (source) | not tested, except window root and theme |
| Markdown, Mermaid, rich-text notes | `ProofMarkdown.vue`, `ProofDiagram.vue` and others | `gpui-component` `text` for Markdown (source); Mermaid and rich text: none seen | not tested |
| Web content in a GPUI window | | `gpui-webview` 1.1.0 (`wry`, Apache-2.0), needs `gpui-kit` 1.1.0 (source) | not tested |

No cost figure for rows marked not tested.

### Backend, tests, phone

- Backend: `appwire.go` holds 60 `*bridge.*Service` fields (counted); all need a transport. Events, streams, dialogs,
  updater and window handling come from Wails today ([`process-model.md`](../../architecture/process-model.md)). The PoC
  sidecar serves two routes, `/read` and `/count`: request and answer only.
- Tests: Playwright specs drive a DOM. Each needs a marked node and a translated driver call. PoC sample: 55 lines of spec
  and 230 of driver for half of one test and a typed edit. Too small to price 429 files.
- Phone stays web: each shared `@ade` and `@theme` change lands twice.

### Estimate

Inputs: desktop surface S = 191,465 lines (counted).

- Lines: 0.5 S to 1.0 S Rust lines = 95,700 to 191,500 (estimate). Both ratios are assumptions. The lower has one weak
  anchor: grid example 1,952 lines against 7,871 in the web grid, 31 of 39 behaviours present but the large ones missing
  (ratio 0.25 on a part that is incomplete). The upper is parity by assumption.
- Time, from commit times only: `27be2f58d` 06:54 to `3cd630180` 09:50 on 2026-12-22 is 2 h 57 min of agent wall time
  (two streams in parallel for part of it), 5,150 inserted lines in 34 files without docs, JSON, images and lock (counted).
  That is about 1,750 lines per hour. At that rate 95,700 to 191,500 lines is 55 to 110 hours of agent wall time.
  This is a floor: it prices no parity, review, CI or owner time, and the PoC lines are the easy ones. No calendar date,
  no person-days.

Unknowns: terminal, git graph, charts, dock and menus in GPUI, macOS, Wails replacement, test translation.

## 11. Recommendation

**No-go on the full rewrite now.** No new measurement contradicted the default.

1. No measured gain: nothing compares GPUI and the app on one machine.
2. Cost in section 10, with the phone UI staying web, so two UIs.
3. Terminal, git graph and macOS are not tested; the terminal is central to the app.
4. `gpui-component` 1.x is one week old and `gpui` 0.3.0 two weeks (source, planner reading of the crates.io index).

**Not a dead end.** No technical blocker found in the two parts called hardest: grid and editor work, the look matches,
Go stays the backend, licences are clean. The new release numbers (8 min 29 s cold, 10 to 12 s rebuild, 2.0 GB) are
usable, not a blocker.

**Cheapest next experiment:** owner runs section 9, no new code. Continue only if all hold on the owner's Mac: it builds;
grid `--bench` p95 at or under 8 ms (the app's own scroll budget is p50 at or under 8 ms, measured as a work delta,
[`PERF.md`](../../PERF.md) section 1, so the two are not the same quantity); no visible typing lag in the 5 MB file; idle
CPU near 0. Thresholds are proposals for the owner to change.

**Then, only on a yes:** one terminal example with `alacritty_terminal` running a real TUI, the largest untested part.
After it, one real screen beside the app through the full sidecar path.

If the wish behind this is speed, measure the slow action in the current app first; that costs less than any rewrite.

Decision belongs to the owner. Chapter stays open, nothing merges.

## 12. Appendix: commands

Runnable from the repo root unless noted. `$SCRATCH` is a temp dir outside the repo.

```sh
# size of the web UI
cnt(){ git ls-files "$@" | grep -E '\.(ts|vue)$' | grep -vE '\.(spec|test|d)\.ts$|/testdata/|/testing/' | xargs cat | wc -l; }
cnt apps/kira-space/frontend/src; cnt packages/workbench; cnt packages/git-ui; cnt packages/theme; cnt packages/docker-ui
cnt packages/git-core packages/git-ipc packages/api-core packages/shared
cnt apps/kira-space/frontend/src/studio/views/grid apps/kira-space/frontend/src/studio/views/shared/slick
git ls-files <dir> | grep -cE '\.vue$'
git ls-files apps/kira-space/frontend | grep -E '\.vue$' | xargs cat | wc -l      # likewise under packages
# tests
git ls-files apps/kira-space/tests/ui | grep '\.spec\.ts$' > $SCRATCH/ui.txt; wc -l < $SCRATCH/ui.txt; grep -c /studio/ $SCRATCH/ui.txt
xargs cat < $SCRATCH/ui.txt | wc -l;  xargs grep -hE '^\s*test\(' < $SCRATCH/ui.txt | wc -l
git ls-files apps/kira-space/tests/<visual|e2e-real|mobile> | grep -c '\.spec\.ts$'
# needs per view
git grep -liE 'monaco' -- '*.vue' | wc -l
git grep -lE "from 'monaco-editor|monaco-editor'|useMonaco|MonacoDiff|useDiffEditor" -- '*.vue' | wc -l
git grep -lE 'useDiffEditor|MonacoDiff|createDiffEditor' -- '*.vue' | wc -l
git grep -lE 'useTerminalMount|xterm' -- '*.vue' '*.ts'
grep -cE '^\s+[A-Za-z0-9]+\s+\*bridge\.[A-Za-z]+Service' apps/kira-space/internal/appwire/appwire.go
# lines written
git ls-files poc/gpui | grep -E '\.(rs|ts|sh)$' | xargs wc -l
wc -l apps/kira-space/cmd/gridsidecar/main.go apps/kira-space/tests/screenshots/gpui-reference.shot.ts
# library lines, in ~/.cargo/registry/src/*/
find <crate>/src -name '*.rs' | xargs cat | wc -l
# gap sources: Source column of the grid README gap table
# time and size of the PoC commits
git log --format='%h %ad' --date=iso 27be2f58d -1; git log --format='%h %ad' --date=iso 3cd630180 -1
git diff --numstat 27be2f58d~1 ed65e1e51 -- . ':!*.md' ':!*.json' ':!*.png' ':!*.lock' | awk '{s+=$1}END{print s}'
# licences, from poc/gpui
cargo metadata --locked --offline --format-version 1 > $SCRATCH/meta.json
jq '[.packages[]|select(.source)]|length' $SCRATCH/meta.json
jq -r '.packages[]|select(.source|not)|.name as $n|.dependencies[]|select(.source)|"\(.name)\t\($n)\t\(.optional)"' $SCRATCH/meta.json | sort
jq -r '.packages[]|select(.source)|"\(.name)\t\(.version)\t\(.license)"' $SCRATCH/meta.json | sort
jq -r '.packages[]|select(.source)|select((.license//"NONE")|test("GPL|NONE|MPL|SSPL|BUSL|CDDL|EPL|BSL"))|"\(.name) \(.version) \(.license)"' $SCRATCH/meta.json
cargo metadata --locked --offline --format-version 1 --all-features | jq '[.packages[]|select(.source)]|length'
# release build, from poc/gpui, CARGO_TARGET_DIR=/tmp/gpui-target-rel
time cargo build --release --locked -p grid          # (a), then (c) again, then (d), (e) after touch
du -sh $CARGO_TARGET_DIR; stat -c %s $CARGO_TARGET_DIR/release/grid; strip -o $SCRATCH/grid-stripped $CARGO_TARGET_DIR/release/grid
VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json xvfb-run -a $CARGO_TARGET_DIR/release/grid --check
tar -C $CARGO_TARGET_DIR -cf - . | gzip -1 | wc -c; du -sb ~/.cargo/registry/cache
```
