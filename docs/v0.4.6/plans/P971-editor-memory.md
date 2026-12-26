# P971: memory of a large diff (`kira-editor`)

Read-only investigation, 2026-12-26, tree at `dc754f4456`. Nothing was built or run. Every figure is marked:
measured (by an earlier phase), computed (type size times count) or estimate.

## Answer

Three causes, by size:

1. **Freed heap that stays in the process.** Measured 671 MiB, start-up window 203 MiB, live structures about 172 MiB
   (computed). About 300 MiB is left that no retained structure explains. Likely heap that `prepare` and the
   highlighter freed and glibc kept. Inference, not measured; step 0 below settles it.
2. **Whole-file overlay rebuilt on every drawn frame.** New since the measurement. `DiffView::highlights` hands the
   library every SQL and bracket colour of both files each time the window draws. About 145 MB allocated and freed per
   frame (computed), for some 50 visible lines.
3. **Wide per-line and per-span records** in the vendored `DiffState`: about 122 MB, of which about 98 MB is avoidable.

Fix 2 first: it is certain, small and also costs frame time. Then measure 1. Then narrow 3.

## Existing measurements

| Figure | Value | Source |
|---|---|---|
| `diff-split`, `diff-unified` RSS | 671 to 674 MiB, limit 850 | `docs/architecture/known-open-items.md:9` |
| Same, before span style was boxed | 970 to 980 MiB | `requests-P965.md`, "Editor and diff benches" |
| `editor-small` RSS (13 KB; taken as window baseline) | 203 MiB | same |
| `editor-large` RSS (one 5 MB text) | 444 MiB | same |

- All predate the overlay. The open item was last updated 2026-12-25 11:20; `a0e0540663` added the overlay at 20:25.
  Current RSS is therefore unknown and likely higher, perhaps over the 850 limit. Rerun before trusting 671.
- `requests-P965.md` says the rest is held by vendored `DiffState`, outside `kira-editor`. No longer true: overlay is
  `kira-editor` code.
- `VmRSS` is read after the process goes quiet, so it is not a peak, but includes freed heap the allocator keeps.
- No architecture doc states a memory limit for a diff. Backend refuses blobs over 10 MiB
  (`internal/gitclient/catfile/session.go:20`), so 5 MB per side is a real size and twice that is allowed.

## Input

Bench: two 5 MB SQL texts, `orders.sql` and `orders-next.sql` repeated. "5 MB" is per side, 10.5 MB in all.

| Count | Value |
|---|---|
| Lines | 177,422 + 184,000 = 361,422 |
| Lines over 23 bytes, so with a heap string | 213,187 |
| Syntax spans | about 1.9 million (`KIRA-PATCH.md`) |
| Overlay marks | about 431,000 on about 171,500 lines (rough recount of the scan rules in a script) |
| Aligned pairs, patch lines | about 187,000 and 196,000 (estimate from the edit pattern) |
| Rows shown with folds | about 92,000 (estimate) |

## Bytes held after opening

Computed for 64-bit. `vendor` is `apps/kira-space-gpui/vendor/gpui-component/src/diff`.

| Structure | Bytes each | Count | MB |
|---|---|---|---|
| `SourceLine` (`vendor/document.rs`) | 168 | 361,422 | 60.7 |
| Line text, one `Arc<str>` per long line | about 71 | 213,187 | 15.1 |
| Syntax spans, `(Range<u32>, SyntaxPaint)` (`vendor/presentation.rs`) | 24 | 1.9 M | 45.6 |
| Span line starts, syntax and inline | 4 | 723,000 | 2.9 |
| `FileSide::source`, both sides | - | - | 10.5 |
| `DiffView::original`, `modified` (same text again) | - | - | 10.5 |
| `LinePair` | 40 | 187,000 | 7.5 |
| `PatchLine` | 32 | 196,000 | 6.3 |
| `patch_ixs` | 8 | 361,422 | 2.9 |
| `FileRows` (`vendor/state.rs`) | 16 | 361,422 | 5.8 |
| `DisplayRow` | 48 | 92,000 | 4.4 |
| List heights (`gpui` `SumTree`) | about 50 | 92,000 | 5 |
| `DiffView::shown` | 16 | 196,000 | 3.1 |
| **Sum when measured** | | | **about 180 (172 MiB)** |
| `DiffView::inked`, added since | 40 | 431,000 | 17.3 |
| **Sum now** | | | **about 198 (188 MiB)** |

