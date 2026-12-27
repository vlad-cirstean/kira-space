# P971 delta review, second round

- Base: `4a5d98e4df`, tip the previous delta and duplication reviews were pinned at.
- Tip: `bbb5f09b90`.
- Scope: `git diff 4a5d98e4df bbb5f09b90 -- ':!docs'`, one-hop callers, `open-items.md`. Look dumps under
  `tests/visual/__gpui__` not opened one by one. P969 Part 2 and P970 leftover work in progress left for a second read.
- Method: read diff and source, `codegraph_explore` for callers and reuse, titles of removed tests compared by script with
  the current specs and with `P968-web-tests.md`. No build, lint or test run: findings come from code reading, none is
  reproduced by a run.
- Counts: High 0, Medium 1, Low 5.

## Medium

### M1. Selection stays on row numbers after a save that removes rows

- Dimension: correctness.
- Where: `apps/kira-space-gpui/crates/kira-data/src/grid.rs:324-340` (`show`), `committed` and `reload_after_mutation` in
  `grid/edit.rs`, `selected_rows` in `grid/tools.rs:552`, `replace_source` in
  `apps/kira-space-gpui/crates/kira-grid/src/view.rs:264`.
- Fact: a read of the same page now calls `redraw(true)`, which keeps the selection. The selection holds row numbers, not
  keys. `replace_source` drops it only when a number is past the end. At base every read cleared it.
- Scenario: select row 3 in the gutter, press Delete, save. Page reads again, record of row 3 is gone, old row 4 is now
  row 3 and is selected. A second Delete stages that record, which user never picked. Refresh after another client
  inserted or deleted a row above does the same. Row stays highlighted and needs a save, so loss is not silent.
- Test gap: `grid-edit-keys.spec.ts` "a refresh of the same page keeps the selection" reads identical rows only.
- Fix: carry selection over by primary key (`RowIndex` knows it) through `Selection::map_rows`, dropping rows not found.
  Without a key, or as smallest fix, clear it after a mutation. Extend spec with a save that deletes the selected row.

## Low

### L1. CPU limit of terminal spec passes when CPU time cannot be read

- Dimension: correctness (test claim).
- Where: `apps/kira-space-gpui/crates/kira-testhost/src/real.rs:40-44`, `apps/kira-space-gpui/specs/terminal.spec.ts:397-398`.
- Fact: frame gap limit went from 100 to 150 ms on a software GPU. New `maxBusyMs <= 100` is what makes up for it.
  `thread_cpu()` returns 0 when `/proc/thread-self/schedstat` is missing or does not parse.
- Scenario: a kernel or container without that file reports `maxBusyMs` 0. Spec passes with a 140 ms stall of the app's own
  work, which old limit caught.
- Fix: read `clock_gettime(CLOCK_THREAD_CPUTIME_ID)`, or fail the host when the file cannot be read.

### L2. `ReportPlatform` has no caller

- Dimension: maintainability.
- Where: `internal/startupfail/report.go:155`, `step.go:32`, `classify.go:147`, `classify_test.go:42,76`.
- Fact: its caller was the error handler of removed `apps/kira-space/main.go`. Only the package and its test name the step.
- Fix: delete method, step, its classify arm and test rows.

### L3. Spec lock still tells a developer to add `@web`

- Dimension: maintainability.
- Where: `scripts/checks/specNeutral.ts:287`, `scripts/checks/webTag.ts:1`.
- Scenario: a new spec calls a raw web API. Message says "tag it @web". No browser suite runs that tag any more and the lock
  allows none, so developer follows it into a second failure. `webTag.ts` comment says GPUI config leaves tagged tests out;
  its `grepInvert` holds pending tests only.
- Fix: message names helper route only. Correct comment.

### L4. Wails styling left in shared theme

- Dimension: maintainability.
- Where: `packages/theme/src/tailwind-core.css:177-183`, `packages/theme/src/components/ui/button/index.ts:37`,
  `scripts/check-theme-classes.sh:246`.
- Fact: `wails-drag` and `wails-no-drag` set a property only the Wails window read. Phone app is the one consumer left.
- Fix: remove both utilities, the class on the button and the class in the check, in one commit.

### L5. Comments the removal left wrong

- Dimension: maintainability. One pass, no behaviour.
- `apps/kira-space/internal/bridge/http.go:43`: sentence starts in lower case after the replace.
- `internal/shell/openwindow.go:10,90`: name `ReopenWindows`, gone.
- `apps/kira-space/internal/adapterhost/golden_frames_test.go:15`: names TS decoder spec, gone. Reader is
  `apps/kira-space-gpui/crates/kira-wire/tests/frames.rs`.
- `.github/workflows/pr.yml:28`: step name cites `main.go`; embed is in `apps/kira-space/frontend/mobileassets.go`.
- `apps/kira-space-gpui/crates/kira-grid/src/drag.rs:92`: "has no head" does not fit code below it; say what it does.

## Dimensions

- Architecture and security: no real security finding. Removal left L2 to L5. Backend bridge, packaging and release scripts,
  hooks and CI jobs still have what they call.
- Correctness: M1, L1.
- Performance: nothing real.
- Duplication: nothing real. New seams (`Boxes`, `ColumnSizes`, `FindField`, `follow_host`, `side_sheet`, `each_second`,
  `redraw_while`, `routed_prompt`, `view_checkbox`, `clipped_tip`, `tipped`, `refresh_button`, `remove_button`, `Needle`,
  `Query::open`) each have a `primitives.md` row. `codegraph_explore` on them showed no parallel copy.

## Checked, no finding

- Removed specs: each removed `@web` title has a row in `P968-web-tests.md`.
- "a masked column shows redacted in the raw view and the result" (`e2e-db-select-chain.spec.ts`) went without a row. Masks
  now apply to browsing only, and `dbmcp-preview.spec.ts` checks redacted cells and raw text on a held browse. Claim held.
- Guard N11 dropped: Rust tests in `kira-app/src/menu.rs` and `kira-core/src/shortcuts/mod.rs` hold the chord claims.
- Grid page turn with row filter on: scan resets first, so old selection is not carried to the new page.
- Stale names in `check-ui-primitives.sh`, Wails and `tests/e2e-real` text in docs and `scripts/demo-dbs/README.md`: already
  in P970 B1 to B5.
