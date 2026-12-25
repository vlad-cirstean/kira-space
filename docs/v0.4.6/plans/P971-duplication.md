# P971 duplication review: native GPUI app

- Reviewed commit: `614c0aafa82f6336bc1fbbae0745be67ae5e020a`. Scope: `apps/kira-space-gpui/crates/**`,
  production code. Duplication only. Read-only: nothing built, linted or tested.
- Method: `codegraph_explore` per topic, name-collision scan, token near-duplicate scan over 10,410
  functions (88 clusters), then reading each body named here.
- Paths drop `apps/kira-space-gpui/crates/` and the `kira-` prefix; `src/` is implied
  (`ops/docker/restore.rs` is `kira-ops/src/docker/restore.rs`).
- Sizes are estimates from reading, not measured.
- Not repeated: families ratcheted in `scripts/dedup/baseline.json` (bar, card, dialog-primary,
  form-submit, hand-field, hand-press, hand-row, list-key-arms, query-state, raw-control, row-menu,
  submit-chord, table-head, toned-error, tool-button), items P965 and P970 closed or declined.

Counts: high 3, medium 10, low 15.

## High

### H1. Call state kept by hand instead of `AsyncAction`

`core/behaviour/action.rs:12` owns pending, error, re-entry and latest-wins. 43 files use it. These
keep a `bool`, an error field and a detached spawn instead:

- review-window: `review/actions.rs:226` `open_files`, `review/send_bar.rs:104` `send`, `:134` `copy`,
  `review/sync.rs:127` `fetch`, `:150` `update_side`, `review/agent.rs:206` `start`.
- ops: `docker/restore.rs:126`, `automations/target.rs:114`, `automations/outcome.rs:145`
  `resume_run`, `automations/restore.rs:352` (dismiss).
- data: `console/schema_dialog.rs:175`, `objects.rs:232`, `definition.rs:196`, `keyvalue/edit.rs:262`,
  `stream/write.rs:126`, `documents/edit.rs:206`.
- api: `ops.rs:463` (two chained calls), `environments/secrets.rs:118`.
- review: `file_view.rs:525` `read_fresh`, `:632` `persist`.
- shell: `approvals/kinds.rs:1806`, `:1906` `remove`, `restore/mod.rs:149` `submit`,
  `prompts/work.rs:52-125`: `Act { pending, error }` with `settle`, `run`, `press` is a complete second
  `AsyncAction`.
- git, git-state, ade: `git/repo_settings.rs:186`, `git-state/review_request.rs:125` `reload`,
  `ade/plan/flow.rs:125` `run_asking`.
- Dialog work that must outlive its dialog: `ops/automations/run_dialog.rs:209`,
  `ops/automations/confirm.rs:247` with its helper `held` `:509`, `ops/automations/restore.rs:275`,
  `api/http/dialogs.rs:361`.

Owner: `core/behaviour/action.rs`. It already has the most users and the tests.

Differences that matter when merging:

- `AsyncAction` holds its task, so dropping the view drops the wait. A detached site still runs its
  follow-up (invalidate, bind tab, answer a waiter). Add `run_held`; decide per site.
- Some follow-ups need a `Window` (`spawn_in`, `update_in`). Add `run_in`.
- Re-entry: `target.rs`, `resume_run` and `kinds.rs` `remove` have no guard of their own. `run` adds one.
- Error text: review-window (`actions`, `send_bar`, `sync`, `agent`, `files/pane.rs:371,577`,
  `files/search.rs:196`), `data/definition.rs:222` and `shell/prompts/work.rs:73` show
  `error.to_string()`. Others show `kira_query::error::error_text`, which has a fixed sentence for
  `E_CONTRACT`. Same failure reads differently per screen. Merge onto `error_text`.
- `resume_run` and docker restore act on an `Ok` that carries per-item errors. Keep that in `done`.
- Not a target: `review-window/files/search.rs:165` counts starts to replay early events;
  `data/console/view.rs:342` connects through `view::connect`.

Size: about 300 to 400 lines. Guard: new family `hand-pending`,
`\.(saving|pending|busy|opening|sending|loading|starting|fetching|updating|copying|resuming|removing|writing|retrying)\s*=\s*false`
in a body with `cx.spawn`, outside `core/behaviour`. Ratchet the kept sites.

