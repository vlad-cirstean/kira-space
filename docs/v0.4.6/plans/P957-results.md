# P957 results

Rules: `P957.md`, "Go/no-go rules". One row per spike; verdict is `go`, `fallback` or `no-go`.

## Gate

| Spike | Number | Limit | Verdict | Evidence |
|---|---|---|---|---|
| S1 host | copy spec green; parity 29 states; median 87 ms (start excluded), 128 ms (included) | specs, parity, median under 300 ms | go | fcc31f0f3, 9fe036ef4 |
| S1 picture | 4.385 % | over 8 per channel on under 0.5 % of pixels | fallback | 98165380f |
| S1 facade | 3 of 3 on both hosts | two web scenarios unchanged | go | ab56282f7, 53fdda2ab |
| S2 stdio | empty p95 0.18 ms idle, 1.07 ms during bulk (quiet machine) | p95 at most 2 ms | go | 63bafb82f |
| S3 terminal | 1 to 8 pass; 50 MB largest gap 31 to 78 ms, echo 0 ms | all checks; gap and echo at most 100 ms | go | `bun test ./specs/terminal.spec.ts`, 9 pass; 7086ec9d1, 86769f176 |
| S4 Mermaid | 5 diagram types plus journey in 2 themes | colour and theme | go | `bun test ./specs/mermaid.spec.ts`, 6 pass; b6c847080 |
| S5 graph | worst case median p50 5.66 ms | p50 at most 16 ms | go | `graph <dump> --bench`, `bun test poc/gpui/specs/graph.spec.ts` |
| S6 shortcut | fires once on X11; macOS not run | fires on X11, registers on macOS | go on X11; macOS not run (owner decision) | `bun test poc/gpui/specs/windows.spec.ts` |
| S7 macOS | 3 examples build, start, draw | builds, starts, draws | go for run 1; rest not run (owner decision) | run 51132328465, `25a01f7d5` |

## S1. In-process host

`examples/testhost` runs a view on `TestAppContext` with the production text system and answers the
hook protocol on stdin. `KIRA_POC_HOST=inprocess` selects it.

Checks:

- `specs/grid-copy.spec.ts`, unmodified: 2 of 2 on `window` and `inprocess`.
- `specs/parity.spec.ts`: 29 states, boxes within 1 px, same cell hit at every step; 10 of 10 runs.
- `specs/facade/playwright.config.ts`: 3 of 3 on both hosts, measured when the two bodies were copies and a third test
  compared them. Both scenarios now come from `apps/kira-space/tests/ui/studio/support/gutterScenarios.ts`, which the web
  `slick-grid.spec.ts` runs too; the equality test is gone, two tests remain.

Time per test, `examples/testhost/scripts/time.ts`, both `grid-copy` tests, no cargo or rustc
running. In process: 50 runs, three times, median of the three (load 1.9 to 2.3 on 4 cores):

| Test | Start excluded | Start included |
|---|---|---|
| keyboard copy | 87 ms (p95 105) | 128 ms (p95 148) |
| typed edit | 65 ms (p95 75) | 105 ms (p95 120) |

Window host, one set of 10 runs: keyboard copy 1447 / 2108 ms, typed edit 774 / 1422 ms
(excluded / included).

Picture, `examples/testhost/scripts/picture.ts` (DISPLAY and WAYLAND_DISPLAY unset against an Xvfb
window, 1492x880): 57579 of 1312960 pixels differ by over 8 (4.385 %). Cause: the X11 window draws
text with subpixel antialiasing, the headless one with greyscale. With greyscale forced in both
(temporary diagnostic, not committed) 0 pixels differ. Fallback: visual specs run under Xvfb.

Found while doing it:

- `gpui-base` animations read `Instant::now()`, so `advance_clock` does not drive them. The
  scrollbar fade after a wheel outlasted the 120-frame cap on an idle machine and fit it on a loaded
  one. The host sets reduced motion. P958 specs cannot test widget animation in process.
- The frame-cap error names the command, not the last mark.
- A hook mark on a padded or end-aligned element reported a box 8 to 9 px off (harness, fixed).
  `specs/compare.ts` rerun on the combined tree: no difference (below).
- The example grid's arrow, page and home keys never reached it: the table's deeper bindings took
  them (fixed).

`.evaluate` calls in `apps/kira-space/tests/ui`, by what the callback does (TypeScript AST, one kind
per call, precedence observe, write, geometry, state): 713 calls in 179 files, 156 of them specs.

| Kind | Calls |
|---|---|
| state read | 323 |
| geometry read | 187 |
| write (DOM, scroll, events, globals) | 161 |
| observe (observers, listeners, animation frames) | 35 |
| function passed by name, not classified | 7 |

The facade's element shim is read-only, so it covers the two read kinds only.

## S2. stdio latency