671 less 203 less 172 leaves 296 MiB. Not retained by any field of `DiffView` or `DiffState`.

### What `prepare` and the highlighter allocate and free

All on background threads, each with its own glibc arena, mostly as many small blocks:

- unified patch text (about 6 MB) and `similar`'s line tables;
- one tree-sitter tree and one rope per side (size not measured);
- capture list, about 0.95 million items of 40 bytes: 38 MB per side;
- `Vec<Vec<span>>`, one growing vector per line: about 30 MB per side (estimate), then copied flat.

glibc returns memory only from the top of an arena. Blocks that live on, such as line strings, pin what is under them.

## Bytes per frame

`kira-editor/src/diff/mod.rs`: `render` calls `highlights`, which maps all of `inked` (and every find hit) into
`DiffSpanHighlight`s. `Diff::span_highlights` then indexes them in a `HashMap` by line.

| Step | Computation | MB |
|---|---|---|
| `Vec<DiffSpanHighlight>` | 104 bytes x 431,000 | 45 |
| One `Vec` per marked line, room for 4 or 8 | 432 bytes x 153,000, 848 x 18,500 | 82 |
| `HashMap` table | 262,144 slots x 65 bytes | 17 |
| **Total** | | **about 144** |

- Nothing in `kira-space-gpui/crates` uses `.cached(..)`, so `gpui` renders this view on every drawn frame: scroll,
  hover, caret and any other change in the window.
- 431,000 hashed inserts and about 190,000 allocations per frame cost far more than a 16 ms frame allows (estimate; no
  bench times a drawn diff frame).
- Only languages with an overlay pay: SQL, JavaScript, YAML, Markdown. JSON, XML, text, Mongo and Redis have none.
- Find has the same shape in every language: one letter in 5 MB gives hundreds of thousands of hits per frame. The
  plain editor had this and fixed it (`3c3184064f`, decorate only matches near the view).

## Old web editor, same input

No measurement of a 5 MB diff exists in `docs/PERF.md` or `docs/history/`. From Monaco 0.58 source:

- 5 MB and 184,000 lines are under its large-file limits (20 MB, 300,000 lines), so it does highlight them, on idle time.
- It holds text once per side as a string buffer plus 4 bytes per line, and 8 bytes per token in one array per line.
- Visible lines alone get rendered, decorated and turned into strings. That is the difference that matters.
- Its worker keeps a second copy of both texts as line arrays.

Estimate: 100 to 130 MB for the diff on top of the app. Ours is about 190 MB live and about 470 MiB in RSS.
For scale, a blank web-app window summed 616 MiB RSS across its processes on Linux (`docs/PERF.md` 2.3). So the GPUI
app starts far lower and a single large diff uses up the gain.

## Options

| | Change | Where | Saves | Size | Risk |
|---|---|---|---|---|---|
| A | Library asks for one line's highlights as it draws the line; `inked` and `hits` indexed by line | `kira-editor`, one vendored hook | about 144 MB per frame, and its frame time; 12 MB held if `Inked` shrinks to 12 bytes | about 120 lines | Low |
| B | Return freed heap once highlighting lands (`malloc_trim` on glibc) | `kira-editor` or `kira-core` | up to about 300 MiB RSS, only if step 0 confirms | about 20 lines | Low; Linux only |
| C | `SourceLine` keeps offsets, line number and counterpart as `u32`; strings made for drawn lines | vendored `document.rs` and readers | about 68 MB | about 200 lines | Medium: `text()` and `display()` return references today, tabs and chunks move to draw time |
| D | Span as `u32` start, `u16` length, `u16` paint index; application styles in a side table | vendored `presentation.rs` | about 30 MB | about 60 lines | Low; clamp lines over 65,535 bytes |
| E | Build flat span list by counting, no vector per line | vendored `presentation.rs` | about 30 MB peak per side; less left behind for B | about 50 lines | Low |
| F | `u32` in pairs, patch lines and row maps | vendored `document.rs`, `state.rs` | about 16 MB | about 150 lines | Low |
| G | No highlighting above a size | `kira-editor` | about 50 MB held and the parse peak | about 10 lines | Behaviour change: web highlights here |
| H | Keep the syntax tree, query visible lines only | vendored | unclear: trades 46 MB of spans for two live trees | large | High |

