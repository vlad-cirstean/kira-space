# P961 review round 1: packets A and D

Reviewer 1. Base `089759d77`, tip `95693a79a`. Tier High for A, D-1, D-2; normal for D-3. States: see `## State`, set by reading the code after the fix commits.
Paths are under `apps/kira-space-gpui/crates/` unless they start with `apps/` or `tests/`.

Counts: critical 1, important 10, minor 20, nit 11.

Not done: no build, lint or test (cores and disk in use), so the plan's three seeded breaks per packet are skipped.
Performance findings are read from code, not measured. Packet O not read.

A has more than 4 important findings: next packet of stream A is read in full.

## State

| Findings | State |
|---|---|
| A-1 | fixed: the frame releases view chords when the drawn view changes |
| A-2 to A-7, A-9 to A-20, A-25 | fixed: 9bf420c2a, 3eae7fe87 |
| A-8 | fixed: a new row needs no key; paste needs one, as on the web |
| A-21 to A-24 | fixed: 3eae7fe87 |
| D-1, D-10, D-12 | fixed: 64ee01aec |
| D-2 to D-9, D-13 to D-16 | fixed: 1475b019c |
| D-11 | open, P965: plan and lanes are still rebuilt per page on the UI thread; measure on a large repository first |
| S-1 | open, P965: `webOnly.ts` still claims tokens cover the contrast and no test shows it |

## Fix order

A-1 first: it runs SQL nobody sees. Then A-2 to A-7 (wrong record, lost edits, masks), then D-1, D-2.

## Packet A

Read in full: web `studio/views/grid` (state, pendingChanges, reconcile, paste, openEdit, maskPreview, menu, SlickGridHost, DataView and
DataToolbar scripts), `maskRules`, `selectionCopy`. Rust `kira-studio` pending, mask, search, view_op, data, stream, engine, connections,
page; `kira-grid` clipboard, selection, view, rows; `kira-data` lib, grid and `grid/{edit,dirty,privacy,source,menu,fk,find,tools,preview,
history,columns,sql}`; `kira-core` commands and view frame.

Not read: `kira-grid/src/{header,layout,scrollbar,lib}.rs`, `kira-studio/src/{frame,page_store,path,glossary,tree}.rs`,
`kira-data/src/grid/{tips,run_state}.rs`. Console only for its command registration and run path (packet B).

### Critical

- **A-1** `kira-data/src/console/view.rs:483`, `kira-data/src/grid.rs:723-743`, `kira-core/src/commands.rs:34`,
  `kira-core/src/view/frame.rs:108`. A hidden tab keeps its shortcuts. The frame caches every tab view, a registration ends only on drop, and nothing clears
  it on hide or checks for active tab. Both views share key context `KiraView`.
  - Type `DELETE FROM orders` in a console, switch to a data tab, press Ctrl+Enter in its grid. Grid registers no `ViewRun`, so the hidden
    console runs the statement. Result lands in a tab not shown. Same for run all, format and explain.
  - Reverse: Ctrl+F or F5 in a console opens find in, or reloads, the hidden grid.
  - Web registers on mount and unregisters on unmount; hidden views do not stay mounted.
  - Fix belongs in the frame or `Commands` (one owner), not per view.

### Important

- **A-2** `kira-data/src/grid/menu.rs:263`. Cell menu Edit passes a page row (converted at :184) to `begin_edit`, which converts again
  (`edit.rs:198`). Search with filter rows on, shown rows 2, 4, 6, 8, 10: right-click page row 2, Edit opens page row 6. Value is staged
  for the wrong record. `set_null` one entry below is right.
- **A-3** `kira-studio/src/pending.rs:616-626`. `PasteTarget::block` sets `next: page_rows` for a start row past the page. Stage two new
  rows, select the second, paste two lines: second line overwrites first new row. Web takes `max(startRow, rowCount)`; `rows` at :629
  does it right.
- **A-4** `kira-data/src/grid/edit.rs:523-578`, `grid.rs:349`. After a commit `committing` is cleared only in the reload's `then`. A newer
  load (next page, filter, sort, F5) replaces `self.loading` and drops that closure. `committing` stays true for the tab's life: edit,
  Commit and Discard are disabled until tab closes.
- **A-5** `kira-data/src/grid/edit.rs:318,338,348`, `grid.rs:687`, `writable` at `edit.rs:126`. Staging stays possible while a commit is
  on the wire. Duplicate rows (Ctrl+D) during a slow commit: `committed` resets `pending` and the duplicate vanishes without a word.
  Discard a new row that is on the wire, server answers changed row, confirm overwrite: `plan(false)` lacks the insert, so it is never
  written.