`gridsidecar -stdio` against `examples/testhost/src/bin/stdio_probe.rs`: one reader and one writer
thread, replies awaited on the gpui foreground executor (headless platform). 100,000 rows, dev
profile, 4 cores. Every payload is checked. `stdio_probe <gridsidecar> <db> 100000`.

First set of three runs, no cargo or rustc, load 4.5 (other streams' tests), median, ms:

| Case | Calls per run | p50 | p95 |
|---|---|---|---|
| empty | 2000 | 0.099 | 0.169 |
| count | 2000 | 1.629 | 4.659 |
| page read, 1000 rows (of which Go) | 50 | 5.736 (4.063) | 13.373 (9.634) |
| reply 64 KiB | 50 | 0.175 | 2.075 |
| reply 1 MiB | 50 | 2.119 | 6.759 |
| empty during bulk (582 to 676 MiB) | 2000 or more | 0.270 | 3.178 |

The limit case depends on machine load. Empty during bulk, p95:

| Set | Load | Runs, ms | Median |
|---|---|---|---|
| 1 | 4.4 to 4.6 | 3.80, 1.87, 3.18 | 3.18 (over) |
| 2 | 1.4 to 2.0 | 1.96, 1.89, 2.55 | 1.96 |
| 3 | 1.3 to 2.3, nine runs | 1.02 to 1.19 | 1.07 |

Verdict `go` on the quiet-machine sets; on a busy machine p95 passes 2 ms with bulk in flight. The
socket-pair fallback was not built.

The Go child exits 1 to 4 ms after its client is killed, idle and during bulk. No reply was lost or
mixed in any run.

## S3. Terminal

`alacritty_terminal` 0.26.0 in `examples/terminal`. Verdict `go`; fallback not needed.

Host: `direct` on a private Xvfb (`specs/xvfb.ts`), not the harness window host. Real X window, lavapipe,
scale 2, screenshots possible.

- Checks 1 to 7 pass: `vim` screen equals `tmux capture-pane`, `less`, `claude` v2.1.355 start screen with an
  empty `HOME` (drawn, redrawn on resize, no prompt), colours and wide characters, wrapped selection copy,
  5,000 lines scrollback, bracketed paste, OSC 8 and plain URL (recorded, nothing opened).
- 50 MB, no other cargo or rustc running, load average 2.8 to 3.0: three spec runs of two passes each.
  Largest gap 31 to 46 ms, 1.4 to 1.8 s per 50 MB, key echoed 0 ms after the end, RSS 177 to 194 MiB
  (about 17 MiB growth), history capped at 5,000. In the full spec run afterwards: 65 and 78 ms.
- Same test with other streams building (load average 6.5 to 10 on 4 cores): gaps 58 to 103 ms; two runs
  missed the limit (102, 103 ms). Real hardware is not measured.

Faults and gaps, for the real terminal:
- Box drawing uses font glyphs, taller than the 16 px cell: vertical strokes stick out past corners. Draw
  box glyphs directly, as xterm.js does.
- Cell width is floored to whole device pixels (7.0 px against a 7.2 px advance) to avoid block seams;
  glyph spacing is slightly uneven.
- Not built: cursor blink, unfocused hollow cursor, OSC 52, IME (key events only).
- The PTY starts at 80x24, then resizes; `vim` drops its file message on that signal. Spawn at layout size.

## S4. Mermaid display

`merman` 0.13.1 in `examples/mermaid`. Verdict `go`; fallback not needed.

- `merman` needs its `parity-svg` feature: without it class, state, ER and image diagrams fail with
  `MissingCapability`. Enabled in the spike manifest (326e51b13); `Cargo.lock` unchanged by it.
- Direct dependencies of the two spikes: a9ebde43f (`libc`, `roxmltree`, `serde_json`; no new package).
- Flowchart, sequence, class, state, ER and journey match theme tokens in both themes; a second theme changes
  them; zoom 2 doubles the pixel size; bad input shows the error and source. No label is cut off.
- Sequence lifelines take the border token, signals the text token. Fill pixels are matched within 2, not 8,
  because the default fill is within 8 of the background.
- `<image>`, `feImage` and `<a>` are stripped from rendered SVG; a raw SVG with `<image href="/etc/hostname">`
  is refused, as is any non-fragment `href`. A diagram naming a local image draws an empty node.
- GPUI exposes no usvg option for the sans-serif family (`gpui` 0.3.0 `svg_renderer.rs`), so `font-family` is
  rewritten to Inter in the SVG.

Faults seen:
- Flowchart and ER edge labels sit on black boxes, and default-theme ER attribute rows are near black:
  mermaid's `base` theme darkens `secondaryColor` for them. The web mapping does not override either; not
  compared side by side with the web app.
- The image node's edge stops short of its empty box.
- Journey faces and actor dots keep mermaid's own colours.

## S5. Git graph

Commit `3a9af3193`. Data: `examples/graph/scripts/dump.ts` runs `layoutAppend` and `LayoutStore`. `repo`:
130 real commits (shallow clone), extended to 50,000 rows, 9 lanes, 112 edges over 64 rows. `busy`:
50,000 rows, 12 lanes in every row.

Draw time, median of three runs, 1024x640 at scale 2, lavapipe, load 1.4 to 3.7 on 4 cores. Draw time
excludes present and GPU work.

| Case | repo p50 / p95 ms | busy p50 / p95 ms |
|---|---|---|
| 28 px per frame | 2.85 / 3.51 | 3.34 / 4.81 |
| 456 px per frame | 4.94 / 6.12 | 4.93 / 6.73 |
| jump | 5.41 / 6.89 | 5.66 / 7.40 |
| idle | 1.86 / 2.46 | 2.50 / 3.08 |

RSS 215 to 219 MiB. No fallback.

- Marks: lane, colour, node kind, head and edge count of each visible row equal the dump, on both
  datasets, at the top and after 8 wheel moves. Rows cover the viewport with no gap.
- Picture: `poc/gpui/shots/graph-side.png` (GPUI left). The web side is the web graph's own `planNode` and
  `edgeCommand` in one SVG, drawn by librsvg, not the running app. Layout, columns and colours match.
- Limit: the first 40 rows of this repo are one straight lane, so the pair proves little about curves.
  Merge, curve and stash shapes were checked by eye on the GPUI side only, at deeper scroll positions.

## S6. Windows and global shortcut

Commit `08ba32e37`. `bun test poc/gpui/specs/windows.spec.ts`: 7 pass.

- App menu (keyboard), context menu, dialog, second window, popup: open and close. Escape closes dialog,
  menu and popup, and the main view keeps focus. State shows in both windows. Closing one leaves the other.
- Shortcut: XTEST keys from a second process whose own window has focus; fired once. A second app
  instance shows `failed: ...` and keeps working.
- `PopUp` window kind works. No fallback.
- Not proven: OS window focus after a popup closes (Xvfb has no window manager).
- `global-hotkey`'s X11 backend polls every 50 ms in its own thread. The app has no timer; events wake the
  foreground executor through a channel. macOS uses Carbon.
- macOS registration: not run (owner decision).

## S7. macOS CI build

Run 1: 51132328465 on `25a01f7d5`, success on the second attempt (the first never got a runner).
Artifact `gpui-macos-smoke`.

- Metal toolchain present on `macos-26`, so no `runtime_shaders`.
- Debug build, in order, shared target: `hello` 452 s (42 MB), `grid` 141 s (46 MB), `editor` 71 s (59 MB).
- All three start, show a window, take click and type. Pictures are not blank.
- Logs: `font Inter not installed, using the system font` and the same for `JetBrains Mono`. The harness
  relies on installed fonts.
- Run 2 (51148416213: all examples, `testhost` on `grid-copy.spec.ts`, shortcut registration) was cancelled before a
  runner took it. Owner decision: no more macOS CI runs in this chapter. Terminal, Mermaid, graph, windows, global
  shortcut and testhost were never built on macOS. Workflow and smoke script are removed.
- `939d71966` adds `KIRA_POC_CARGO_FEATURES` to `driver.ts`, used only if a runner lacks the toolchain.
- Not testable here: look, feel and speed on real Apple hardware.

## Combined tree

Streams A, B, C landed; run on Linux under Xvfb, lavapipe.

- `cargo fmt --check`, `cargo clippy --workspace -- -D warnings` (also `--all-targets --features
  grid/bench`), `cargo build --workspace`: pass.
- `grid-copy` 2 of 2 on `window` and `inprocess`; `parity` 1 of 1; facade 3 of 3 on both hosts;
  `terminal` 9; `mermaid` 6; `graph` 2; `windows` 7. All pass.
- `specs/compare.ts`: 613 values, 601 ok, 12 accepted, 0 differ. GPUI pictures pixel-identical.
- macOS smoke script (since removed) on Linux, `build` and `run`: all seven examples ok, shortcut registered, `testhost`
  `grid-copy` ok. No picture and no synthetic key on Linux (no `screencapture`, `osascript`).
- Full pre-commit lint and typecheck: pass. Fixed one type error in `specs/graph.spec.ts`;
  `poc/gpui/specs/tsconfig.json` is in no typecheck script.
- Not rerun: timings (`time.ts`, `stdio_probe`, graph bench, `picture.ts`). Mac run 2 not run (owner decision).

## Effects on later phases

- Bundle Inter and JetBrains Mono in the app and register them at start. Do not rely on installed fonts
  (Mac run 1 had neither).
- Visual specs run under Xvfb (S1 picture).
- The facade's element shim covers reads only (S1).
- Stdio passes 2 ms only on a quiet machine; the socket-pair fallback is not built (S2).
