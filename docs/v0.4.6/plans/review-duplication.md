# Duplication review: screen crates

Tip reviewed: `cb188ed575f9a9285ce19c4dbecc63276240464f` (`chapter/v0.4.6`). Whole crates, not a diff.
Findings only: no code changed, no build, lint or test run.

Scope: `kira-ade`, `kira-api`, `kira-connect`, `kira-core` views, `kira-data` views, `kira-editor`,
`kira-git`, `kira-grid`, `kira-markdown`, `kira-ops`, `kira-review`, `kira-review-window`,
`kira-shell`, `kira-ui`. State crates were read where a screen crate calls them.

Count: 29 findings. 0 high, 7 medium, 22 low. About 1,250 lines come out if all land (estimates).

Paths: `x/y.rs` means `apps/kira-space-gpui/crates/kira-x/src/y.rs`.

## Method

- Read `docs/architecture/primitives.md` and `scripts/dedup/families.ts` first, then the baseline in
  `scripts/dedup/baseline.json`: 0 copied blocks. What is left differs in shape, so no copied-block
  guard sees it.
- `codegraph_explore` per area: clipboard and announce, config panes and file dialogs, prepare
  retry, per-window state, repository actions and choosers, terminal store, walk reading, error
  text, run outcome and log tail, saved secrets, data toolbars, editor find and search, inline
  edit, menu items.
- Similarity scan over all function bodies, each hit then read in source.
- Compared with `review-mid-specs-dup.md`. Its F3 and F11 to F16 are still present and no `P971` or
  `P965` plan owns them. They are listed here again, marked "carried". The `P965` audit docs own
  look and block holes; none is repeated.

## Medium

### 1. Text of a failed call

- Owner: `query/error.rs:6` `error_text`. Drops the code, gives `E_CONTRACT` its own sentence.
- Copy: `git-state/ops.rs:180` own `error_text`, without the `E_CONTRACT` sentence.
- Bypass: `error.to_string()` reaches the view. `CallError`'s `Display` (`backend/backend.rs:109`)
  prints `CODE: message`, so user reads the raw code. The web app uses `errorText` everywhere.
  Sites read in source:
  - `git-state/review.rs:245`, `git-state/stash.rs:125`, `git-state/review_comments.rs:227`,
    `git-state/host.rs:173,181`
  - `review/review/working.rs:95,119`
  - `data/grid/privacy.rs:121,235`, `data/saved_row.rs:152,164`. In `saved_row.rs` conflict branch
    uses `error_text`, the two beside it do not.
  - Same shape, error type to confirm in the fix: `git-state/review.rs:287,292`,
    `git-state/review_comments.rs:275`, `git-state/review_files.rs:380,498,525`,
    `git-state/search_state.rs:472`, `git-state/scope.rs:200`, `git-state/host.rs:62,213,293,314`,
    `git-state/review_request.rs:240`, `git-state/graph_view.rs:281,682`,
    `review/review/working.rs:143,181`, `review/review/source.rs:213,255,278,281,302,319`,
    `data/console/view/saved.rs:103`, `data/filter_history.rs:147,205`,
    `data/grid/privacy.rs:179,255`, `api/ops.rs:349`, `core/terminals/store.rs:485`,
    `core/tabs/window_move.rs:289,319`, `git/view.rs:502`.
- Same family: code tests written by hand as `matches!(error, CallError::Remote(w) if w.code == …)`
  at `core/behaviour/action.rs:189`, `core/terminals/store.rs:609`, `core/update.rs:93`,
  `data/view.rs:117`, `data/proof/mod.rs:206`, `api/ops.rs:342,486`, `api/request/mod.rs:242`,
  `git/repo_list.rs:330`. `core/view/agent_start.rs:41` tests the printed text for the prefix
  `E_PREPARING:`, so it depends on how `CallError` prints.
- Fix: call `error_text` at each site, delete the git copy, add `has_code(&error, code)` beside it.
  Change `agent_start.rs` to test the code in the same commit.
- Guard: a second `fn error_text(error: &CallError)`, and `CallError::Remote(` read for `.message`
  outside `kira-query`.