## Recommendation

Do step 0, A, then D and E together, then C. B if step 0 says so. Decline F for now, and G and H.

0. **Measure.** `kira-bench`: emit heap in use and heap free (`mallinfo2`, glibc) beside `rss_mib`, and time drawn
   frames of the open diff under scroll. Run `scripts/bench-gpui.sh diff-split diff-unified` on the current tip for a
   true baseline. Free heap near 300 MiB confirms cause 1. If heap in use is high instead, a retained owner was missed:
   stop and find it before B.
1. **A.** Add `Diff::line_span_highlights(Fn(&DiffLinePosition) -> Vec<DiffSpanHighlight>)`, shaped like the vendored
   `line_number_content`. `inked` and `hits` are ordered or can be, so a line is a `partition_point`. The current find
   match keeps its own fill. Row in `KIRA-PATCH.md`.
2. **D and E**, then **C.** Existing vendored tests cover tabs, chunks, selection and copy; keep them green.
3. **B** when confirmed: one call after highlighting lands, not per frame. macOS has another allocator, so measure
   there before claiming a gain. Check for an existing safe wrapper; new `unsafe` needs its own review.
4. Lower `rss_mib` in `bench/limits.json` to the new median plus the usual margin, add a limit on the drawn frame, and
   update or delete the known open item.

Expected result: live structures from about 198 MB to about 88 MB. RSS about 290 MiB if freed heap goes back, about
590 MiB if it does not. Both are projections. F takes live structures to about 72 MB if still wanted.

## Reuse search

- `docs/architecture/primitives.md`: "Code editor and diff (GPUI)" names `kira-editor` as sole owner; extend it. "The web
  Monaco's colours" names `monaco::marks` and `monaco::lay`; keep `marks`, change only how the diff stores its result.
- `codegraph_explore`: `DiffView` has seven callers outside `kira-editor` (review, ADE port, API compare, config sync, LLM
  settings, data grid preview, cell editor); all go through `new` or `set_texts`, so no option changes a caller.
  `Editor::decorate` already limits work to lines near the view; A brings the same rule to the diff. Its code reads
  the input widget's row range, which the diff does not have, so the rule carries over and the function does not.
- `scripts/dedup/families.ts`: family `diff` covers hand-rolled diffing, `monaco-edit-keys` web editors. Neither covers
  this; no new family, one owner.
- No new dependency. A process-wide allocator such as `mimalloc` is declined until step 0: it changes every figure
  in `limits.json` for one case.

## Step 0 results

Measured 2026-12-26 on `978afd79df` (step A in) plus the bench-only change that adds these figures.

Method: `KIRA_BENCH_RUNS=5 sh scripts/bench-gpui.sh editor-small diff-split diff-unified`, release, Xvfb
(software rendering) at 1280x800, 4 cores of a 2.3 GHz Xeon, 15 GB. Release built before the run. The run
held the build gate, so no gated compile ran beside it; no other process was stopped. 1-minute load at run
start: `editor-small` 4.9 to 5.3, `diff-split` run 1 4.9 and runs 2 to 5 0.6 to 1.2, `diff-unified` 0.4 to 1.0.
Medians of 5; open figures include the `--idle` run (6).

- Heap in use: glibc `mallinfo2` `uordblks + hblkhd`, all arenas. Heap free: `fordblks`.
- Frame time: `gpui` draw duration (not presentation), 600 frames after 60 warm-up, per scroll motion. The
  bench first asserts the wheel moves the diff.