Part of the same item: `query/mutate.rs` (`Mutation`, `Optimistic`, `Write`, 190 lines) is a third
primitive for the same job. Only `query/acceptance.rs:153,204,236,283` uses it; no production caller.
Delete it with those tests and drop `Mutation` from the server-state row of `primitives.md`. Optimistic
lists are owned by `core/behaviour/optimistic.rs`.

### H2. Grid keeps its own page host

- `data/paged.rs`: `PageHost` with `Chrome` `:45`, `load_if_due` `:131`, `stale` `:170`, `send_read`
  `:182`, `send_count` `:201`, `stop` `:228`, `reconnect` `:250`, `reconnected` `:255`. Documents,
  key-value and stream views use it.
- `data/grid.rs`: own `loading`, `counting`, `reconnecting` fields and `load_if_due` `:315`, `stale`
  `:310`, `count` `:545`, `refresh` `:613`, `stop` `:624`, `reconnect` `:630`, `reconnected` `:641`.

Bodies match. Owner: `data/paged.rs`; `DataView` holds a `Chrome` and implements `PageHost`. Difference:
grid `load_then` `:327` runs `after_load` callbacks with a `landed` flag after `loading` clears. Give
`PageHost` a `landed` hook, default empty; do not move callbacks into every view. Size: about 100
lines. Guard: none; one site, and the trait then forces the shape.

### H3. Secret reveal written three times

- `api/environments/reveal.rs:22-190` `Revealer`, `Revealed`.
- `connect/file_secrets.rs:19-231` `SecretField`.
- `shell/approvals/kinds.rs:1755-1845` `reveal`, `show`, `hide`, `confirm`; grace constant `:96`.

All send, read outcome `revealed`, `cancelled`, `confirmation-required` or error, ask to confirm, send
again, then hide after a grace time.

| | api | connect | approvals |
|---|---|---|---|
| Grace | 5 min | 5 min | 60 s |
| Late answer | no token | `asked` counter | `asked` counter |
| Value | zeroising `Secret` | into the input | plain `String` |
| Keys | many | one | one |

Owner: new `core/view/reveal.rs`, keyed, always with token and always with the `Secret` wrapper. Grace
is a parameter; web has one value (`TIMING.revealGrace`), so confirm whether 60 s is meant before
unifying it. Size: about 150 lines. This is security-relevant: with no token,
an api answer that lands after `forget_history` puts the value back. Guard: `"confirmation-required"` outside the owner.

## Medium

### M1. "Wait for a call, hand the answer to the view, notify" helpers

`git-state/scope.rs:194` `listing`, `:208` `reading`; `api/environments/actions.rs:33` `run`;
`ops/docker/edit_store.rs:242` `settle`; `data/view.rs:218` `answered`; `review/parts.rs:6`
`when_read`; `shell/prompts/work.rs:59` `settle`; `ops/automations/confirm.rs:509` `held`.
"Read once, log on failure" by hand: `core/update.rs:134`, `:316`, `core/repos.rs:184`,
`core/work/keep_awake.rs:37`, `git-state/repo_settings.rs:70`. About 210 raw `.wait().await` sites
exist; sampled, not all read.

Owner: `core/behaviour`: `answered`, `answered_in` (window), `listed` (log on failure). Differences:
window or not, notify or not, returned `Task` or detached. Return the `Task`, let the caller detach.
Size: about 120 lines now. No guard: a raw await is often right. Do with H1.

### M2. Latest-wins counters by hand

`AsyncAction::run_latest` and `abort` do this. By hand: `git/dialogs.rs:20` `keep_latest`,
`api/environments/history.rs:56,91`, `api/request/history.rs:169,195`, `api/environments/secrets.rs`
`opened`, `core/repos.rs:185,218`, `review/diff_view.rs:195`, `review/review/layer.rs:141,176`,
`git-state/change_requests.rs:163`, `git-state/review.rs:168-235`.

`layer.rs` holds the task and counts turns; replacing the task already drops the old answer, so the
counter is dead weight. Keep: `core/repos.rs` reorder (read and write share one counter by design).
`git-state/repo_settings.rs` bumps its revision on pushes as well as reads: keep. Counters also
void an answer on close; call `abort` there. Size: about 80 lines. Guard: none reliable (`+= 1` is too
wide).

### M3. "Copied" state and copy buttons

Owner: `ui/controls/tool_button.rs:56-137` `Copied`, `copy_button`, 1500 ms. Two production users:
`api/http/raw.rs:79`, `shell/approvals/exec_card.rs:562`.

