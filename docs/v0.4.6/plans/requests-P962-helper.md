# Requests from the helper session

Append only: need, slice, proposed signature.

## Stream F, early work

- The Docker and script-run restore banners need the restore rows, `pub(super)` in `kira-shell/src/restore/rows.rs`, and `kira-ops` cannot depend on it. Wanted: move `Row`, `RowState`, `script_row`, `docker_rows` to `kira-core`, or expose a shell dialog through a slice hook. Blocks F1 and F4. Open.
- `trigger_words` in `kira-shell/src/running_ops.rs` is private and `kira-ops` `run_trigger_note` repeats three mappings. Wanted: `pub fn run_trigger_words(&Run, &App) -> String` in `kira-core`. Blocks nothing now; F4. Open.
- Operations-panel rows for automation runs (`runOps.ts`, `useAutomationOps.ts`) belong to the shell, stream O. Not built by F.

## Review of stream F early work

- F-1 (important): run rules in `kira-ops/src/automations/runs.rs` (`upsert_run`, `is_live`, `state_label`, `state_variant`, `elapsed_text`, `run_report`) are needed by ADE (E, G), the Operations panel (O4) and the terminal tab, and a slice cannot depend on a slice. Wanted: move them to a `kira-core` module (also home of `run_trigger_words` above), with a `primitives.md` row; reconcile with `RunState` in `kira-core/src/tabs/kinds.rs`. Blocks E's automations block before it is written. Open.
- F-2 (minor): the case-blind "any field contains the query" matcher is hand-written in `oplog.rs`, `log_filter.rs`, `refs_popover.rs` and `kira-ops/src/lib.rs`. Wanted: one shared function in a core crate. Open.

## Stream D, early work

- `base64.workspace = true` in `kira-studio/Cargo.toml`: the `base64` and `base64decode` transforms of D3. The curl parser sits in `kira-api` for this reason. Blocks D3 substitution. Open.
- `primitives.md` rows: `kira_studio::api::reference` (the `{{}}` scan), `kira_studio::api::order`, `kira_api::curl`. Open.
- Optional: a block move with an explicit before or after edge in `kira_core::behaviour::reorder`; `collection_order_for` splices itself. Open.

## Stream C, early work

- `Secret` (`kira_core::work::git_credential`): add `pub fn expose(&self) -> &str`. Blocks only the "show password" toggle of the C1 paste panel. Open.
- `primitives.md` rows: shell word splitting (`kira-studio/src/shell_words.rs`), pasted credential parsing (`kira-studio/src/connections/paste.rs`). Open.

## Slice D1 (branch held, not merged)

- URGENT, blocks the D1 merge: `lint:dup` `rs.prod` goes from 62 to 326 with D1. The clones are `kira-api` against `kira-connect`: panel header and list wiring, search field, row twisty, row shell, name highlight, confirm dialog glue. Both are slice crates, so the shared tree panel must live in `kira-ui` or `kira-core`. Wanted: the owner extracts it, or `## Orders` lets the helper add it there. Open.
- `kira-ui` `mark_highlights`: the range mark records no text, so `toHaveText` on `text-mark` reads `""`. It should carry the range's substring (`mark/text.rs`, `paint`). Blocks one D1 search test. Open.
- `kira-core`: no seam for the `api` module in the new-tab "+" menu (`menu-item-new-request`, `menu-item-new-grpc-request`). Open.
- `kira-ui` `form_select`: option groups, needed by the D3 save dialog (already under "Step 0b, left open"). Open.
- `kira-studio/src/sql/split.rs` `is_space` is `pub(super)`. Wanted: shared, for the BOM before `curl` (finding D-1); `beautify/xml.rs` has its own copy. Open.

## Review of slice D1 (`review-P962-d1-findings.md`)

- URGENT, D1-1: an `InlineEdit` inside a list cannot take typed text. Keys bubble to `virtual_list` (type-ahead, Space, Enter) and then `panel_search`, which opens the search and ends the rename. Fix belongs in `kira-ui/src/list/virtual_list.rs` and `kira-core/src/view/panel_search.rs` (check `kira-ade/src/plan.rs` too). Blocks two D1 rename specs. Open.
- D1-6 adds to the D1 duplication request above: the findings file lists 8 clone blocks with proposed signatures (`row_shell`, `matched_text` in `kira-ui/src/tree/`; `TreePanel`, `tree_scope`, `SearchField`, `header_button` in `kira-core/src/view/tree_panel.rs`). `tree_scope` also fixes D1-2 and D1-7. Open.
- `virtual_list` has no sticky ancestor band (web collections tree has one). Open.

