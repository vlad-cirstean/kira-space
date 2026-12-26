# P971 final delta review, part B: GPUI app

- Base: `71cf99906e` (added `review-p971-wire.md`). Tip: `1ab2aca7c1`. Scope: `apps/kira-space-gpui`, 55 files,
  +2176 -269.
- Parity fixes not pushed at review time are not covered. A second pass starts from the tip above.
- Method: read diff and source, `codegraph_explore` for callers and reuse. CodeGraph index was stale for changed files,
  so those were read directly. No build, lint or test run: no finding is reproduced by a run.
- Counts: High 1, Medium 4, Low 4.
- Duplication: no new finding. `side_sheet`, `claim_tab` and the routed prompt have `primitives.md` rows. Findings of
  `review-p971-duplication-gpui.md` are not repeated.
- Paths below are under `apps/kira-space-gpui/crates`.

## High

### H1. Line edit on non-ASCII text can panic the app

- Dimension: correctness.
- Where: `kira-editor/src/view.rs:564` (`mark_around`), `kira-editor/src/edit.rs:277` (`occurrences`).
- Fact: `Editor::edit` (`view.rs:1301`) calls `set_selected_range` first, so state's notify is queued before `replace`
  emits Change. The observer then runs `mark_around` with the new selection and the old `self.text`. Guard checks that
  `start` is a char boundary and `end <= len`, not that `end` is a char boundary. `&text[held]` panics.
- Scenario: text `ab\nxé`, select `ab`, run Copy Line Down. New selection is 3..5; byte 5 of the old text is inside `é`.
  Any key edit that leaves a selection (copy, move, comment) can hit it.
- Fix: never mark from stale text: read the text from state, or skip until `on_input` refreshed it. Also use
  `text.get(held)`.

## Medium

### M1. Select All Occurrences picks parts of other words

- Dimension: correctness.
- Where: `kira-editor/src/view.rs:769`.
- Fact: with no selection it takes the caret word but matches with plain `match_indices`. Marks from `occurrences` cover
  whole words only, as Monaco does.
- Scenario: caret in `id`, text also has `idx` and `valid`. Only whole `id` is lit, but all are selected. Typing rewrites
  the other names.
- Fix: share the whole-word filter of `occurrences`, without its 500 cap. `add_next` (`view.rs:1380`) has the same
  fault from before the base; fix with it.

### M2. Select All Occurrences is quadratic

- Dimension: performance.
- Where: `kira-editor/src/view.rs:783`.
- Fact: one `add_selection` per match; each scans and merges all selections and notifies. No cap.
- Scenario: select one common character in a large file. Tens of thousands of matches block the UI thread.
- Fix: one `set_selections` call with all ranges.

### M3. Cut with several carets removes one line only

- Dimension: correctness.
- Where: `kira-editor/src/view.rs:709`.
- Fact: `take_line` copies the line of every caret. `edit(delete_lines)` deletes the active caret's line and drops the
  other carets.
- Scenario: carets on lines 1, 3 and 5, nothing selected, Cut. Clipboard holds three lines, document lost one. Pasting
  elsewhere duplicates two lines.
- Fix: delete the lines of all carets in one undo step.

### M4. Gutter drag runs the scroll timer inside the grid and moves it sideways

- Dimension: performance, correctness.
- Where: `kira-grid/src/drag.rs:45,95`.
- Fact: `past_edge` measures x from `GUTTER`, so a pointer on the gutter counts as outside. The 50 ms `Interval` runs for
  the whole row drag. Each tick selects again and calls `reveal` with `first_shown()`, the partly hidden first column.
- Scenario: scroll right by half a column, drag over row numbers. Grid jumps left to that column's start with no pointer
  outside the body, and redraws 20 times a second.
- Fix: for `Selection::Rows` count only `dy` as outside, and reveal the row without a column.

## Low

### L1. Blame hover box stays after its line scrolls away

- Where: `kira-editor/src/view.rs:934`.
- Fact: early returns of `blame_layer` (line not laid out or outside area) leave `blame_at` set.
- Scenario: scroll the caret line out of view, hover the old spot. Blame card shows over unrelated text.
- Fix: clear `blame_at` and notify on those returns.

### L2. F3 does nothing in a diff

- Where: `kira-editor/src/view.rs:231`, `kira-editor/src/diff/mod.rs:996`.
- Fact: `init` binds `FindNext` and `FindPrevious` in the diff context. `DiffView` has no handler for either.
- Scenario: open find in a diff, focus the diff, press F3. No match step.
- Fix: handle both in `DiffView`.

### L3. Doc comment on wrong function

- Where: `kira-editor/src/view.rs:684`.
- Fact: "The carets, where nothing is selected." sits on `held_or_word`; it describes `bare_carets`.

### L4. Delete Line and Copy Line act on one caret

- Where: `kira-editor/src/view.rs:750`.
- Fact: both go through `edit`, which uses the active selection only and drops the other carets.
- Scenario: three carets, Delete Line. One line goes, two carets vanish. Monaco acts on each.
- Fix: same multi-caret path as M3.

## Open question, not counted

- `kira-data/src/grid.rs:327`: re-reading the same page keeps the selection by row index. After a committed delete, or a
  write by someone else, the index holds another record, so a following Delete Row stages that one (visible, not
  committed). No reset was found in the web grid either, so this looks like deliberate parity. Decide if it is wanted.

## Not verified

- Whether focusable header children lose Tab through the grid's `claim_tab` context.
- Whether undo and redo can also reach H1.