- Same state by hand: `ops/automations/run_log.rs:31-128`, `review-window/review/send_bar.rs:41-155`,
  `shell/prepared_bar.rs:36-95`, `shell/operations/mod.rs:84-134,341` with `detail.rs:360`.
- `ade/links.rs:1235` sets `copied` with no timer. The check stays until the strip changes (`:353`),
  and nothing is announced. Defect from the missing owner.
- Copy buttons with no check at all: `ade/workflows.rs:141`, `ade/port.rs:703`,
  `connect/mcp_settings/exec.rs:224`, `shell/settings/cli_tools.rs:114` (same CLI step list as
  `exec.rs`), `shell/settings/hosts.rs:651`, `shell/approvals/kinds.rs:3279`,
  `ops/automations/outcome.rs:246`, `ops/docker/detail.rs:164,467`, `ops/docker/resource.rs:39`,
  `ops/docker/logs.rs:336`.

Extend `CopyButton` with label, size, variant and an async text source (`send_bar`, `run_log` build text
late). Adding the check to plain buttons changes behaviour; the web screen decides per site. Size: about
150 lines. Guard: `clear_copied|\bcopied\s*=\s*true` outside `ui`.

### M4. Copy, announce, menu row

`data/view.rs:561` `copy_item`, `data/grid/menu.rs:51` `write_clipboard`, `data/browse/menu.rs:26`,
`data/console/view/documents.rs:64`, `git/pane.rs:89` `copy_item`, `:105` `copy_path_item`,
`git/detail_pane.rs:201`, `git/repo_list/menu.rs:208`, `connect/menu.rs:76`,
`shell/operations/mod.rs:351`, `shell/approvals/kinds.rs:1882`, `api/menu.rs:179`. Same menu row but
silent: `core/view/tabs.rs:246`, `ade/plan/menu.rs:212`, `api/environments/table.rs:223,313`.

Owner: `core/announce.rs` `copy(text, said, cx)`, plus one core `copy_item` for menus. Differences: text
built early or on click (take a closure); git speaks through `PaneEvent::Say` (see L15). Size: about
80 lines. Guard: `write_to_clipboard(` followed by `announce(` in one body, outside the owner. P970
declined a guard on bare `write_to_clipboard`; this one matches only the pair.

### M5. Percent codecs, seven hand-written

- Decode: `terminal/paths.rs:88` equals `studio/api/template.rs:53` (strict). `api/curl.rs:562` is
  strict, reads `+` as space and falls back to raw text. `studio/path.rs:22` is lenient: keeps malformed
  escapes.
- Encode: `studio/api/template.rs:40` equals `connect/uri.rs:9`; `api/curl.rs:625` is a third,
  lower-case hex and a narrower safe set on purpose (matches curl).

Owner: `core/text` or `studio`, over the `percent-encoding` crate (already in `Cargo.lock`; check that
no layer rule blocks `terminal`). Keep strict and lenient as two named functions, and `+` handling in
`curl.rs`. Size: about 90 lines. Guard: `%\{\w*:02[xX]\}` and `b'%'` with `to_digit(16)`.

### M6. Settings writes built by hand

`connect/mcp_settings/exec.rs:118`, `rule_dialog.rs:252`, `server.rs:152`, `shell/settings/mod.rs:367`,
`shell/settings/mcp_kept.rs:105`: each calls `SETTINGS_SERVICE_SET`, waits, then
`SettingsStore::apply`. `core/settings.rs` `patch` does the same through `OrderedWrites`, but reports
only to the log.

Owner: `SettingsStore::send(patch, cx) -> Task<Result<Settings, CallError>>`. Difference: hand-built
calls skip the order queue, so a pane write can overtake a queued `patch`, and its reply can be applied
over a newer one. Put `send` on the queue. Size: about 50 lines. Guard: `SETTINGS_SERVICE_SET` outside
`core/settings.rs`.

### M7. Open an agent terminal from a launch

`ade/plan/flow.rs:465` equals `review-window/review/agent.rs:240`. The 80 by 24 start size also sits in
`shell/restore/mod.rs:28` and `ops/automations/restore.rs:35`. Owner: `core/view/agent_start.rs`; start
size in the terminals store. `ade/plan/flow.rs:165` `retry_after_setup` resembles `when_prepared` but is
cancelled per asking instance: keep. Size: about 40 lines. Guard: `cols: 80` outside the owner.

