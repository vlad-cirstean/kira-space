# P962 review, packet AB1 (lanes A and B)

Base `b71d4fe55`, pinned tip `aa128157e`. Commits read: lane A 795bc7669 8c6e67303 57a807dc4
3519ee5ab 0c3e17698 b1c5bede5 6c21fdd4c 5507644d8 b391c2a4a; lane B 61fe2e215 2db862236 f014754ca
9e8383244 087d1f4fe 2351faea8 c3fd00697 42703e438 ded52990b c822d7b83. Read against web originals.
Nothing built or run. Packet O1 findings and streams C, D, F are left out.

3 important, 12 normal, 7 minor. `C` is `apps/kira-space-gpui/crates`. Line numbers are at the tip.

## Important

- **AB-1. Typed cell text can be staged onto another record.** `C/kira-data/src/celleditor.rs:547`,
  `C/kira-data/src/grid/cell.rs:70`. `PanelEvent::Stage` carries row and column index only, and
  `on_panel` applies it to the rows loaded now. Scenario: type in the cell editor, keep focus there,
  press refresh (or a sort, filter or page load already in flight lands). `set_source` clears the
  selection, the view calls `show(None)`, and `show` stages the old cell's text at that index of the
  new page. Commit then updates a different row. Revert (`cell.rs:75`) has the same hole. Web
  refuses: `dockPageStale` (`SlickGridHost.vue:1155`, `:1856`, `:1863`) and says
  `studio.grid.editNotStaged.error`. Event needs the record's identity (row key or `RowIndex`), and
  the refusal needs that message.
- **AB-2. Escape in a popup or find box throws the edit away.**
  `C/kira-data/src/celleditor/view.rs:640`, `:688`. `escape` is a capture action on the panel body.
  gpui runs actions before key-down listeners, so it wins over every overlay inside the body, reverts
  the document and un-stages it. Two ways in: Escape in the hour, minute or second input of the date
  picker (picker stays open, picked date is lost); Escape in the editor's own find panel opened with
  Mod+F inside the document (typed text is lost, find panel stays). Guard looks only at
  `self.find`, the panel's own find. Web closes the overlay first and keeps the edit. Guard on an
  open picker and an open editor find panel, or handle Escape in bubble phase.
- **AB-3. A format picked in one panel leaves another panel's decoded pane stale, and typing there
  replaces the value.** `celleditor.rs:282`. `Overrides` is global, but its observer only redraws; it
  never calls `sync`. Scenario: same column open in two tabs, both cells selected; pick Base64 or Hex
  in one. The other now draws a decoded pane (`view.rs:474`) whose editor was never filled. It is
  empty. Type one character: `decoded_typed` (`celleditor.rs:498`) encodes that character alone as
  the whole value, and leaving the pane stages it. Main editor's language, lint and timestamp field
  are stale too. Reset `decoded_for` and `sync` in the observer.

## Normal

- **AB-4. Console never says a value was cut.** `C/kira-data/src/console/view/cell.rs:36`.
  `cell_at` never sets `truncated`; `chunk.is_truncated(row)` is there and the grid uses it
  (`grid/cell.rs:38`). A result value over 64 KB shows as whole, and cut JSON as "invalid JSON". Web
  passes `truncated`.
- **AB-5. Cell title is not the table's name.** `celleditor/view.rs:207`.
  `cell.path.rsplit(['/', '.'])` keeps the `kind:` prefix and percent-encoding and cuts at dots:
  `table:users.id`, `table:my%20table.id`, and `v2` for a table named `api.v2`. Shared owner is
  `kira_studio::path::tail` (primitives row "Tree node path"); web uses `pathTail(path).name`.