- Size: about 45 one-line edits. Severity: medium, user-visible.

### 2. Config file dialog (carried, F11)

- Owner today: `ops/config_pane.rs:28` trait `ConfigPane` (follow, save, show draft, discard,
  reread, adopt, unreadable, save failure), used by `ops/automations/file_dialog.rs` and
  `ops/repo_file/mod.rs`.
- Copies: `api/environments/dialog.rs:126-349` plus its failure texts and footer (from 812);
  `connect/file_dialog.rs:480-690,977-1004`.
- Copies already differ. Api footer always passes `saving: false`; ops passes `draft.saving()`.
  Api and connect do not cancel waiting form calls when user takes disk version; ops `adopt` does.
  Only api has the save chord.
- Fix: move `ConfigPane` to `kira-core/src/view`, on top of `core/behaviour/config_draft.rs`.
  Move api and connect onto it. Add the save chord as an option.
- Size: about 250 lines out. Severity: medium.

### 3. Whole-word search pattern (carried, F3)

- Sites: `editor/find.rs:17-29` uses ASCII word edges, as the web does. `studio/search.rs:23-35` uses
  Unicode edges. Whole-word `caf` matches in `café` in the editor, not in the grid. Search toggles
  struct is written twice too.
- Owner: `kira-core`; both crates can depend on it. One `SearchToggles` and one compile function.
- `git-state/search.rs:84-107` has its own rules (lookaround) and stays.
- Guard: `RegexBuilder::new` outside the owner, git search exempt.
- Size: about 40 lines. Severity: medium, results differ.

### 4. Hide, remove and colour a repository (carried, F13)

- Sites: `ade/repos.rs:268-294,361-389` and `git/repo_list.rs:406-445,766-782`.
- Git only logs a failed hide or colour; ADE shows it.
- Owner: `core/repos.rs`, which already has `set_repo_color` and `remove_repo_question`. Add hide
  and remove that return the result; both lists show the failure.
- Size: about 70 lines. Severity: medium, failure is silent in one list.

### 5. Choosing a folder or file

- Outlier: `ops/automations/file_tabs.rs:423-445` calls `cx.prompt_for_paths` itself, past the
  `FILES_SERVICE_CHOOSE_*` service, and drops a failure.
- Same call and "path unless cancelled" step by hand: `ade/repos.rs:296-316`,
  `connect/datagrip.rs:216-235`, `connect/engines.rs:146-164`, `ops/repo_file/form.rs:399-419`,
  `api/request/tab.rs:578-604`, `api/ops.rs:388-396,422-425`, `data/objects.rs:43-56,167-189`.
- Owner: `core/folder.rs`, which has only `picked` today. Add `choose_folder`, `choose_file` and
  `choose_save`, each giving `Result<Option<_>, CallError>`.
- Guard: `prompt_for_paths` outside the app's host.
- Size: about 80 lines. Severity: medium for the outlier, low for the rest.

### 6. Reading a commit walk

- Sites: `git-state/graph_view.rs:259-346` and `git-state/review.rs:276-325`. Same loop: wait until
  ready, open, grant credit, apply pages, stop at the end or on an unreadable page.
- Graph copies the shared store off the UI thread. Review does it on the UI thread, so a large
  branch blocks there.
- Owner: one walk reader in `kira-git-state`, with graph's off-thread copy. Each view gives a sink.
- Size: about 70 lines. Severity: medium.

### 7. Per-window state that outlives its window

- Sites: `data/lib.rs:50` `Windows`, `data/lib.rs:56` `SchemaHosts`, `ops/automations/flow.rs:44`
  `Windows`. Each is a global `HashMap` by `WindowId` with inserts and reads and no removal. The
  first holds a strong `TabsStore`, so a closed window's store stays in memory; `SchemaHosts` holds
  weak handles and keeps only the entry. `git/lib.rs:55-73` `Held`
  writes its own `on_window_closed`.
- Owner: `core/per_window.rs` `PerWindow`. Its `primitives.md` row already forbids a `HashMap`
  global.