### M8. Restore: settle after start

`ops/automations/restore.rs:217` `answer` and `shell/restore/mod.rs:276` `settle`; script terminals open
in `ops` `:170` `open_started` and in `shell` `open_scripts`. Owner: core restore module. Difference:
shell waits for its answers and reads again on error; ops does not. Size: about 60 lines. No guard: two
sites.

### M9. Script preview gate

`ops/automations/run_dialog.rs:158` `ask_preview`, `:180` `can_start` and
`ops/automations/confirm.rs:209`, `:237`. Same gate, other key (`RunArgs`, secrets); only
`run_dialog` debounces. Owner: `ops/automations/preview.rs` `PreviewGate<K>`, debounce optional. Size:
about 50 lines. No guard: one crate.

### M10. Editor problem marks

`connect/file_dialog.rs:949` `Marks` with `line_span`, `shell/settings/llm.rs:89` `Marks` with
`line_range`. Both turn backend problems into editor diagnostics. Only `llm.rs` uses the column. Owner:
`editor` `ProblemMarks`, column optional. Size: about 60 lines. No guard: two sites.

## Low

- L1. Deferred host call: `core/view/dialog_host.rs:123` `run_later` equals `api/request/tab.rs:153`
  `later`, argument order aside. Delete `later`. 15 lines.
- L2. Per-window lazy dialog host: `api/environments.rs:83`, `api/http/dialogs.rs:91`, and
  `data/lib.rs:56` `SchemaHosts` with its own map. Owner: `DialogHost::of(key, window, cx)`. 50 lines.
- L3. Interval loops: `ade/setup.rs:107` (1 s) and `core/view/update.rs:271` (hourly) against
  `Interval`. The `debounce` family needs `x = cx.spawn(`, so a timer in a local, a struct literal or a
  detached task escapes it. Widen it to `cx.spawn` with `.timer(` and ratchet legitimate owners.
- L4. `OpenTab { … }` for a connection: `data/view.rs:583`, `data/lib.rs:73,138`,
  `data/keyvalue/edit.rs:365`, `data/definition/sections.rs:125,437`, `data/browse/menu.rs:52`,
  `data/grid/fk.rs:230`, `connect/start.rs:49`, `connect/menu.rs:91`. Owner:
  `OpenTab::connection(kind, id, path)` in `core/tabs.rs`; `reuse` differs per site. 60 lines.
- L5. ade helpers: `plan/add.rs:921` `combobox_labels` equals `core/text.rs:78` `picker_labels`;
  `links.rs:151` `category` shares its table with `kind_glyph`; `status.rs:107` `running` rebuilds
  `plan.rs:576` `sessions`. `services.rs:20` and `plan/ask.rs:332` `task_title` share a name but read
  different fields: rename one. 40 lines.
- L6. Unreadable approval text: `ade/approvals.rs:179` `broken` equals first half of
  `shell/approvals/kinds.rs:864` `unreadable`. Slices cannot import each other; owner is core
  approvals. `where_parts` also twice in shell: `kinds.rs:1338`, `response.rs:93`. 40 lines.
- L7. Grid value: `data/grid/edit.rs:170` `value_of` equals `grid/source.rs:140` `value` except the
  staged lookup; `data_row` in `grid.rs:469` and `source.rs:123` differs in underflow handling. Take the
  `Option` form. 30 lines.
- L8. Menu item changes by field: `danger` in `api/environments/table.rs:166` and
  `data/grid/menu.rs:43`; `*danger = true` in `ade/plan/menu.rs:316`, `branches.rs:329`,
  `data/documents/menu.rs:67`; about 10 `entry.disabled =`. Owner: `danger()`, `disabled()`,
  `shortcut()` builders in `core/dialogs/context_menu.rs`. 40 lines. Guard: `\*danger\s*=\s*true`.
- L9. Mask `"••••••••"`: `ops/docker/detail.rs:440`, `ops/automations/preview.rs:27`, `ade/port.rs:41`,
  `connect/paste_panel.rs:33`, `shell/approvals/kinds.rs:1978`, api `MASK`. Owner: `ui`. Guard: the
  literal.
- L10. Lines to list: `shell/settings/git.rs:31` `branches` equals `git/repo_settings.rs:83` `lines`.
  Owner: `core/text.rs`. 10 lines.
