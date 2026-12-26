# P971 duplication review: whole GPUI app

Tree: `4a5d98e4df10f825a9750c37761585470b8aeb1f`. Scope: every crate in
`apps/kira-space-gpui/crates` on that tree, not a delta. Findings only, no code changed.

Counts: 18 findings. High 0, Medium 5, Low 13.

Paths are short: `x/y.rs` is `apps/kira-space-gpui/crates/kira-x/src/y.rs`. Sizes are estimates of
lines removed, from reading. Line numbers are the start of each site.

## Method

- Read `docs/architecture/primitives.md`, the `gpui-*` families in `scripts/dedup/families.ts` and the
  earlier whole-app review, `review-duplication.md`. Its open findings were checked again.
- `codegraph_explore` for each feature group. Two clone scans and one same-name scan over all crates
  gave candidates. Both sides of each finding were read.
- No build, lint, test or guard run.

Severity: High is a repeat that already behaves wrongly for a user. Medium is a feature or recipe with
two or more owners. Low is a small helper or shape.

## Medium

### 1. Connection file dialog beside the config pane (carried, earlier finding 2)

State: fixed. The connect dialog is a `ConfigPane`; the run file and API variables dialogs use the
pane's `load`, `SecretPane`, `text_savable`, `revert` and `error_at`. Guard `gpui-config-error`.

- `connect/file_dialog.rs` implements no `ConfigPane`. It has its own `pointer_error` (476),
  `unclaimed` (485), `can_save` (502), `follow` (508), `save` (535), `cancel_form_waits` (642),
  `discard` (647), `refetch` (658) and two `Debounce` waits (225).
- The other three config dialogs use the owner: `api/environments/dialog.rs:844`,
  `ops/automations/file_dialog.rs:520`, `ops/repo_file/mod.rs:339`.
- `api/environments/dialog.rs:353,359` writes `error_for` and `unclaimed` again although it implements
  `ConfigPane`.
- Drift: `config_pane::error_for` skips a problem with an empty path. The connect and API versions do
  not.

Owner: `editor/config_pane.rs`. It needs a seam for typed secrets written on save, and for the hash
last seen. Size: 100 to 130 lines.
Guard: `config_draft::covers` or `config_form::covers` outside `config_pane.rs`. Exception:
`ops/automations/file_dialog.rs:378`, which marks a section with an error.

### 2. Opening a read a view owns

Recipe: `Key::new(method, args).ok().map(|key| Query::new(&key, keep, cx))`, sometimes an `observe`,
then `.as_ref().and_then(|q| q.state(cx).data)` at each draw. 32 sites in 27 files:

- `ade/status.rs:49`
- `api/environments/data.rs:68,71,74,77`, `api/environments/problems.rs:44`,
  `api/environments/secrets.rs:28`, `api/environments/status.rs:43`, `api/http/dialogs.rs:288`,
  `api/panel.rs:132`
- `connect/file_dialog.rs:241,244`, `connect/masking_prompt.rs:58`, `connect/panel.rs:95`,
  `connect/mcp_settings/connections.rs:57`, `connect/mcp_settings/exec.rs:87`,
  `connect/mcp_settings/server.rs:114`
- `core/runs.rs:53`, `core/view/agent_start.rs:177`, `editor/config_pane.rs:171`,
  `ops/automations/restore.rs:44`
- `review-window/files/mod.rs:53`, `review-window/files/pane.rs:71,126`,
  `review-window/review/agent.rs:81`, `review-window/review/sync.rs:86,89`,
  `review-window/review/working.rs:79`
- `shell/agent_usage.rs:111`, `shell/config_sync/review.rs:112`, `shell/settings/hosts.rs:707`,
  `shell/settings/mcp_kept.rs:71`, `shell/settings/mod.rs:85`

Around it:

- About 45 `and_then(|q| q.state(cx).data)` reads.
- `Followed` in `shell/settings/mod.rs` is a local version of the missing owner.
- `Query::watched` (`query/query.rs:87`) covers part of it and has two callers,
  `ade/workflows.rs:77,271`.