- Fix: move all four onto `PerWindow`.
- Guard: `HashMap<WindowId` outside the owner.
- Size: about 40 lines. Severity: medium, leak per closed window.

## Low

### 8. Run outcome lines (carried, F15)

`ops/automations/outcome.rs:181-227`, `shell/operations/runs.rs:89-117` and
`core/runs.rs:201-266`. Shell's list leaves out last error and reason. Fix: `outcome_lines` in
`core/runs.rs`, all three read it. About 50 lines.

### 9. Claiming a terminal no window holds (carried, F16)

`ade/sessions.rs:170-196` and `review-window/review/agent.rs:178-202`. Start sizes differ
(100 by 30, 80 by 24). Fix: `TerminalStore::claim` in `core/terminals/store.rs`, beside `adopt`.
About 40 lines.

### 10. Sending `data:execute` (carried, F12)

`data/console/run.rs:105-141` builds the engine request that `studio/data.rs:60-88` builds. Fix:
console calls the studio function, which takes the console's extra fields. About 30 lines.

### 11. Log that follows pushes, and a hand timer (carried, F16)

`ade/setup.rs:54-104` and `ops/automations/run_log.rs:31-70` subscribe, read and append the same way.
Fix: `LogTail::follow` in `core/behaviour/log_tail.rs`. `ade/setup.rs:106-121` also loops each
second by hand; owner is `kira_ui::timer::Interval`. About 50 lines.

### 12. Percent coding

Decode: `studio/api/template.rs:53-67` and `terminal/paths.rs:88-101`, same body. Encode:
`studio/api/template.rs:40-50` and `connect/uri.rs:9-20`. Fix: one module in `kira-core`, safe set as
argument. About 35 lines.

### 13. Chords bound while a module shows

`api/panel.rs:203-244` and `ops/automations/side.rs:205-228`. Fix: one holder beside
`core/commands.rs`. About 25 lines.

### 14. Saved secret entry

`api/environments/secrets.rs:62-181` and `core/view/config_secrets.rs:60-270` `ConfigSecrets`. Both
draw the shared `SecretEntry`; state around it (open, submit, clear, reload) is written twice.
Fix: give `ConfigSecrets` an owner key and a list error, move api onto it. About 90 lines.

### 15. First use of a shared store

Owner: `core/stores.rs:18` `Shared::get_or_new`. By hand at `core/tabs/buffers.rs:22-29`,
`core/terminals/store.rs:128-135`, `studio/connections.rs:35-42`, `studio/tree/mod.rs:48-59`,
`ops/automations/data.rs:96-103`. About 30 lines.

### 16. Refresh and Stop buttons in data views

Owner: `data/paged.rs:505` `refresh_button`, `:519` `stop_button`. Refresh by hand at
`data/keyvalue/tools.rs:45-53`, `data/stream/tools.rs:117-126`, `data/browse.rs:432-439`,
`data/definition.rs:344-357`. `data/paged.rs:513` `halt_button` is a second Stop without the red
tone. Check the web before merging the two Stops. About 35 lines.

### 17. Document and grid filter bars

`data/documents/tools.rs:223-270,336-386` and `data/grid/tools.rs:296-335,548-587`: filter bar,
history button, clear button. Row count tooltip has exact, approximate and stale words in the grid
(`data/grid/tools.rs:488`) and none in documents. Fix: bar in `data/filter_history.rs`, count in
`data/paged.rs`. About 60 lines.

### 18. Saved list actions

`data/console/view/saved.rs:132-173` and `data/filter_history.rs:161-285`: rename prompt, touch on
apply, delete, naming state. `data/saved_row.rs` already owns the row and guarded write. Fix: put
these there as well. About 60 lines.

### 19. Menu item helpers

- Modifiers (`danger`, `chorded`, `enabled`): `api/environments/table.rs:166-178` and
  `data/grid/menu.rs:29-48`. `data/documents/menu.rs:36` sets `disabled` by hand as well.
- Item that runs on its view: `api/environments/table.rs:133-163` and `data/view.rs:295` `view_item`.
- Opening: `data/grid/menu.rs:85-98` looks up the registry itself; owner is
  `core/view/overlays.rs:92` `open_menu`, which also skips an empty menu.