- After trim: `malloc_trim(0)`, called by the bench only.

| MiB | `editor-small` | `diff-split` | `diff-unified` |
|---|---|---|---|
| RSS, open | 203.0 | 678.7 | 678.6 |
| Heap in use, open | 88.5 | 295.3 | 292.8 |
| Heap free, open | 4.4 | 272.1 | 274.8 |
| RSS, after scroll | - | 683.0 | 680.9 |
| Heap in use, after scroll | - | 298.7 | 296.1 |
| RSS, after trim | - | 436.2 | 431.8 |

| Draw ms, p50 / p95 | `diff-split` | `diff-unified` |
|---|---|---|
| 28 px per frame | 5.9 / 6.4 | 4.4 / 4.7 |
| 456 px per frame | 7.1 / 7.8 | 5.1 / 5.6 |
| Jump 1/600 of the list per frame | 7.5 / 8.1 | 5.8 / 6.4 |
| Idle repaint | 6.0 / 6.8 | 4.4 / 4.7 |

Open: settled 5.72 s split, 5.67 s unified; longest UI block 113 ms; no draws in 10 idle seconds. All within
`bench/limits.json`. Diff open RSS ranges 665 to 697 MiB.

Reading:

- Cause 1 confirmed. About 272 MiB of heap is free but kept. Trimming returns about 245 MiB of RSS, so step B
  is worth doing. Heap free does not drop after a trim: `fordblks` counts released pages too.
- The diff holds about 207 MiB of live heap over `editor-small` (295.3 less 88.5). The computed estimate was
  about 188 MiB. Close enough: no sign of a large missed owner.
- Against earlier figures: RSS was 671 to 674 MiB before the overlay, now 679 MiB. `editor-small` stays at
  203 MiB.
- Frames are under 16 ms in every motion. No frame figure exists from before step A, so A's gain is not measured.

## Step B results

Measured 2026-12-26, same machine, command (`KIRA_BENCH_RUNS=5`, release) and definitions as step 0.
Before is the tip without the change (`5569563aa2`), after is with it. Medians of 5; open figures include
the `--idle` run (6). The last row of the first table is the bench's own `malloc_trim`, the control: what
it returns there is what the app left behind.

The release is `kira_core::heap::release_freed`, called once by `DiffView` for texts over 256 KiB, when the
library's highlighting is in (`DiffState::is_presented`).

A first version released at that point and returned only about 75 MiB (RSS 610 split, 618 unified).
`SyntaxHighlighter` hands its trees to a background drop thread, and heap in use still fell from 459 to
296 MB after that trim. The release now queues behind those drops (`highlighter::after_tree_drops`).
The trim itself took 2.2 ms (one sample), off the UI thread.

| MiB | split before | split after | unified before | unified after |
|---|---|---|---|---|
| RSS, open | 689.1 | 431.5 | 670.8 | 427.4 |
| Heap in use, open | 295.3 | 295.3 | 292.8 | 292.8 |
| Heap free, open | 280.5 | 272.1 | 261.7 | 274.7 |
| RSS, after scroll | 684.2 | 437.8 | 669.8 | 433.6 |
| RSS, after bench trim | 438.0 | 435.4 | 443.2 | 431.3 |

`editor-small` RSS: 204.0 before, 203.8 after. Heap free still counts released pages.

| Draw ms, p50 / p95 | split before | split after | unified before | unified after |
|---|---|---|---|---|
| 28 px per frame | 6.6 / 10.1 | 6.1 / 8.6 | 4.3 / 4.7 | 4.0 / 4.8 |
| 456 px per frame | 9.2 / 14.3 | 7.2 / 9.3 | 5.0 / 5.5 | 4.3 / 5.2 |
| Jump 1/600 of the list per frame | 8.9 / 12.9 | 7.5 / 11.0 | 5.9 / 6.9 | 5.3 / 6.0 |
| Idle repaint | 6.5 / 9.4 | 6.2 / 8.5 | 4.4 / 5.9 | 3.8 / 4.5 |

