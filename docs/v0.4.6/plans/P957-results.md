# P957 results

Rules: `P957.md`, "Go/no-go rules". One row per spike; verdict is `go`, `fallback` or `no-go`.

## Gate

| Spike | Number | Limit | Verdict | Evidence |
|---|---|---|---|---|
| S1 host | copy spec green; parity 29 states; median 87 ms (start excluded), 128 ms (included) | specs, parity, median under 300 ms | go | 35ee3f5e2, fcb75d043 |
| S1 picture | 4.385 % | over 8 per channel on under 0.5 % of pixels | fallback | c61d8e423 |
| S1 facade | 3 of 3 on both hosts | two bodies unchanged | go | 3ebdae423 |
| S2 stdio | empty p95 0.18 ms idle, 1.07 ms during bulk (quiet machine) | p95 at most 2 ms | go | 40add9977 |
| S3 terminal | | all checks | | |
| S4 Mermaid | | colour and theme | | |
| S5 graph | | p50 at most 16 ms | | |
| S6 shortcut | | fires on X11, registers on macOS | | |
| S7 macOS | | builds, starts, draws | | |

## S1. In-process host

`examples/testhost` runs a view on `TestAppContext` with the production text system and answers the
hook protocol on stdin. `KIRA_POC_HOST=inprocess` selects it.

Checks:

- `specs/grid-copy.spec.ts`, unmodified: 2 of 2 on `window` and `inprocess`.
- `specs/parity.spec.ts`: 29 states, boxes within 1 px, same cell hit at every step; 10 of 10 runs.
- `specs/facade/playwright.config.ts`: 3 of 3 on both hosts. One test compares both copied bodies with
  `tests/ui/studio/slick-grid.spec.ts`; only imports differ.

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
  `specs/compare.ts` was not rerun after the fix.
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

## S4. Mermaid display

## S5. Git graph

## S6. Windows and global shortcut

## S7. macOS CI build

## Effects on later phases