- The environment list is read twice with the same query, follow and getter:
  `api/environments/data.rs:65` and `api/environments/status.rs:40`.
- Drift: most sites drop a key error without a word. `ade/workflows.rs:77,271`, `ade/agents.rs:191`
  and `editor/config_pane.rs:171` log it.

Owner: `query/query.rs`, one `open(method, args, keep, cx)` that logs the key error, observes, and
gives `data(cx)`. Extend `Query::watched`, add no second type. Size: 120 to 150 lines.
Guard: `.map(|key| Query::new(&key` outside `kira-query`.

State: fixed. `Query::open`, `Query::watched` and `Answer::data` in `query/query.rs`; family
`gpui-query-open`, with no exception. The environment list is read by `environment_list` in
`api/environments/data.rs` for both views. `connect/file_dialog.rs` moved with finding 1.

### 3. Text box that follows a model value

- Keyed boxes with last seen value: `ops/automations/form_parts.rs:15` (`Boxes`, `BoxHost`).
- Same idea by hand: `ops/automations/params.rs:92` (`ParamsForm::input`), `api/http/tables.rs:283`
  (`TypeInputs`, `sync_types`), `api/environments/dialog.rs:99,376,549` (`hosts`, `shown`),
  `api/request/popover.rs:57` (`fix`).
- The bare step "set it if it differs": `connect/file_dialog.rs:930,939`, `api/grpc/view.rs:241`,
  `api/grpc/schema.rs:129`, `api/http/view.rs:284`, `api/http/tables.rs:298`,
  `api/http/dialogs.rs:888`, `shell/settings/cache.rs:160`, `ui/forms/field_table.rs:251`.

Owner: `ui/forms/input.rs`, `sync_value(input, value, window, cx)` beside `sync_placeholder` (918).
`Boxes` moves to a shared crate as the keyed owner over it. Size: about 100 lines.
Guard: `.value() != ` followed by `set_value`, outside `kira-ui`. The dirty checks in
`shell/settings/hosts.rs:544` and `git/worktree_dialog.rs:482` set nothing and stay.

State: fixed. `sync_value` in `ui/forms/input.rs`; `Boxes` in `ui/forms/boxes.rs`, also used by
`ParamsForm` and the environment dialog. `TypeInputs` calls `sync_value`. The `fix` boxes in
`api/request/popover.rs` follow no model value and stay. Family `gpui-value-sync`, with no
exception: `connect/file_dialog.rs` calls `sync_value` too.

### 4. Find state over an editor

State: fixed. `FindField` (`kira-editor`) holds input and toggles for the three bars; the toggle
match is `FindOption::flip`. Guard `gpui-find-option`.

- Three holders of input, case, word and regex flags, and stepping over `kira_editor::FindQuery`:
  `editor/find_panel.rs:36`, `data/text_find.rs:14`, `api/request/find.rs:20`.
- The option toggle match is written four times: `editor/find_panel.rs:78`, `data/text_find.rs:127`,
  `api/request/find.rs:239`, `data/find.rs:389`.
- The step from query to `FindOptions` is written by hand at `editor/find_panel.rs:106`,
  `api/request/find.rs:225` and `data/find.rs:360`.
- `find_bar` (`ui/panel/frames.rs:639`) shares the drawing only.

Owner: `FindOptions::toggle` in `ui/panel/frames.rs` for the match. `editor/find_panel.rs` for the
state, with `data/text_find.rs` and `api/request/find.rs` on it. The grid's own matching in
`data/find.rs` stays: it scans pages and filters rows. Size: 80 to 100 lines.
Guard: `FindOption::WholeWord =>` outside `kira-ui`.

### 5. Column sizing of the approval preview table

State: fixed. The preview sizes its columns with `ColumnSizes`, which gained an upper bound, a key
step, `reset` and string ids. Guard `gpui-column-drag`.

- `shell/approvals/kinds.rs`: own `ColumnDrag` (2709), widths and grip handles in `Preview` (2726),
  grip with key steps and reset (2910), drag handler (3248).
- Owner today: `ui/table/sizes.rs:19-145` (`ColumnDrag`, `ColumnSizes`), used by `data/stream/rows.rs`.
  `primitives.md` says a table's grips come from `ColumnSizes`.

