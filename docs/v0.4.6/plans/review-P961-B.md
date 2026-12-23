# P961 stream B review packets

- B-1: base `81d6743f3`, tip at the branch head, slices B1, B2 (console view) and the view-free parts of B3, tier High, web lines about 3600 ported (editor component in part). 

## Specs

- `studio/console`, `studio/autocomplete`, `studio/saved-queries`, `studio/sql-schema` with `KIRA_UI_PENDING=include`: 38 pass, 32 fail. Passing ones left `gpui-pending.json`.
- `console-explain` 11 of 11, `console-format` 10 of 10, both saved-queries specs.
- Grid marks (stream A): result rows and cells need the `console-result` prefix and `data-col-index`; `:551` also needs the cell editor dock.
- Document view (stream A): document results, Mongo document and field-name specs.
- Grid filter `completion-list` (stream A): two `autocomplete` specs.
- Console find toolbar: needs `grid/find.rs`'s bar made generic (filed to A).
- Schema dialog: three specs need `menu-item-schema` (filed to F), D3 also a `kira-query` cache write.
- `data-disabled` on menu rows (P42), Mongo diagnostics hover (vendor popover).
- Assertions on web classes (`toHaveClass`): cell selection, completion focus.
- `webPage` specs (`console-large-result`, MySQL DELIMITER) have no GPUI meaning and no owner.

## Built since the first packet

- Explain, plan view, auto-explain; Schema (DDL) dialog; saved-query rename, pin, overwrite guard; result chip menu and middle-click close; completion from DDL, columns and tree names, Ctrl+Space, Tab; console refresh and lost-connection strip.
- Fixed: a Redis or Mongo console looped forever between its language and its editor. Applying a saved query left undo selecting the document.
- Not built: console find toolbar, cell editor dock in the console.

## Differences from the web, for review

- SQL format uses `sqlformat`, so layout differs from `sql-formatter`. It has no parse errors: a statement is refused on an unterminated run or unbalanced parenthesis. Only PostgreSQL has its own dialect.
- The lost-connection strip follows the connection status alone; the web keeps it until the results are restamped.
- After Save the DDL query is invalidated; the web writes the answer into its cache.
- The dialog's paste hint has no monospace spans.
- `select u.| from users u` offers no columns: `u. from` tokenises as one dotted name, as on the web.
- `beautify.ts` JSON and XML parts are not ported: no console consumer yet. Its shell-literal half is `kira-data/src/console/shell.rs`, for any later document view to reuse.

## gpui-component editor gaps

- Find is literal only. Closed in `kira-editor`: own bar with regex, case and word toggles; the diff view uses the same bar.
- No add-next-occurrence, comment toggle or line move; no ctrl-shift-z redo on Linux. Closed in `kira-editor`.
- No snippet completions. `kira-editor` puts the text after `$0` in as a second edit.
- Inlay hints are read again only after a text change (`gpui-base`, not vendored). Blame at line end is painted by `kira-editor` instead.
- Lines are drawn inside the element and record no text. `kira-editor` draws unseen `editor-line`, `editor-find-match` and `editor-find-current` boxes in recording builds. No `editor-line-numbers` mark.
- Completion menu and hover card take marks through the vendored popover decorator.
- The library shapes text no mark records (gutter digits, monospace probe, completion labels). `kira-editor` states each with `mark::painted`; the probes could instead join `ADVANCE_PROBE` in `kira-testhost`.
- Four `rs.prod` clone sites in `kira-data/src/console` pair with stream A's `grid` files (filed; A owns the helpers).