- **A-6** `kira-data/src/grid/privacy.rs:113,201,221`. `privacy_failed` drops the masks for any failed rule call. With preview on, "Mark
  sensitive" that fails (backend busy, dropped connection) turns the preview off: raw values draw and copy raw. Named "fails closed", it
  fails open. Web turns preview off only when the correlation key fails.
- **A-7** `kira-query/src/channels.rs:42`. `MASK_RULES_CHANGED` only refreshes queries; the grid holds its own rules and never subscribes.
  Preview on, add a rule for `email` in the connection dialog or another window: column keeps showing and copying raw values, while the
  user believes it masked. Web follows through `initMaskRulesSync`.
- **A-8** `kira-data/src/grid/tools.rs:440-449`, `edit.rs:140,192,383`. Add row, and editing or pasting into a new row, need a primary key.
  No insert is possible into a table without one, or into ClickHouse. Web gates Add on writability alone.
- **A-9** `kira-data/src/grid/edit.rs:295-315`. `clear_selection` runs `set_null`, `stage` and `redraw` per cell. Each clones `Pending`,
  rebuilds the source and scans the edits. Select a column of a 10,000 row page, press Delete: quadratic work on the UI thread, window
  freezes (estimate). Stage all, redraw once.

### Minor

- **A-10** `edit.rs:267`. `stage` clears the error, so a NOT NULL refusal is erased by the next nullable column of the same clear, and only
  the last refused column is named. Web names all.
- **A-11** `edit.rs:406`. Paste with no selection, or a column selection, writes at the first row and column. Web refuses both.
- **A-12** `edit.rs:307`. Plain Delete on a row selection marks rows for delete. Web ignores it (`SlickGridHost.vue:1463`) and wants the row
  delete chord. Staged only, still a different meaning.
- **A-13** `edit.rs:523`. After a commit other tabs on the same table keep old rows. Web calls `reloadTabsForTarget`.
- **A-14** `edit.rs:559-575`. Stepping back from an emptied page calls `then` before the second load lands. A lost-reply `reconcile` settles
  against the empty page.
- **A-15** `kira-studio/src/pending.rs:313-326`. Delete again after a reload keeps the old `expect`, so commit reports a changed row that
  the user already sees.
- **A-16** `menu.rs:88,310,417`. Right click builds every copy format eagerly, `value_at` works out the column order per cell. 10,000 rows by
  60 columns selected: visible stall per right click and per copy (estimate).
- **A-17** `source.rs:217-223`. Drawn mask covers an 8 KiB prefix, copied mask the whole value. A correlated or length-keeping mask of a long
  text differs between screen and clipboard.
- **A-18** `grid.rs:401`. A page landing while a cell editor is open drops typed text silently. Web says `editNotStaged`.
- **A-19** `edit.rs:197`. Editor position is a display row. Change the search filter with the editor open: it draws over another record; the
  value still goes to the original one.

### Nits

- **A-20** `privacy.rs:156`. Two quick presses on preview start two loads and end on, not off.
- **A-21** `tools.rs:166`. Header sort ignores a typed ORDER BY.
- **A-22** `find.rs:147-161`. The 1 ms interval never ends when `rows` goes away during a scan.
- **A-23** `tools.rs:330-361`. Pager names are hard-coded English.
- **A-24** `fk.rs:238`. Following a key whose edges are all NULL opens an empty menu.
- **A-25** `kira-grid/src/selection.rs:108,129`. Toggling off the last row or column leaves an empty selection, not `None`.

### Checked, no finding

Commit guards, overwrite and lost-reply core, plan order, mask algorithm, clipboard formats, masked keyboard copy, masked key previews,
filter by value refused on masked columns, search over masked text, staged edits across tab switches, cell drawing (visible cells only).

## Packet D

Read in full: web `git-ui/src/state` (ops, refs, working, repo and settings, graphView, packedStream, graphOrder, stash, worktrees, detail,
changeRequests, search, reviewFiles, failureNotice), `App.vue` 140-262 and 380-1010, `git-core` model, operation and `graph/{rowPlan,
displayOrder,lanes,edges,layout}`, `RepoList.vue`. Rust `kira-git-state` except the list below; `kira-core` streams; `kira-git` view, list,
repo_list, chrome, badges, columns; `kira-graph/src/paint.rs`.