- **AB-6. Panel recomputes everything on each draw.** `celleditor/view.rs:615`. Each draw runs
  `detect` twice (`format`, `guess`), `validate` twice (toolbar and the `invalid` flag),
  `describe_value`, `decode_to_text`, and in diff mode another `detect`, two reindents and two text
  copies (`sides`, `:421`). `selected_cell` also copies the value per draw of the grid. Values go to
  64 KB, and the grid redraws on every scroll step while the panel is open. Web caches each as a
  computed. Compute in `sync` and keep the result.
- **AB-7. Calendar stays on the browsed month.** `celleditor/date_picker.rs:118`, `:195`.
  `picker.view` is set by the arrows and never cleared, though its doc says until the value's month
  moves. Browse to March, press Now or pick a day of the next month: value changes, calendar still
  shows March with nothing selected. Web's watch follows the value and returns to days mode.
- **AB-8. An unanswerable parent locks the commit pane.** `C/kira-git/src/detail_pane.rs:783`,
  `C/kira-git-state/src/commit_detail.rs:74`, `:101`. On a merge commit pick parent 2; the read
  fails. Pane then draws only the error, so the parent selector is gone. `error` is cleared only by
  another commit, and `select_detail` skips the same sha, so clicking the commit again does nothing.
  A later good answer would stay hidden behind the old error. Web keeps the detail and the selector
  under the alert. Draw both, and clear `error` when a read starts.
- **AB-9. Pane says "Loading" for ever with nothing selected.** `detail_pane.rs:799`,
  `C/kira-git/src/view.rs` `body`. No sha, no detail and no error falls through to the loading text.
  Happens with a stored state that has `detailOpen: true` and no selection (web default is open, and
  state is the same blob), and after the selected commit is rewritten away and state is saved again.
  Web shows `git.detail.noSelection.emptyHint`.
- **AB-10. Restored selection is dropped on a large history.** `view.rs:435`, `:460`. `walk()` reads
  the newest pages while `store()` reads the rows shown before the off-thread layout. Last page over
  50,000 rows lands: `rebuild` starts the job, `settle` notifies, and `graph_changed` sees
  `exhausted` with the old rows. A pending sha in the new rows is not found, `pending_sha` is
  cleared, and the plan that holds it publishes too late. Selection and scroll to it are lost, and
  next save writes no sha. Restart with a commit past row 50,000 selected, then load all. `walk()`
  must belong to the shown rows, or the clear must wait for idle.
- **AB-11. Reveal of a commit in a collapsed group stops at the group.** `view.rs:602`.
  `scroll_to_commit` expands the group, then asks the plan for the row at once. From 50,000 rows the
  plan is built later, so it still answers with the collapsed row, and that is what is centred. The
  group then opens below it and the commit can be far off screen. Before 42703e438 the plan was
  ready. Scroll after `Published`.
- **AB-12. Automatic refresh pulls the list back.** `view.rs:473-510`, `:516`. `anchor` is the top
  commit when the refresh began, `note_top` is off while it is set, and every `graph_changed` until
  idle now calls `set_offset`. Scroll during an automatic refresh and the list jumps back to where it
  was at its start. Without scrolling, a top row that is partly cut snaps to the edge on every
  automatic refresh, even one that brings no rows. Before 2351faea8 this was a no-op for a row in
  view. Keep the offset within the row, move only when the row's index changed, and follow the
  reader's scroll.
- **AB-13. A page copies the whole commit store on the UI thread.**
  `C/kira-git-state/src/packed_stream.rs:136`, `graph_view.rs:430`. `hold` keeps a second `Arc`
  before each page, so `Arc::make_mut` clones all shas, the sha map, interner, subjects and offsets
  for each page that arrives after a snapshot. "Load all" on 500,000 commits copies tens of MB per
  page, growing with the history: the cost moved off thread by 42703e438 returns in part. Share
  finished pages (chunks behind `Arc`) or build the next store in the job.
- **AB-14. A rename between folders shows the same name twice.** `C/kira-review/src/changed.rs:339`.
  Tree mode draws base names of both sides, so `old/name.rs` to `new/name.rs` reads
  `name.rs -> name.rs`. Web shows `renameDisplay` in both modes: `old/name.rs -> new/name.rs`, which
  the model already returns.
