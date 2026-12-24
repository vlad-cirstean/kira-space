# P961 review packets, stream A

## A1 part (High tier)

Base `089759d77`, tip `4661879ab`, branch `stream/p961-a`. Slice A1 is not complete.

Landed: frame and page decode; data operations; paged view state; engine stream port; grid copy
formats, selection, geometry and virtualized `GridView`; `data` tab kind with load, refresh, stop,
reconnect panel, error strip, header badges and pager.

Web sources read for the port: `shared/protocol/{frame,page,dataOps}.ts`,
`bridge/{port,data}.ts`, `views/shared/{viewOp,clipboardFormats,sqlIdent}.ts`,
`views/shared/page/{navigation,columns,PagerControls}`, `views/shared/slick/selection.ts`,
`views/grid/{DataView.vue,pendingChanges.ts}`.

Specs: none run, none removed from `gpui-pending.json`. Every A1 spec connects through the project
tree (writer F, slice F1), which is not on the chapter branch.

A1 left:

- Join with F1: `gate::{connections, reconnect}` must delegate to `Connections::shared` and
  `Connections::connect`.
- Join with B2: `DataSlice` in `kira-data/src/lib.rs` needs the console's tab kind and view.
- Grid: cell editing, cell context menu, sort on header, column reorder, select-all corner,
  header tooltips and key badges, FK/PK navigation button, scrollbars, truncated-cell marker.
- View: kind badge text from the catalog, engine icon, path prefix, rail colour, writable badge,
  run state, stale strip.
- The A1 specs, then their pending keys.

Not started: A2 (search, filter, copy menu, masks; 18 specs), A3 (staged edits; 24 specs).

Known differences: a restored tab loads as soon as its connection is up (no per-tab hydrated
flag); only `data:invalidate`, `cache:*` and `ping` have the 30 s timeout.

## A1 to A3 (High tier)

Branch `stream/p961-a`, on `chapter/v0.4.6`. Replaces the "A1 left" and "Not started" lists above.

Landed: cell and insert editing, staged edits, commit, discard, preview, cell and header menus,
copy formats, search and filter, value filter, column menu, masks, FK/PK navigation, scrollbars,
run state, connection colour, row colouring, `GridMarks` for a second grid.

Specs: 47 of 61 pass and left `gpui-pending.json`. The 14 left:

- `grid-commit-in-flight`, `grid-connection-drop` (1 each): cell editor panel, wave 2.
- `grid-copy-menu` (1): console results must use `GridMarks::CONSOLE_RESULT` (stream B).
- `grid-staged-close` (3): console close confirmation (stream B).
- `tab-filter-state` (4): stream, browse, definition and HTTP views, other view kinds, wave 2.
- `interaction` (1): tab menu close item prints no shortcut (kira-core); tree `Mod+C` copies
  nothing (kira-connect). The grid steps pass through line 830.
- `mutations` (1): `DiffView` paints text no mark records (kira-editor). Passes to the end with the
  diff hidden.
- `op-ids` (1): status-bar operations widget.
- `row-coloring` (1): the settings dialog drops the `Set` reply (kira-shell).

Review targets: `kira-data/src/grid/{edit,dirty,preview,run_state}.rs`, `kira-studio/src/{pending,
mask,search}.rs`, `kira-grid/src/clipboard.rs` (no masked value may reach the clipboard).

Spec changes: web-only reads are in `tests/ui/studio/support/webOnly.ts`, each with a lock row.

The cell editor draws `gpui-component`'s `Textarea` itself: `form_textarea` is at least 64 px,
taller than a row.

Differences from web: scrollbar is hand-drawn (`gpui-component` takes `f32`); a restored tab loads
as soon as its connection is up; filter by value is off on masked columns; Escape in column search
closes the popover at once; preview diff pretty-prints JSON only; cell editor panel is not built.

Open:

- Console find toolbar: `grid/find.rs` is still tied to `DataView`. Its host shape depends on the
  console's row source and redraw, so one writer should change both.
- `rs.prod` clones with `console/` (four pairs in `kira-data`) and `examples/grid` (three pairs in
  `kira-grid/src/clipboard.rs`).
- `lint:rules` reds in `kira-shell`: `skips` and `tokens`.

