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