- **AB-15. Every draw rebuilds the full file list.** `changed.rs:364`, `detail_pane.rs:782`, `:102`.
  `ChangedFiles::render` allocates a `ListRow` with path and label for every row and scans for the
  selected path; `CommitPane::render` clones the whole `CommitDetail`, its files included, and
  `sync` clones it again on each notify. A 10,000-file merge pays this per frame, for a list that
  draws about 40 rows. `kira_ui::tree` keeps its flattened rows until nodes change
  (`tree/widget.rs`, `Flat`); keep `ListRow`s with `rows` in `rebuild` and hold the detail in an
  `Rc`.

## Minor

- **AB-16. Typing in the file tree moves an unseen cursor instead of filtering.**
  `C/kira-review/src/tree.rs:129`, `changed.rs`. Web sends a printed key to the filter
  (`usePanelHeaderSearch`). Here the list's type-ahead moves the active row without `on_move`, and
  the row renderer drops `RowCtx`, so nothing shows; Enter then opens a row the reader cannot see.
  `kira_core::view::panel_search` is the owner to use; the row should also draw `active && focused`.
- **AB-17. Escape does not close the detail pane from inside it.** `view.rs:1226`. Key handler sits on
  the graph region; the pane is its sibling. Web closes from the tree, filter and buttons.
- **AB-18. "Opened" is announced on each arrow key.** `detail_pane.rs:198`, `:710`. Arrow moves
  preview files, and each preview speaks `FILE_TREE_OPENED_ANNOUNCE`. Web announces only failures of
  an open (`openFileAnnounced`); success is said for Go to file only.
- **AB-19. Find marks stay after the diff is opened.** `celleditor.rs:569`. `toggle_diff` drops
  `find` without `editor.clear_find`, which `close_find` calls. Close the diff: old matches are still
  marked with no bar to clear them.
- **AB-20. Small drifts from the web cell editor.** XML has no editor language
  (`celleditor.rs:224`), and diff sides fall to plain text for SQL too (`view.rs:421`). Lint
  underlines from the error to the end of the document, web one character (`celleditor.rs:427`). Diff
  toggle shows in the read-only console panel; web hides it. NULL, empty, truncated, invalid and
  status lack their badge tones, and long status text is not cut (`view.rs:239-262`). Now drops
  milliseconds (`date_picker.rs`).
- **AB-21. Unmarked-text check got a wide gap.** `C/kira-ui/src/mark/record.rs:140`.
  `cuts_long_line` excuses any shaped text that is a substring of any known line of 80 bytes or
  more. With a long value or commit body on screen, an unmarked label such as `id` or `name` passes.
  Limit it to text that is a prefix of the line, or that ends in the ellipsis.
- **AB-22. Third path base-name helper.** `C/kira-review/src/model.rs:50`; also `basename` in
  `C/kira-core/src/tabs/kinds.rs:133` and `file_name` in `C/kira-api/src/curl.rs:541`.
  `codegraph_explore` finds no shared owner, `families.ts` no guard and `primitives.md` no row. Move
  one to `kira-core::text` when the next user appears in lanes B2 or C.

## Duplication check

`codegraph_explore` run on: node path tail, cell panel events, file tree rows and `virtual_list`,
panel search, link and path helpers, repository removal. Found: AB-5, AB-16, AB-22. File rows have
their own `primitives.md` row and extend `virtual_list`, so they are not a parallel tree. Repository
hide and remove has one GPUI owner. Commit-body links have no GPUI counterpart outside
`kira-markdown`, which parses markdown and does not fit plain commit text.

Checked and clean: change-request state words, ref badge conversion, link trimming, folder chain
compaction and natural order, timestamp and encoding round trips, off-thread plan adoption when the
order changes mid-job, spec ports (no assertion dropped without a replacement).