Missing in the owner: an upper bound, a reset to a measured width, and column ids that are not
`&'static str`. Row height drag in the same table has no second site and stays.
Size: 80 to 120 lines.
Guard: `struct ColumnDrag` outside `kira-ui` and `kira-grid`.

## Low

### 6. Number and switch rows of the settings pages

State: fixed. `NumberField::ranged` and its `headed`, `Switch` constants in every draft pane;
`cli_tools`, `config_sync` and `hosts` had no site. The mobile port check calls `range_error`.
Guard `gpui-whole-number-check`, on the whole-number message rather than the function name.

- Nine number fields build `NumberField::new` with a `range_error` closure that states the bounds
  twice, then `resetter`, `reshow`, `headed` and `render`: `shell/settings/api.rs:83,103,121`,
  `cache.rs:65`, `advanced.rs:51,69`, `git.rs:67,88`, `appearance.rs:101`.
- Switch rows by hand: `appearance.rs:219`, `capture.rs:173`, `agent.rs:258`, `advanced.rs:168,203`.
  `api.rs:203` already draws its switches from a table.

Owner: `shell/settings/rows.rs`: `NumberField::ranged(range, message)`, a render with heading and
reset, and the switch table from `api.rs`. Size: 120 to 150 lines, all in one folder.
Guard: `range_error(` outside `rows.rs`.

### 7. Toggle row bound to a view

`single_pick` with outline variant, `ToggleSize::KiraLg`, items mapped by hand and a weak update. 13
sites: `ops/choice.rs:29`, `connect/file_form.rs:525`, `connect/mcp_settings/exec.rs:162,288`,
`connect/mcp_settings/rule_dialog.rs:376`, `connect/mcp_tab.rs:73`, `api/http/settings.rs:254`,
`api/environments/dialog.rs:465`, `shell/settings/data.rs:66`, `shell/settings/rows.rs:221`,
`shell/settings/api.rs:173`, `git/worktree_dialog.rs:427`, `git/repo_settings.rs:243`.
`ops/choice.rs` and `rows.rs` `choice` are two local owners.

Owner: `kira-core` view, one `choice(id, items, selected, cx, set)` over `toggle_items` in
`core/text.rs`. Size: 70 to 100 lines.
Guard: `ToggleSize::KiraLg` outside that owner.

State: fixed. `choice` and `framed_pick` in `core/view/choice.rs`, all 13 sites; family
`gpui-framed-pick`. `rows.rs` and `ops/choice.rs` keep their word mapping only.

### 8. Checkbox bound to a view flag

`form_checkbox` plus a weak update: `git/dialogs.rs:47`, `git/repo_settings.rs:202`,
`ops/automations/form_parts.rs:170`, `api/http/settings.rs:162`, `connect/file_form.rs:754`.

Owner: beside the helper of finding 7. Size: about 45 lines. Guard: none, `form_checkbox` alone is
right.

State: fixed. `view_checkbox` in `core/view/choice.rs`, all 5 sites.

### 9. Redraw each second while something runs

`Interval::new(1 s, cx, |_, cx| cx.notify())`, made when work starts and dropped when it ends:
`core/behaviour/decision.rs:37`, `core/view/run_state.rs:67`, `ops/automations/run_view.rs:182`,
`ops/automations/strip.rs:73`, `ops/automations/side.rs:1432`, `ops/automations/live.rs:152`,
`shell/approvals/mod.rs:207`, `shell/running_ops.rs:155`, `shell/operations/mod.rs:162`.
`ade/setup.rs:98` is near: its tick runs always and notifies only while work runs.

Owner: `ui/timer.rs`, `SecondTick::follow(running, cx)`. Size: about 25 lines.
Guard: `Interval::new(` with `from_secs(1)` outside `ui/timer.rs`. It misses named constants, such as
`TICK` in `kira-core`.

State: fixed. `each_second` and `redraw_while` in `ui/timer.rs`, the 9 sites and `ade/setup.rs`;
family `gpui-second-tick`.

