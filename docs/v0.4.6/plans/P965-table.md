# P965 table: selectable, resizable table and kira-data rows

Goal 3 of the goals audit: every list draws on shared blocks. Stream rows, key-value rows, console
key-value rows and the document head line still build their own boxes in `kira-data`.

Paths: `G` = `apps/kira-space-gpui/crates`. Planned against `d74033b1f5`.

## Finding that shapes the plan

`G/kira-ui/src/table.rs` already owns the table, with `table_head` and `table_line` for virtual
lists. `kira-data` skips them because they lack: column resize, dividers and rules, head height,
foreground titles, cell fill, cell press, cell line height. So the plan extends `table.rs`. No second
table.

Document list has no columns: one head line per document over a tree of variable height. Its head
goes to `list_row`, not to the table.

## Scope

In:

- `table.rs`: list table with resizable columns and pressable cells.
- Stream head and rows, key-value head and rows, console key-value rows onto it.
- Document head line onto `list_row`.
- Keyboard specs: rows, column grip, stream value cells.

Out:

- `G/kira-data/src/proof/step.rs` entries: already on `list_row` with `roving`.
- `G/kira-git/src/columns.rs` handles: overlay over a painted graph, reverse sign.
- `G/kira-shell/src/approvals/kinds.rs` grid grip: maximum and double-click fit. Both stay in
  `family.gpui-hand-grip` baseline (2).
- `G/kira-grid`.
- Arrow keys selecting a stream or key-value row. See Risks.

## Reuse search

Read: `docs/architecture/primitives.md`, `scripts/dedup/families.ts`. Run: `codegraph_explore` on each
owner below.

| Owner | Does | Verdict |
|---|---|---|
| `kira_ui::table` (`table.rs`) | Columns, slots, dividers, gutter, cells, row fill; `table_head`, `table_line` for virtual lists | Extend. Callers `kira-ops/src/docker/overview.rs:450,565` and gallery keep look and signature |
| `kira_ui::table::column_heads` | Head box for hand-built head cells | Its `kira-data` callers go. `kira-shell/src/operations/detail.rs:661` and gallery stay |
| `kira_ui::panel::resize_grip` | Focusable splitter; Left, Right, Home, drag | Reuse unchanged. `table.rs` calls it |
| `kira_ui::list::virtual_list` | Drawn window, `ListHandle`, roving row focus, one key handler | Reuse unchanged through `paged::row_list` |
| `kira-data` `paged::row_list`, `RowStop`, `RowActs` | Page rows over `virtual_list` | Reuse unchanged |
| `kira_ui::list_row`, `RowLook` | One row: leading, body, meta, actions, ground, ring, rule | Fits document head. No columns or head, so not for cell rows |
| `kira_ui::row_editor` | Stops a press inside an inline editor | No fit: no row here edits inline |
| `kira_ui::list_box` | Short bordered list with maximum height | No fit: draws every row; no columns, head or window |
| `forms/field_table.rs` | Name and value inputs | No fit: editable |
| `kira_grid::GridView` | Canvas grid, rectangular selection, editing | No fit: focus sits on the grid, not on a row. Specs need one focused `role=option` per row, badges and test ids inside cells |
| Vendored `gpui-component` `DataTable`, `TableState` | Virtual table, drag resize | Declined, below |

`DataTable` declined on named requirements:

- Resize band (`table/state.rs` `render_resize_handle`, `resize_handle_band`) is drag only: no focus
  handle, no keys. Web grip is a focusable separator with Left, Right, Home.
- Table holds focus and selects as arrows move. Specs need each row to hold focus with a roving
  `tabindex`, Space to select, and each stream cell to be a Tab stop.
- It binds its own up, down, Home and End. `gpui-list-keys` allows one owner of list keys.

Guards today: `gpui-table-head`, `gpui-table-head-fn`, `gpui-hand-row`, `gpui-hand-press`,
`gpui-hand-grip`, `gpui-list-keys`. None matches a head built from `column_heads()` plus local cells.
Step 6 adds that.

## Design

### `kira_ui::table`, additive

Names are proposals; behaviour is fixed.

1. `list_table(columns) -> ListTable`: columns plus look, shared by head and rows. `head()` and
   `line(id, cells, selected)`. `table_head` and `table_line` become calls to it with today's
   defaults, so slots, head and fill keep one implementation.
   - `.dividers()`: right hairline per cell, last one included (web `border-r`), through `Slot`.
   - `.ruled()`: bottom hairline under head and rows.
   - `.head_height(Height)`: default today's row height.
   - `.strong_heads()`: title ink `FG`. Default stays `FG_MUTED`.
   - Gutter column keeps an empty, unfilled head cell, as today.
2. `Cell`, additive:
   - `.ground(Colour)`: cell fill. Used for a find match. It wins over row hover and selection.
   - `.line(f32)`: cell box as tall as one line, centred in its row.
   - `.on_press(focus, press)`: Tab stop pressed by click, Enter or Space, with focus ring. Built on
     `pressable`, as `TableRow` press is. Mark carries the focus. Enter and Space stop there and never
     reach the list keys.
   - `.gap(Space)` or an element cell for badge beside text: writer picks the smaller diff.
