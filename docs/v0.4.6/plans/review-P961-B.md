# P961 stream B review packets

- B-1: base `81d6743f3`, tip at the branch head, slices B1, B2 (console view) and the view-free parts of B3, tier High, web lines about 3600 ported (editor component in part). 

## Specs

- Run: `studio/console`, `studio/autocomplete`, `studio/saved-queries` with `KIRA_UI_PENDING=include`: 8 pass, 50 fail. The 8 (all of `console-format` but two) left `gpui-pending.json`.
- Teardown leak after a keystroke, 2 `console-format` specs and others: needs `kira-testhost` (filed).
- Result rows and cells: need the `console-result` mark prefix in `kira-grid` (filed to A).
- Document results (`document-view`, `console-result-doc-row`): need stream A's document view.
- `webPage` specs (10) have no GPUI meaning.

## Left in B3

- Explain button, plan view, auto-explain strips.
- Schema dialog and DDL document.
- Saved-query rename and overwrite confirm, refetch on change.
- Console find toolbar, result-strip context menu and middle-click close, Mongo names for completion, refresh.
- Not yet diagnosed: completion popup not visible and squiggle counts in `autocomplete`.

## Differences from the web, for review

- SQL format uses `sqlformat`, so layout differs from `sql-formatter`. It has no parse errors: a statement is refused on an unterminated run or unbalanced parenthesis. Only PostgreSQL has its own dialect.
- Completion has no explicit trigger: a bare cursor offers nothing.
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
- Five `rs.prod` clone pairs span `kira-data/src/console` and another stream's files (filed). `family.debounce` +1 is in `grid/find.rs`.