### 10. List popover of the status bar

`shell/host_indicator.rs:74` and `shell/running_ops.rs:212`: same flush `point_popover`, list capped at
`LIST_MAX_H` with thumbs, footer toolbar with one button.

Owner: one helper in `kira-shell`. Size: about 30 lines. Guard: none, two sites.

State: fixed. `popover_list` in `shell/status.rs`, both popovers.

### 11. List kept from a hydrated push

`core/terminals/mobile.rs:14` and `core/work/git_credential.rs:51`: same `Option<Hydrated<Vec<T>>>`,
`follow` and slice getter. The same read of the option stands in `core/scripts.rs`,
`core/work/keep_awake.rs` and `core/agents.rs:181`.

Owner: `query/hydrate.rs`. Size: 20 to 30 lines. Guard: none, single value
holders use `Option<Hydrated<` rightly.

State: fixed. `Held` and `HeldList` in `query/hydrate.rs`; `follow` stays one `hydrate` call.

### 12. Refresh button (carried, earlier finding 16, part done)

Data views share `data/paged.rs:505,513`. Others draw the same tool button with the refresh chord tip:
`git/toolbar.rs:251` (adds pending and a dot), `ops/docker/common.rs:409`, `ops/docker/panel.rs:164`,
`ops/docker/overview.rs:154`, `api/request/chrome.rs:335`, `api/grpc/schema.rs:392`.

Owner: `kira-core` view, moved from `data/paged.rs`. Size: about 30 lines. Guard: none, the label and
tip differ by site.

State: fixed. `refresh_button`, `view_refresh_button` and `refresh_action` in
`core/view/refresh.rs`. `ops/docker/common.rs` keeps its own button: its words differ.

### 13. Error line of a form

`field_error` (`ui/forms/input.rs:1286`) is written again at `ops/automations/form_parts.rs:190` and
`connect/file_form.rs:69`. The inner `div().children(error_text([..]))` also stands at
`ade/agents.rs:283`, `ade/workflows.rs:235`, `core/restore/dialog.rs:343` and
`core/view/agent_start.rs:297`. `shell/settings/llm.rs:380` and `shell/approvals/kinds.rs:2132` only
rename `field_error`.

Owner: `field_error`, plus a form without a test id. Size: 10 to 15 lines.
Guard: `div().children(error_text([` outside `kira-ui`. A path before `error_text` must match too.

State: fixed. `error_block` beside `field_error` in `ui/forms/input.rs`; family `gpui-error-line`.
`add.rs` keeps its padded block.

### 14. Remove button of a form row

`ops/automations/file_params.rs:620` and `ops/repo_file/form.rs:238` (adds tooltip and disabled). In
`ops/repo_file/form.rs` the environments section (526) and the services section (610) also repeat rows,
empty line, error and add button.

Owner: `kira-ui` controls for the button, one section helper inside `form.rs`. Size: about 40 lines.
Guard: none.

State: fixed. `remove_button` in `kira-ui` controls; `list_section` in `ops/repo_file/form.rs`.

### 15. Reload and save of an ADE file pane

- `ade/agents.rs:564` and `ade/workflows.rs:183`, both `reload`: read again, then either clear the
  error, overwrite and save, or reset. A failure logs a warning.
- `ade/agents.rs:242` `write` builds `GuardedDraft::save_call` (`core/behaviour/draft.rs:155`) again
  with a shared cell. `ade/workflows.rs:154` uses the owner.

Owner: a default `reload` in `ade/draft_editor.rs` `DraftPane` over one `reread` future, and
`save_call`. Size: about 50 lines. Guard: none, two sites.

State: fixed. `DraftPane::reload` is the one body over each pane's `reread`; both writes go through
`save_call`.

### 16. Body language from a content type

State: fixed. One `code_language` in `kira-api`'s crate root; the raw edit passes `wide: false`.

`api/curl.rs:589` and `api/raw_text.rs:122`, both `code_language`: two tables of one map. They differ on
`+json`, `+xml`, `text/javascript`, letter case and parameters. A comment in `raw_text.rs` says its table
is narrower.