3. `TableColumn::sized(ColumnGrip)`: head draws `resize_grip` in that cell, with mark, focus,
   `valuenow` and `valuemin`. Test id and label come from the caller.
4. `ColumnSizes` in new `G/kira-ui/src/table/sizes.rs` (`table.rs` stays: guards name that path):
   - Holds per column: id, default width, minimum, focus handle; plus stored widths by id.
   - `width(id)`, `step(id, by)`, `drag(event)`, `widths()` for saving. Clamps to minimum. Rounds a
     dragged width.
   - Drag start is the summed width of earlier columns, gutter included, read from the same columns
     the head draws.
   - Drag payload names its table as well as its column: `on_drag_move` fires for every listener of
     that payload type, so two open streams must not share one.
   - Saves once per step and once on drop, never per pixel.
   - Replaces `StreamView::{widths, grips, drag_column, step_column, width}` and `Resizing`.

Values come from `scale.rs`: `NUMBER_GUTTER_W`, `KEY_FIELD_W`, `CONSOLE_FIELD_W`,
`STREAM_COLUMN_WIDTHS`, `STREAM_COLUMN_MIN_W`, `STREAM_CELL_LINE`, `STREAM_BODY_LINE`,
`COLUMN_KEY_STEP`. No new pixel value.

One column only may grow: a virtual list measures a row unbounded, and two growing columns split
their content (note in `docker/overview.rs`). Stream grows body; key-value grows value.

### `kira-data`

| Now | After |
|---|---|
| `keyvalue/rows.rs` `cell`, `celled`, `option_row`, `header` | Deleted. Columns gutter, field, value; `list_table` |
| `stream/rows.rs` `head_cell`, `header`, `drag_column`, `step_column`, `Resizing` | Deleted. Columns gutter, four sized, body; `ColumnSizes` |
| `console/view/keyvalue.rs` `cell`, `option_row` | `line` over field and value, no head |
| `paged::found` | Returns the cell with match fill and ink; one owner of match colours |
| `doc_list.rs` head box | `list_row` with a `RowLook` |

`shown_text` and `value_column` stay. `row_list` stays the bridge: `RowStop::mark` keeps adding focus
and `tabindex` to a line, and the host keeps option role and `selected` on it.

Kept exactly:

- Test ids: `stream-table`, `virtual-list`, `stream-row`, `stream-row-option`, `stream-key`,
  `stream-timestamp`, `stream-headers`, `stream-attrs`, `stream-body`, `stream-body-null`,
  `stream-key-binary`, `stream-body-binary`, `stream-truncated`, `stream-column-resize-<name>`,
  `keyvalue-list`, `keyvalue-row`, `keyvalue-field`, `keyvalue-value`, `keyvalue-truncated`,
  `console-result-kv-row`, `document-head` and everything inside it.
- `data-row-index`, `data-row`, `data-nav-key`, `tabindex`, `aria-selected`, `aria-valuenow`,
  `data-class="font-data"`, tombstone label of `stream-body`.
- Saved tab state: `columnWidths` as name to number.
- `keyvalue-list` keeps its scrollbar gutter.

Web marks missing today, added here: `data-col` on stream cells, `aria-valuemin` 40 on grips. Stream
head height becomes `ControlLg`, as web `h-control-lg` and as key-value already is.

Document head look: ground (open, match, current match), ring for selected, hover, plain cursor,
fixed height. If `RowLook` cannot draw the selected edge without moving text, add one field with a
default that changes no caller. `document-head` stays one mark with one focus handle; twisty,
badges and `row_extras` keep their own presses. Tree lines and heights stay in `doc_list.rs`.

## Files

One writer, in order: `kira-data` steps need the `kira-ui` step. No stream split.

| File | Change |
|---|---|
| `G/kira-ui/src/table.rs` | `ListTable`, `Cell` and `TableColumn` additions |
| `G/kira-ui/src/table/sizes.rs` | New: `ColumnSizes` |
| `G/kira-ui/src/list/row.rs` | At most one additive `RowLook` field |
| `G/kira-data/src/{stream.rs,stream/rows.rs}` | Move |
| `G/kira-data/src/{keyvalue.rs,keyvalue/rows.rs}` | Move |
| `G/kira-data/src/console/view/keyvalue.rs` | Move |
| `G/kira-data/src/{doc_list.rs,paged.rs}` | Head line; `found` |
| `scripts/dedup/families.ts`, `scripts/dedup/baseline.json` | Guard; baseline only falls |
| `docs/architecture/primitives.md` | Rows |
| `apps/kira-space/tests/ui/studio/table-keyboard.spec.ts` | New, locked |
| `scripts/checks/baselines/spec-lock/p965-table.json` | New, lock row |

Shared with another writer: `kira-ui`, `primitives.md`, `families.ts`. Hunks there stay additive and
rebase cleanly. A conflict inside an existing `table.rs` or `row.rs` function stops the landing.

## Steps

One commit each.