Open: settled 6.23 to 5.87 s split, 5.78 to 5.67 s unified; longest UI block 141 to 117 ms split, 118 to
111 ms unified; no draws in 10 idle seconds. All within `bench/limits.json`.

1-minute load, sampled every 10 s: before, 10.7 during `diff-split` run 2, falling to 1 to 2.5 for runs 4
and 5, and 0.4 to 3.5 for `diff-unified`; after, up to 2.3 in `diff-split` run 1, else 0.2 to 1.3. The
higher frame times before are load, so no frame gain is claimed, only no measurable cost.

Not done: `limits.json` `rss_mib` stays 850; live structures (options C, D, E) are unchanged; macOS
releases nothing and is unmeasured.

## Not verified

- Frame time before step A.
- Tree-sitter tree size, list height size, and every row marked estimate.
- Behaviour on macOS.
- `editor-large` at 444 MiB for one text is likely the same freed-heap effect plus a live tree. Not examined.

## Step D, E and C results

Measured 2026-12-26, same machine, command (`KIRA_BENCH_RUNS=5`, release) and definitions as step 0, with
`peak_rss_mib` (`VmHWM`) added. Four runs in a row, each on the step before it. Medians of 5; open figures
include the `--idle` run (6).

| `diff-split` / `diff-unified` | before | D | E | C |
|---|---|---|---|---|
| Heap in use, open, MiB | 295.3 / 292.7 | 266.4 / 263.9 | 266.8 / 264.3 | 207.2 / 204.0 |
| RSS, open, MiB | 432.6 / 428.2 | 389.0 / 385.8 | 394.6 / 391.8 | 331.3 / 327.5 |
| Peak RSS, open, MiB | 693.8 / 696.1 | 663.5 / 641.3 | 645.7 / 654.8 | 589.5 / 586.2 |
| Settled, s | 6.02 / 5.73 | 5.97 / 5.72 | 5.63 / 5.55 | 5.32 / 5.57 |
| Longest UI block, ms | 117 / 113 | 113 / 113 | 112 / 109 | 112 / 108 |

Draw p50 stays at 3.8 to 7.8 ms and p95 at 4.5 to 10.8 ms over every scroll motion of all four runs; no
step costs frame time. 1-minute load, sampled every 10 s: median 0.8 to 1.5 per run, peaks 4.1 to 13.
`editor-small` RSS stays at 203 MiB. Its settle time read 290 ms in the C run and 162 ms when the same
binary was rerun alone, so that was load.

- D kept. A span is 8 bytes, from 24: 29 MiB less live heap, as computed. Lines over 65,535 bytes get no
  syntax spans; the app's limit is the library's 1,000.
- E kept, with a smaller gain than projected. It leaves live heap unchanged, as intended. Peak RSS fell 18
  MiB split and rose 14 unified, within the runs' spread (630 to 675), against about 30 MB per side
  projected. It settles 0.2 to 0.3 s sooner, and it removes some 720,000 vector headers and one
  allocation per highlighted line, for a few dozen lines of code.
- C kept. 60 MiB less live heap, 64 MiB less RSS, 56 to 69 MiB lower peak. A line is 24 bytes, not the 20
  projected: hunk headers may number lines past `u32`, which the parser's tests cover. Only a line over one
  512 byte run keeps its expanded text and chunks.
- `limits.json`: `rss_mib` of both diff subjects 850 to 430 (median plus about 30%), and a new
  `draw_p50_ms` limit of 16 on both.

In all, live heap fell by 89 MiB, RSS by 101 MiB and the peak by 104 to 110 MiB. The diff holds about 117
MiB over `editor-small`, against about 88 MB projected. Not done: F (`u32` pairs, patch lines and row maps,
about 16 MB, declined above) and the narrower `Inked` that A mentions.

The vendored diff tests do not run from the workspace (the crate is no member, and its test build reads
files this copy does not carry). They were run once with the crate added as a member for the run and those
reads stubbed: 84 passed, after one row-height expectation was brought in line with the 1.5 row patch.