Owner: one function in `kira-api`, with the narrower rule stated as an option if it must stay.
Size: about 10 lines. Guard: none.

### 17. Reconnect in data tabs

- `data/definition.rs:245` and `data/browse.rs:314`: identical `reconnect` over `view::reconnect`.
- The full size mark around `disconnected_panel`: `data/grid.rs:543`, `data/documents.rs:580`,
  `data/stream.rs:550`, `data/browse.rs:606`.

Owner: `data/view.rs`. Size: about 20 lines. Guard: none.

State: fixed. `reconnect_to_load!` and `disconnected_pane` in `data/view.rs`; `definition.rs` keeps its flex mark.

### 18. Dialog host of the connect crate

State: fixed. `ConnectHost` holds five `DialogHost`s and draws only the top one; `follow_host` keys the
file dialog by its file; the import dialog's own model goes through `DialogHost::show`. Guard
`gpui-dialog-layer`.

- `connect/dialogs.rs:20-277`: `Layered`, `Dialogs` and `ConnectHost` keep five dialogs, five layer slots
  and their order by hand.
- `core/view/dialog_host.rs:36` `DialogHost` does this for one dialog. Screens in `kira-ade`,
  `kira-api`, `kira-data`, `kira-ops`, `kira-review-window`, `kira-shell`, and `connect` itself in two
  files, use it.
  `ops/automations/host.rs:27` shows how window state drives it.

Care: only the top connect dialog draws, the file dialog is keyed by its file, and the import dialog is
a store of its own. Plan this against those three needs before moving it.
Owner: `DialogHost`, with the `Slot` seam of `kira-ops` moved to `kira-core`. Size: about 80 lines.
Guard: `LayerSlot` outside `kira-core`, with the present non-dialog users as exceptions.

## Order

1. Findings 2 and 3 first: most sites, and finding 1 touches the same lines.
2. Finding 1, then 18: both in `connect`.
3. Findings 7 and 8 together, then 6.
4. The rest in any order.

Each new owner needs its `primitives.md` row, and a `families.ts` entry where a guard is named above.

## Earlier findings checked again

| Earlier finding | State |
|---|---|
| 2 config file dialog | open, finding 1 |
| 6 commit walk | done, `git-state/walk_reader.rs` |
| 7 per-window state | done, no map keyed by `WindowId` left |
| 11 hand timer | done as `Interval`, rest is finding 9 |
| 16 refresh and stop buttons | part done, finding 12 |
| 18 saved list actions | done, `data/saved_row.rs` |
| 19 menu item helpers | done, thin wrapper left in `data/grid/menu.rs` |

Earlier finding 17 (filter bars per view) was dropped by decision and is not raised.

## Looked alike, not duplicates

- Tree walks in `ui/tree/rows.rs`, `studio/api/tree.rs`, `studio/tree/rows.rs`,
  `connect/filter_tree.rs`: different input and filter rules.
- Tokenizers of the request line, the CLI and XML: different grammars.
- `RadioOption` and `ContextMenu` in `kira-core` against `kira-ui`: model against drawing.
- HTTP and gRPC history, and their `status_chip`: shared base already, own fields only.
- `send_secrets` in ops and connect: both on `send_typed`.
- Git credential and pairing prompts: shared footer and chord, own content.
- `error_line` in `review-window/review/mod.rs:52`: a cut toolbar message over `failure_words`.
- `refresh_button` in `ade/plan.rs:837` and the review sync fetch: other action, other words.
- `code_language` in `shell/operations/words.rs:159`: picks by operation, not content type.
- Grid event routing in `data/proof/step.rs` and `data/console/view.rs`: five lines each.

## Not covered

- `kira-testhost`, the gallery, test code, generated `kira-wire`, `vendor/`.
- The Vue app, `packages/` and Go code.
- Low clone pairs left unread: `file_io.rs` in the review window, tree twisty drawing
  (`connect/filters_dialog.rs:357`, `data/doc_list.rs:297`, `ui/tree/row.rs:196`), small `copy`,
  `is_word` and `escape` helpers.
- Proposed guards were not run, so their false positives are unknown.