## Question on the 10:05 order

- Does "do not edit `apps/kira-space/**`" cover spec ports in `apps/kira-space/tests`? `P962.md` has each slice port its owed specs. F1 commit `a078ed2f` (09:46, on `stream/p962-f`, not merged) edits `docker-module.spec.ts`, `list-keyboard-docker.spec.ts`, `docker-real.spec.ts`, plus `data-*` attributes in `packages/docker-ui`. Writers are told to stop editing there until answered; F1 is held. Answered 10:20: spec ports allowed.

## Slice C1 (branch held until reviewed)

- O: `kira-ui` `FormCheckbox` mark: add `.data("slot","checkbox")`. Blocks `datagrip-import` preview list and part of `tree` "project tree". Open.
- A: `Tree::set_visibility(connection_id, TreeVisibility, cx)`; a saved filter relies on the backend push, which mocked specs do not send. Open.
- A: console default store and `set-as-default` seam; seams for `count-rows`, `count-documents`, `saved-filters`; S3 bucket upload menu item. Blocks `tree` "project tree". Open.
- A: expose `is_leaf` (`kira-studio/src/tree/rows.rs`). Open.
- A: `is_space` (`kira-studio/src/sql/split.rs`) shared; needed by paste (C-2), curl BOM (D-1), `beautify/xml.rs`. Open.
- O: move the `configForm.ts` port (`config_form.rs` in `kira-connect`) to `kira-core`; D2 and F3 need it. Open.
- O: `virtual_list` sticky ancestor rows, marked `tree-sticky-row` with `data-path`, `data-depth` (same as the B1 and D1 asks). Open.
- O: GPUI path for `expectHighlighted` (`packages/workbench/src/testing/ui/codeEditor.ts`). Blocks `connection-files` and `connection-form` cases. Open.
- `tabs-scope-db`: one case needs `api-start` (D), the v7 `terminalId` case belongs to the terminal owner. Open.

## Slice F1 (branch held: spec-port question above)

- `@web` count is 160, lock allows 158 (`specLock` fails). New tests at `docker-module.spec.ts:278` and `:388` (written before the 10:05 order). Wanted: fold into existing `@web` tests or drop, or raise the lock with `specLock.ts --row f`. Tied to the spec-port question. Open.
- O: shared restore dialog. Move the drawing part of `kira-shell/src/restore/dialog.rs` to a shared crate or open it through a slice hook (rows, excluded ids, pending, call error, submit, dismiss). Blocks the F1 banner, F2, F4. Open.
- O: `virtual_list`: a callback for click, Space and Enter only; `on_select` also fires on arrow moves. `kira-ops` works around it (`RowFocus::watch`). B's `on_move` may cover it. Open.
- O: `kira_ui` `log_lines`: filter matches marked as `text-mark`. Open.

## Review of slice C1

- O: the config-file dialog shell and draft logic (web `ConfigFileDialog.vue`, `useConfigFormDraft.ts`) sit inside `kira-connect`; D2 and F3 will copy them unless they move to a shared crate (extends the `config_form.rs` ask). Open.
- A: `is_leaf(node, key_browser)` public in `kira-studio/src/tree/rows.rs`: the only clone block C leaves in `lint:dup`. Open.

## Chapter tip

- `lint:rules` is red on the chapter tip: `check-tokens` reads the test string at `kira-studio/src/celleditor/detect.rs:448` (`0xdeadbeefdeadbeef`) as a colour literal. Lane A. Open.

## Slice C2

- O: routed masking prompt ("Review masking"): `kira-shell/src/prompts/mod.rs` `supported()` lacks `Kind::MASKING`; a seam for slices. Blocks one `connection-mask-review` case. Open.

## Slice D2