- L11. Hex decode: `git-state/store.rs:117`, `data/grid/privacy.rs:78`. The `hex` crate is in
  `Cargo.lock`. Encode: `studio/celleditor/binary.rs:88`, `celleditor/generate.rs:75`. 25 lines.
- L12. Config file dialogs: `pointer_error`, `unclaimed` in `connect/file_dialog.rs:432,441` and
  `ops/config_pane.rs:220,228` (ops guards an empty path, connect does not); YAML button in
  `api/environments/dialog.rs:113` and `ops/config_pane.rs:240`. Owner: core config form host. 50 lines.
- L13. History rows to `RelativeTime`: `api/environments/history.rs:66`, `api/request/history.rs:177`.
  Go-to-file row: `git/review_commits.rs:155`, `git/detail_pane.rs:645`. 25 lines.
- L14. Data view shell: `data/stream.rs:534,607` and `keyvalue.rs:351,493` share stale strip,
  disconnected panel and dock; order and preview differ. `reconnect` closure repeats in
  `definition.rs:245`, `browse.rs:306`. Do with H2 or leave.
- L15. Two announcement channels: `git-state/ops.rs:762`, `review_comments.rs:193` emit `Announced`,
  read only at `git/view.rs:585`; everyone else uses `core/announce.rs`. Difference: per window against
  app-wide region. Decide scope first.

Note, not counted: find-query regex builds in `studio/search.rs:23` and `editor/find.rs:17` differ on
purpose in word boundary (ASCII, Unicode). Whole-word search in a non-Latin text can disagree between
screens.

## Clean

- Time, bytes, counts: `kira-i18n` `format::*` everywhere; other formatting is wire or precision.
- Persistence: `Persisted::{read, write}`. Per-window and shared stores: `PerWindow`, `Shared`,
  `hydrate`.
- List keyboard and roving: `ui/list` helpers; leftovers are the ratcheted `list-key-arms`.
- Confirm: `ask_view` with `Question`. Menus: `context_menu`, apart from L8.
- Scroll keep and restore: `ListHandle::keeping_scroll`; no parallel mechanism found.
- Selection: grid, git, tabs and table hold different models by name and state. Not compared in full.
- Left alone after reading: `FileIo` and `DiffIo` implementations, gRPC and HTTP pane shells, kind to
  glyph tables, short name-prompt pairs.
- Timers that own their case: persisted writes, toasts, clock drift, session dwell, quit and restart.

## Not covered

- `kira-bench`, `kira-testhost`, tests, generated code, web, Go.
- Runtime behaviour: every difference above comes from reading.
- `kira-markdown`, `kira-terminal`, `kira-editor`, `kira-grid` internals: name and near-duplicate scans
  only. Git graph and selection internals likewise.
- About 210 await sites: sampled. More M1 cases are likely.
- gpui-component and gpui-base overlap: checked for known primitives, not widget by widget.

## Fix packets

Packet 0 lands first and alone: it adds every seam, `primitives.md` row and guard family. New families
enter `baseline.json` with current counts; later packets only lower them. Packets A to E own disjoint
crates and run in parallel, up to the writer cap. `baseline.json` is their one shared file.

| Packet | Owns | Items |
|---|---|---|
| 0 seams | `core`, `ui`, `query`, `editor`, `studio`, `scripts/dedup`, `primitives.md` | `run_held`, `run_in`, `answered`, `reveal`, `CopyButton` options, `copy`, `copy_item`, percent and hex, `send`, agent terminal, restore settle, `ProblemMarks`, `DialogHost::of`, `OpenTab::connection`, menu builders, mask, lines, approval text, config form host; delete `query/mutate.rs`; own-crate sites |
| A data | `data` | H2, L7, L14; `data` sites of H1, M1, M4, L2, L4, L8, L11 |
| B api, connect | `api`, `connect` | api and connect sites of H1, H3, M1 to M6, M10, L1, L2, L4, L8, L9, L12, L13 |
| C ops, shell | `ops`, `shell` | M9; ops and shell sites of H1, H3, M1, M3, M4, M6 to M8, M10, L6, L9, L10, L12 |
| D ade, review | `ade`, `review`, `review-window` | L5; their sites of H1, M1 to M4, M7, L3, L6, L8, L9 |
| E git, terminal | `git`, `git-state`, `terminal` | L15; their sites of H1, M1, M2, M4, M5, L10, L11, L13 |

Order inside a packet: high, medium, low. Fix the `ade/links.rs` check (M3) and the api reveal token
(H3) even if their merges slip.