1. `table.rs`: `ListTable`, `Cell` additions; `table_head` and `table_line` as calls to it.
2. `table/sizes.rs` and `TableColumn::sized`. `primitives.md` rows "Plain table with a head row" and
   "Column resize grip" name them, same commit.
3. Key-value and console key-value rows. `cell` and `option_row` stay until step 4: stream uses them.
4. Stream head, rows and sizes. Delete remaining helpers and re-exports in `keyvalue.rs`.
5. Document head line onto `list_row`. `primitives.md` "Document list" and "Paged data view" rows
   follow if their text changes.
6. Guard, after the repeats are gone: family `gpui-table-heads-fn`, body `column_heads()` in
   `kira-data` and `kira-ops`, library `list_table(`. `kira-shell` detail and gallery stay outside it.
   Row in `primitives.md`, same commit. Seed one break to prove it fires, then drop it.
7. Specs, own commit. See lock rule.

## Specs

New file `tests/ui/studio/table-keyboard.spec.ts`, both drivers, no `@web` or `@desktop` tag. SQS
fixture and opening steps as in `tests/ui/list-keyboard.spec.ts` stream case (`sqsControl`,
`sqsPorts`, five rows); key-value case uses the redis fixture there.

Column grip, on `stream-column-resize-key`:

- Focus it. `aria-valuenow` is 160, `aria-valuemin` 40.
- Right gives 170. Left twice gives 150. Focus stays on the grip.
- Home gives 40. Left stays 40. End stays 40: web has no maximum here.
- `stream-key` cell width follows the grip's value (box read, one pixel tolerance).
- `stream-column-resize-timestamp` keeps 160.
- Open another tab and return: width holds.

Stream value cells, first row active:

- Focus the row, Tab: `stream-key` of row one has focus. Tab again: `stream-timestamp`.
- Enter on `stream-key`: `cell-editor-panel` visible, `cell-editor-target` contains `.key`, row
  `aria-selected` true.
- Space on `stream-body`: target contains `.body`.
- Down from a cell moves focus to row two's option.
- Shift+Tab from `stream-key` returns to the row.

Table rows:

- Stream after a grip change: Down, End, Home still move row focus; exactly one row has
  `tabindex="0"`; Space selects.
- Key-value: same three assertions with its field and value cells present.

Existing cases stay untouched and must pass: `list-keyboard.spec.ts` (keyvalue, documents, stream,
console key-value, console document), `studio/stream-copy`, `studio/view-connection-drop`,
`studio/redis-edit`, `studio/tab-switch-retention`, `studio/tab-filter-state`, kafka, sqs and redis
`*.frontend.spec.ts`. Writer runs the new file plus `list-keyboard` and `view-connection-drop` on
both drivers; CI runs the rest.

Write the spec against web first. A step that fails on web is a wrong assertion; correct the step.
A step that passes on web and fails on GPUI is a GPUI bug; fix code. No entry in
`gpui-pending.json`.

No unit test: `ColumnSizes` is a clamp and a sum. No backend half: nothing crosses the bridge except
the saved tab state, already covered.

## Spec-lock commit rule

`apps/kira-space/tests/ui/` is locked. After writing the spec:
`bun scripts/checks/specLock.ts --row p965-table "<reason>"`. That commit holds only the locked spec and
`spec-lock/p965-table.json`. No Rust, docs or guard file beside them. Tag counts do not rise. No other
locked file changes: gallery twin, driver and `mark*` stay as they are. If a mark lacks something,
stop and report.

## Checks

- Own crates: `kira-ui`, `kira-data`. `kira-ops` compiles against unchanged signatures.
- Own specs: listed above.
- Extra wave-gate items: visual compare of `stream-view`, key-value, documents, console key-value and
  docker overview states. Docker overview must not change. Stream head height is the one intended
  change.
- `gpui-hand-row`, `gpui-hand-grip`, `gpui-style` baselines may fall, never rise.

## Risks

- **Arrows and selection.** Web stream and key-value select the row as arrows move
  (`activeKey` setter calls select). GPUI moves focus only; Space selects. Existing specs pass on
  both, so nothing shows it. This plan keeps GPUI behaviour and asserts selection only after Space.
  Needs a decision by the orchestrator.
- **Cell stops.** Web makes every drawn cell a Tab stop. GPUI limits stops to the active row's cells.
  Specs stay inside the active row. Kept as is.
- **Focus on recycled rows.** Cell focus handles are keyed `row:column` in `ListHandle`. Keep that
  key, or a scroll hands focus to another row.
- **Press reaches both cell and row.** `virtual_list` row click selects the row; `select_row` clears
  the column only when the row changes. Keep that order, or a cell click closes the cell editor.
- **Drop outside the table.** `on_drop` fires over the table only, so a release elsewhere shows the
  width but does not save it. Same today. Fix inside `ColumnSizes` only if GPUI reports the release
  there; else leave and report.
- **Match fill.** Order today: match over selection over hover, per cell. `Cell::ground` must paint
  over the row fill.
- **Head marks.** Shared head adds `table-header` and `table-head` marks. `specs/look/accepted.ts`
  already accepts them.