- O: `kira-ui` `secret_input` eye: pressed state (`aria-pressed`) and a tooltip while disabled. Blocks 2 `secret-reveal` tests. Open.
- O: `kira-ui` menu: ArrowRight does not focus the submenu item. Blocks the `api-variables-matrix` share test. Open.
- O: a generic one-model `DialogHost` in `kira-core` (copies: `kira-api` environments, `kira-data` `schema_dialog`). Open.
- O: `kira-ade` `auto_scroll` shared, for the collections drag (D1-10). Open.

## Slice F2

- O: `base64.workspace = true` in `crates/kira-ops/Cargo.toml` (and its `Cargo.lock` line), for Docker exec (`ExecWrite` takes base64, `DOCKER_EXEC` events carry it). Blocks `ExecView`, the Terminal tab and 2 `docker-module` terminal specs. Open.

## Web app bug, found by the C2 review (ships on `main`)

- IMPORTANT (C2-4): `CONNECTION_FIELDS` in `apps/kira-space/frontend/src/studio/project/connection/form.ts` lacks `mcp.tables` and `mask_review`. The dialog saves only listed fields (`useConfigFormDraft` `diffLeaves`), so limiting MCP tables or changing column mask review in the web app is never saved. Helper does not change web code; main decides who fixes. Open.

## Slices D1 and D2 (branch `stream/p962-d`, tip `b9ee64c5`)

- QUESTION: `lint:dup` `rs.prod` is 64 (baseline 30). D's only clones are 3 pairs, `kira-api` `environments/dialog.rs` against `kira-data` `console/schema_dialog.rs`, removable only by the one-model `DialogHost` in `kira-core` (asked above). May D land before that, or does it wait? Held meanwhile. Open.
- O: `tree_scope` builds the list itself, so a slice cannot call `virtual_list(..).sticky(..)`. Wanted: a sticky option, e.g. `TreePanel::sticky_row(index)`. Open.
- O: `lint:rules` `conventions` is red on the chapter: spec-lock rows missing for `kira-testhost/src/tree.rs`, `kira-ui/src/mark/{record,text}.rs`, workbench testing `driver/{host,selectors}.ts`. Open.

## D2 landed

- Landed D2 (tip 6f4b90a5) per the order. `lint:dup` `rs.prod` 64.
- Red on the chapter, not from D: `tokens` (`kira-editor/src/view.rs:430`, `.opacity(0.)`), `conventions` (spec-lock rows
  missing: `kira-testhost/src/tree.rs`, `kira-ui/src/mark{,/record,/text}.rs`,
  `packages/workbench/src/testing/ui/{codeEditor.ts,driver/host.ts,driver/selectors.ts}`).

## C3: two `kira-shell` seams (blocks db.query extras, db.exemption)

- db.exemption draws db.query's body, private `QueryBody` in `kira-shell/src/approvals/kinds.rs`. Move it to
  `kira_core::view::approval::query_body(...)`, or let C edit `kira-shell/src/approvals` to register db.exemption.
- "Review result before it is sent" (web `ReviewResultOption.vue`) has no hook. Add
  `ApprovalKind::footer_option(&self, item, view, cx) -> Option<AnyElement>`, drawn left in the dialog footer, used by
  db.query, db.exemption, exec.run.
- Also: `kira-data/src/grid/privacy.rs` should use `MaskKind::{LISTED,label,correlates}`; `approvals/kinds.rs` should
  use `mcp::Enforcement::message`; `primitives.md` rows for `kira_studio::connections::mcp` and `mask::review`.

## `VirtualList` drops keys when a row holds focus (regression, CI red)

- Since bba93ff8, `VirtualList::key_down` returns unless the list's own handle is focused. All 4
  `list-keyboard-docker` specs fail (no arrows, Home/End, Enter, menu key); they have no pending keys. No kira-ops
  workaround. Want: opt-in for host-named row handles, or skip only for text inputs.

## Landed F1 fixes, F2, C1, C2

- On the chapter. `lint:rules` red only on `tokens` and the 7 spec-lock rows above. `lint:dup` red (`rs.prod` 313):
  `config_form.rs` (kira-connect vs kira-studio/environments, ours to fix), docker detail/overview (ours),
  `kira-review` diff/file view and `schema_dialog.rs` (yours/A).