Fix: modifiers as methods on `MenuItem` in `core/dialogs/context_menu.rs`; `view_item` moves there.
About 45 lines.

### 20. Local ISO date

`ade/plan/model.rs:202-211` `local_day` and `shell/capture_window.rs:52-55`. Owner: `core/clock.rs`,
which holds the zone. About 10 lines.

### 21. JSON value as cell text

`data/proof/page.rs:45-51` and `shell/approvals/kinds.rs:2593-2599`, same body. Owner: beside the
approval page model in `kira-core`. About 7 lines.

### 22. Mark an approval broken

`ade/approvals.rs:181-187` and `shell/approvals/kinds.rs:870-877`. Owner: `core/approvals.rs`, beside
`mark_broken`. About 8 lines.

### 23. Prompt preview text

`ade/plan/ask.rs:90-102` and `ops/automations/confirm.rs:370-381` join the same parts. Owner: beside
the shared prompt preview in `kira-core`. About 12 lines.

### 24. Suggestion list tail

"Rank unless nothing typed" written four times: `api/request/variables.rs:221-228`,
`ops/automations/vars.rs:250-261`, `data/documents/tools.rs:117-124`, `data/grid/suggest.rs:40-53`.
Owner: `kira_ui::forms`. About 30 lines.

### 25. Opening an inline edit (carried, F14)

Owner: `core/view/tree_panel.rs:47` `rename_field`. Second helper: `api/environments/view.rs:103`
`inline_field`. By hand: `git/repo_list.rs:899`, `git/refs_popover.rs:275-297`,
`ade/plan/edit.rs:144-175`. `rename_field` always answers success, which is why the others skip it.
Fix: its commit returns a `Task<Result>`; others move onto it. About 80 lines.

### 26. Dialog host made on first use

`api/environments.rs:79-95` and `api/http/dialogs.rs:91-102` differ only in type. Fix: a lazy getter
on `PerWindow`. About 15 lines. Do with finding 7.

### 27. HTTP and gRPC request runs

Stop: `api/grpc/call.rs:268-285` and `api/http/send.rs:204-218`. Settle and cancel:
`api/grpc/call.rs:186-217` and `api/http/send.rs:184-202`. Field table setup:
`api/grpc/view.rs:56-88` and `api/http/tables.rs:65-85`. Fix: run state under `api/request`, where
frame, find and history are already shared. About 55 lines.

### 28. `schema.table` name

`connect/menu.rs:221-236` and `data/grid/sql.rs:34-42`. Owner: path module of `kira-studio`. About
12 lines.

### 29. Sending typed secrets after the dialog closed

`ops/automations/file_dialog.rs:74-100` and `connect/file_dialog.rs:165-195`: same send, same toast.
Owner: `ConfigSecrets`. About 12 lines. Do with findings 2 and 14.

## Order

- 7 with 26. 2 with 14 and 29. 16, 17 and 18 together (same data files).
- 1 touches many files by one line; land it alone.
- Each fix that adds a seam adds its `primitives.md` row in the same commit. Guards named above go
  into `families.ts` with it.

## Nothing found

- `kira-grid`, `kira-markdown`, `kira-ui`: nothing done twice inside them or against each other.
- `kira-editor`: only finding 3.
- Caching and watching: views go through `kira-query`; no second cache or watcher.
- Confirm questions, dialog frame, reveal, clipboard, list keys, pickers: go through their owners.

## Looked alike, not duplicates

- `ade/plan/flow.rs:168-191` prepare retry: uses core's delay and test; the repeat itself is bound
  to a visible question user can cancel.
- `ade-state/board/calendar.rs:114`: day arithmetic, not a date text.
- Graph column drag in `kira-git` against `kira-ui` table sizes: graph fits fixed columns.
- Markdown walk in `data/proof/shot/prose.rs` against `markdown/source.rs`: different output.
- Badge maps, status items, tab kinds and module lists: different content, one shape.
- Key-value console rows against key-value view: already share row list and value column.