Not read: `kira-git-state/src/{review,search,review_comments,review_ranges,diff}.rs`, `graph/geometry.rs`, most `*_tests.rs`,
`kira-graph/src/lib.rs`, `kira-git/src/lib.rs` in part.

`ops.rs` (every git write): no finding, web path for path, destructive confirmations included. Lanes, row plan, topological order, change
requests, notices, search state: match the web.

### Important

- **D-1** `kira-git/src/repo_list.rs:72-81`. Repository list has `overflow_hidden` and no scroll. With more repositories than fit, the
  rest cannot be reached or opened. Web container scrolls (`GitPanel.vue:143`). It also lists hidden repositories (`hidden` is on the
  record) and nested worktree records, and has no arrow keys or search. Not declared.
- **D-2** `kira-git/src/view.rs:628,674`. A dismissed failure is filtered by equality and never forgotten. Push is rejected, dismiss, push
  again, same rejection: no banner, only speech. A failed git write looks done. Web shows it each time.

### Minor

- **D-3** `view.rs:66,441,549,561`. `cursor` is a display row never remapped. Refresh inserts 3 commits or branches collapse, press Down:
  selection jumps to a row unrelated to the selected commit.
- **D-4** `view.rs:114`. `scroll_row` is read, never written. Restart opens the graph at the top. Web persists it.
- **D-5** `kira-git-state/src/graph_view.rs:590`. `auto_refreshing` is never set back. After the first automatic refresh a manual one is
  no longer announced.
- **D-6** `view.rs:303`. Automatic refresh does not hold the viewport. Commits inserted above shift the rows under the reader. Web keeps
  the top sha (`autoRefreshViewportSha`).
- **D-7** `view.rs:319-327`. A swapped-in store without the selected sha clears the selection; a later page that holds it does not
  restore it. Web keeps the sha until the walk is exhausted.
- **D-8** `view.rs:163`. `AppInit` failure returns silently: view stays blank of state, no retry. Web shows a boot failure with retry.
- **D-9** `view.rs:416`. A failed reveal is only spoken. Web also shows the banner.
- **D-10** `kira-git-state/src/repo_heads.rs`. `RepoHeads` has no caller. Repository rows show no branch. Not declared.
- **D-11** `graph_view.rs:365`, `graph/row_plan.rs:199`, `kira-git/src/list.rs:111`. Whole plan, lanes and row sizes are rebuilt on the UI
  thread per page, with a hex sha per row. Load all on a very long history is rows times pages and freezes the window (estimate; web uses
  a worker). Measure on a large repository before fixing.
- **D-12** `kira-git-state/src/client.rs:127`, `session.rs:181`. Git windows and sessions are keyed by window and never dropped on window
  close (`kira-app/src/window.rs:326` leaves them out). They leak with their subscriptions. Backend refuses a closed key until reset
  (`gitwindows.go:54`) and the finished reset is reused, so a reopened window with the same key would fail every git call. Key reuse
  within one run not verified.

### Nits

- **D-13** `graph_view.rs:591`. `refreshed_at` is set at refresh start, so a slow refresh shortens the gap to the next.
- **D-14** `graph_view.rs:293-301`. A corrupted page during a load may leave two walks filling one store.
- **D-15** `view.rs:414`. A walk failing during a reveal says commit not found, not the failure.
- **D-16** `view.rs:425-429`. Every column resize or toggle calls `change_requests.select` with the same sha, which clears and reloads it.

## Specs and test host

Read raw: `tests/ui/studio`, `tests/support/encodeFrame.ts`, `repo-graph-failures/refresh.spec.ts`, `kira-testhost`,
`scripts/{test-ui-gpui.sh,check-conventions.ts,dedup/families.ts}`, part of the `gpui-pending.json` removals.
Not read: ADE, operations, prompts and mobile specs (packets C, E), `tests/twins`, `spec-lock.json`.

- Class assertions became state attributes of equal strength. No loosened assertion, no pending key removed without its feature, no
  code path keyed on being under test in the files read.
- A-1, A-2, A-3 and D-2 pass every spec: none switches tabs then uses the other view's chord, edits from the menu under a row filter,
  pastes into a second new row, or fails the same push twice. Their fixes need a scenario each.
- **S-1 (nit)** `apps/kira-space/tests/ui/studio/support/webOnly.ts`: contrast of the current match is skipped on GPUI with a claim that tokens cover it. No test shows it.

## Duplication

`primitives.md`, `families.ts` and `codegraph_explore` (on the main checkout's index; this worktree has none) checked for masks, pending
edits, quoting, clipboard, debounce, streams and git sessions. One owner each. No finding.
