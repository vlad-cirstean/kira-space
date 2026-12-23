# P961 stream B review packets

- B-1: base `81d6743f3`, tip at the branch head, slices B1 and the parts of B2 and B3 that need no console view, tier High, web lines about 3600 ported (editor component in part). Left pending: all 70 stream specs, no key deleted from `gpui-pending.json`.

## Left in B1

- No wave 1 screen or gallery story renders `kira-editor`, so no UI spec has run against it. Behaviour is covered by window tests (`window_tests.rs`).

## Left in B2 and B3

- B2: the console view (tab kind, toolbar, editor, gate, alerts, result strip and grid, copy, menu). Its result grid needs `grid::source` made `pub(crate)` (stream A, filed in `requests-P961.md`).
- B2 done without a view: `kira_data::console` run model (statement at caret, `execute`, run state with stop and supersede, result sets).
- B3: plan view, saved queries (list, save, guarded overwrite), schema tab and DDL document, the `schemas` and `schemaColumns` readers over the bridge, console container and relation-name resolution from the tree, format's caret mapping and partial-failure notice. All need the console view.
- B3 done without a view: `kira_studio::sql` completion, hover, DDL diagnostics and format; `kira_data::console` services for SQL, Mongo and Redis.

## Differences from the web, for review

- SQL format uses `sqlformat`, so layout differs from `sql-formatter`. It has no parse errors: a statement is refused on an unterminated run or unbalanced parenthesis. Only PostgreSQL has its own dialect.
- Completion has no explicit trigger: a bare cursor offers nothing.
- `select u.| from users u` offers no columns: `u. from` tokenises as one dotted name, as on the web.
- `beautify.ts` JSON and XML parts are not ported: no console consumer yet. Its shell-literal half is `kira-data/src/console/shell.rs`, for any later document view to reuse.

## gpui-component editor gaps

- Find is literal only. Closed in `kira-editor`: own bar with regex, case and word toggles; the diff view uses the same bar.
- Match highlight: non-current matches are framed in the editor and filled with `SELECT_TEXT` in the diff, not filled with `--kira-search-match` (no token carries that mix; requested from the `kira-ui` owner).
- No add-next-occurrence, comment toggle or line move; no ctrl-shift-z redo on Linux. Closed in `kira-editor`.
- No snippet completions. `kira-editor` puts the text after `$0` in as a second edit.
- Inlay hints are read again only after a text change (`gpui-base`, not vendored). Blame at line end is painted by `kira-editor` instead.
- Lines are drawn inside the element and record no text. `kira-editor` draws unseen `editor-line`, `editor-find-match` and `editor-find-current` boxes in recording builds. No `editor-line-numbers` mark.
- Completion menu and hover card take marks through the vendored popover decorator.