- F1-15 needs a window-visibility seam in kira-core. F1-20: `row_height` duplicates `kira-connect/src/panel.rs` and
  belongs in kira-core.

## Spec lock chain gap

- `spec-lock/p962-a.json` has no row for `kira-ui/src/mark/record.rs` from `209b7dc4` to `475f3698`, so
  `specLock.ts --row` refuses for every stream. The owner of that change must add it, with the other missing rows.

## C3 still blocked on `kira-shell`

- 6 specs fail only for lack of the seams: `approvals-db-select` (2), `connection-mcp-{expensive,timeout,masked}`,
  `connection-mask-review` (masking prompt). C3 `db.response` needs `query_body` too.

## `list-keyboard-docker`: needs a `kira-ui` patch (frozen for us)

`module-actions:192` is fixed. The 4 `list-keyboard-docker` specs stay red: docker rows own focus handles (specs assert
the row is focused) and `kira-ops` cannot reach the list handle. Proposed, untested, in `kira-ui/src/list/virtual_list.rs`:

1. `VirtualList` field `focusable_rows: bool` (default false), builder `focusable_rows()`, passed into `KeyContext`.
2. `KeyContext::key_down` guard: `let focus = self.state.read(cx).focus.clone(); if !(focus.is_focused(window) ||
   (self.focusable_rows && focus.contains_focused(window, cx))) { return; }`

Then `.focusable_rows()` in `kira-ops` `docker/panel.rs:364,470` and `docker/overview.rs:443`. Apply it all, or say and
we apply ours.

## F2 Docker exec and F3/F4 (from stream F)

- Docker exec: `TerminalStore` (`kira-core`) is hard-wired to `TERMINAL_SERVICE_*`. Want a per-tab transport seam
  (open, write, resize, close, output feed) that `kira_terminal::TerminalView` can show. `base64` waits on it.
- Script-run tab badge: `kira-shell` `Hooks::run_state` returns `None`.
- A slice hook for a terminal tab header (script-run strip, `PreparedScriptBar`).
- Operations rows for automation runs; a row-height parameter on `tree_scope`; a shared move-to-collection menu
  builder; the config-file dialog shell and draft logic in a shared crate.
- Automations is off the chapter until F3/F4 are whole.

## From D4

- `kira-editor`: paint find matches without a "current" one (the Raw pane's second document shows one too), and a
  public helper for the find-bar labels (clone between `kira-api/src/http/find.rs` and `find_panel.rs`).
- `kira-ui`/`kira-testhost`: HTTP request table cells paint text no mark records; they look about one character wide
  (inferred, not measured). `http-raw.spec.ts` "the editor" fails on it and is not in the pending list.

## Closure at 5c26ad6c0c

Supersedes every "Open" line above. Read from source and the phase check log (green on `ff56fc2fad`); no spec was run for this
section. "Served" means the seam is in the tree.

Served: restore rows and dialog (`kira-core/src/restore.rs`); run rules and `run_trigger_words` (`kira-core/src/runs.rs`);
`matches_query`; `base64` in `kira-studio` and `kira-ops`; `Secret::expose`; `primitives.md` rows for `api::reference`,
`api::order`, `kira_api::curl`, shell words and paste; `is_space` and `is_leaf` public; range mark text and `log_lines`
`text-mark`; new-request menu items (`kira-api`); submenu opens with its first row highlighted on ArrowRight; `DialogHost`;
`edge_scroll`; `TreePanel::sticky_row`; `row_shell`, `matched_text`, `tree_scope`, `SearchField`, `header_button`;
`Tree::set_visibility`; checkbox `data-slot`; `expectHighlighted` GPUI path; secret eye pressed state and tooltip; config form
leaves in `kira_studio::environments::config_form`; `mcp.tables` and `mask_review` in the web `CONNECTION_FIELDS`;
`virtual_list` `on_select`, `on_move` and `on_open`; Docker exec transport; `lint:dup`, `lint:rules`, `specLock` and `@web`
count (phase check).

Stays open:

- Masking prompt: see `requests-P962.md`.
- Explicit before or after edge in `behaviour::reorder`: optional, not built. `form_select` option groups are served
  (`forms/choice.rs` `Listed::groups`).
