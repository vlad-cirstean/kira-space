# P965 screens: shared blocks for lists, dialogs and forms

Study of repeated screen patterns in the native app. `P965-share.md` section 0 holds screen packets until this study.

Read at `c3258a9b62`. Source reading only: no build, no test, no running app, no pictures.
Counts come from a regex script over non-test source, so treat them as close, not exact.
Paths are under `G` = `apps/kira-space-gpui/crates`. `src/` is left out: `kira-git/list.rs` is `G/kira-git/src/list.rs`.

Goals served (`P965-share.md` section 0): (a) look share at least 90 %, (b) no hand-typed size or colour in a screen,
(c) every list, dialog and form screen built from shared blocks with shared behaviour. This plan is mainly (c).

## 1. Verdict

- Few blocks are missing. Most are present, and screens go around them.
- Three gaps are real: list keys outside `virtual_list`, menu key on a single row, a pressed row that screens can use.
- Confirm needs no new widget. `ConfirmDialog` does all of it already; the helper around it is too narrow, so 4 crates wrote one.
- Loading, failed and empty need no new block. `query_state` has 7 calls in screens; about 45 places in 35 files draw their own.
- Side-panel trees and settings forms are done. Leave them.
- Behaviour cost today: about 40 pressed rows take a click but no Enter or Space of their own. 8 row menus open by right click only.

## 2. Reuse search

- `primitives.md` rows read: keyboard list and tree, searchable side-panel tree, controls, inputs, overlays, context menu at a point,
  destructive confirm, one-model dialog host, window overlay stack, query states, plain table, field table, config form draft,
  chords and commands, git dialog closing, picker body, saved-query row, waiting footer, quiet text.
- `codegraph_explore` on: list keys and roving focus, `virtual_list` with `ListHandle`, `list_row` and `pressable`, menu key with
  `on_menu`, `ConfirmDialog` with `ask_danger`, `DialogHost` with `guarded`, `query_state`, submit chord with `save_bar`.
- `families.ts` guards read: `gpui-query-state`, `gpui-table-head`, `gpui-table-head-fn`, `gpui-card`, `gpui-tool-button`, `gpui-bar`,
  `gpui-quiet-text`, `library-tooltip`, `library-switch`, `hidden-text`, `filter-match`. None covers keys, presses, menus, confirm or error lines.
- Library: none new. Every block below extends a `kira-ui` or `kira-core` owner over the vendored `gpui-component`.

Already planned in `P965-share.md` section 4 and only used here: `clipped`, `fit`, `pane_root`, `ruled_row`, `glyph_line`, `drag_ghost`,
`drop_line`, `colour_dot`, title ink and free height of `list_row`. Open in `requests-P965.md` and not repeated: `table` row height and
head-less form, chip with close button, `find_bar` icon, field error border, missing widths, engine tile.

## 3. Missing blocks

### B1. List keys for lists that draw themselves

- Need: arrows, Home, End, Enter, Space, menu key and type-ahead, with one focus stop, over rows of measured or mixed height.
- Nearest: `KeyContext::key_down` in `kira-ui/list/virtual_list.rs`. It is private and tied to `virtual_list` drawing.
  `list/keys.rs::navigate` is public but gives only the target row, so each caller writes focus, Enter and menu key again.
- Extend: split `KeyContext` into `list/keys.rs` as `roving(rows, &ListHandle)` with the same callbacks (`on_select`, `on_open`, `on_menu`,
  `on_leave_top`). `virtual_list` becomes its first caller. No second key table.
- `on_leave_top`: Up on the first row goes back to the filter field. Two lists need it (`operations`, `refs_popover`).
- Callers: `kira-api/request/history.rs:394`, `kira-data/doc_list.rs:363`, `kira-git/review_commits.rs:547`, `kira-git/refs_popover.rs:388`,
  `kira-shell/operations/mod.rs:299`, `kira-ade/links.rs:351`.
- Try `virtual_list` with `row_heights` first for `doc_list` and `review_commits`: both compute their heights. `roving` is for the other four.
- Not callers: git graph (`kira-git/view.rs:1370`, canvas with pages), environment matrix (`kira-api/environments/table.rs:740`) and approval
  preview grid (`kira-shell/approvals/kinds.rs:3069`). The last two move in two directions and differ. Two uses, no shared rule: leave.

### B2. Row menu trigger

- Need: right click, menu key and Shift+F10 open one menu, placed at the pointer or under the row.
- Nearest: `virtual_list.on_menu` does it for its own rows. `view::overlays::open_menu` opens at a point and takes no trigger.
  `TableRow::on_context_menu` is a plain right click.
- Add `row_menu(focus, on_menu)` as a setter on `pressable`, `list_row` and `TableRow`, in `kira-ui/controls/press.rs`.
  `is_menu_key(&Keystroke)` sits beside it; `virtual_list`, `combobox` and `tab_strip` use it too.
- Replaces the key test at `kira-ade/plan/card.rs:216`, `kira-ade/plan/row.rs:1050`, `kira-shell/operations/mod.rs:308`,
  `kira-data/doc_list.rs:382`, `kira-git/refs_popover.rs:408`, `kira-review/file_view.rs:1023`. `operations` forgets the menu key today.
- Gives keys to menus that have none: `kira-ade` `sessions.rs:370`, `plan/day.rs:180`, `plan/later.rs:247`, `panel.rs:555`, `links.rs:943`;
  `kira-data` `proof/step.rs:491`, `definition/sections.rs:343`, `console/view/results.rs:170`.

### B3. `list_row` that screens can use

- Need: one pressed row for short lists: focus, Enter, Space, hover, selected fill, trailing buttons.
- Nearest: `list_row` in `kira-ui/list/row.rs`. No screen calls it. `requests-P965.md` names two reasons: caller's focus handle, note beside title.
- Extend on top of the planned title ink and free height:
  - `focus(&FocusHandle)` from the caller, so B1 can move it;
  - `body(el)` in place of the title, for two-line and mixed rows, with an `aria` label;
  - `action(..)` that stops its own press. Same wrapper is written by hand in 7 places: `kira-api/http/history.rs:240`, `kira-api/row.rs:174`,
    `kira-shell/approvals/kinds.rs:3068`, `kira-git/review_commits.rs:464`, `kira-git/repo_rows.rs:160`, `kira-ops/automations/side.rs:1421`,
    `kira-review/tree.rs:264`. Tree rows need it as a free `row_action(el)` too;
  - `check(state, on_toggle)`: checkbox in front, whole row toggles. Callers: `kira-connect/filters_dialog.rs:316,404`,
    `kira-connect/mcp_tables.rs:340`. `form_checkbox` does not fit: no count, no part-checked parent, no row fill.
- Text links and chips are no rows. Use `ButtonVariant::Link` or a `chip` over `pressable`.

### B4. One confirm call

- Need: ask, then run on the view that asked, after the dialog's own update.
- Nearest: `ask_danger` in `kira-core/view/confirm.rs`. No screen calls it. It has only a red tone, needs a `Window`, and runs inside the
  dialog's update. `Question::danger`, `delete` and `discard` exist beside it.
- Copies: `kira-data/view.rs:110` `confirm`, `kira-ops/automations/side.rs:444` `ask`, `kira-connect/file_dialog.rs:681` `confirm_then`,
  `kira-connect/menu.rs:399` `ask`, `kira-api/request/ask.rs`, `kira-connect/file_dialog.rs:1000` `danger_question`, `kira-ade/confirm.rs`.
  21 questions are written out field by field in screens.
- Extend `view/confirm.rs`: `ask(question, window_id, cx, yes)` and `ask_view(question, window, cx, |view, window, cx| ..)`. `ask_view` is
  `kira-data`'s version over `run_later`, moved. Both run `yes` deferred. `ask_danger` goes.
  `on_view` in `kira-data/view.rs:280` is a copy of `run_later`: N7 drops it.
- Extend `Question`: `plain(..)` for the primary tone, `secondary(label)`, `ids(ConfirmIds)`.
- `kira-ade/confirm.rs` then goes: its `Yes::Write` is `Question::run`, which already shows pending and error. Specs know the ids
  `ade-confirm-*`, so `ids` must exist first.

### B5. Dialog frame with submit

- Need: close, ask before discard, Mod+Enter submits from any field, one primary button that shows the chord.
- Nearest: `DialogHost` with `guarded` and `SaveFooter`, in `kira-core/view/dialog_host.rs`. `guarded` covers close and discard only.
  `chorded` in `view/chord.rs` is for prompts: its Mod+Backspace denies, which would eat text in a form.
- Extend `dialog_host.rs`:
  - `framed(testid, title, cx)`: `dialog` with the shared close label. `kira-connect/dialogs.rs:38` has it; about 25 dialogs spell it out;
  - `submits(dialog, submit, cx)`: catches Mod+Enter on key down and on the text input action, ignores a held key. Optional Mod+S for file dialogs;
  - `SubmitFooter { testid, label, tone, ready, pending }`: `SaveFooter` without Discard, sharing its button code.
- Submit chord by hand today: `kira-connect/file_form.rs:88`, `kira-ops/automations/run_dialog.rs:51`, `kira-review/review/thread.rs:302`,
  `kira-review-window/review/submit.rs:344`, `kira-ade/activity.rs:753`. Composers use the same handler without a dialog.
- Which other dialogs get Mod+Enter follows the web twin. A packet adds it only where web has it.
- `closable` of `kira-git/dialogs.rs` stays: it emits `Closed`, and `guarded` calls a method. It loses its own `ask_then` if B4 fits.

### B6. Error line

- Need: marked red alert with one message, absent when there is none.
- Nearest: `alert(AlertVariant::Error)` with `testid`; `save_error` wants a prefix and a conflict; `kira-data/paged.rs` has private `error_strips`.
- Add `error_alert(testid, Option<message>)` beside `alert` in `kira-ui/controls/surface.rs`, with `.strip()` and one `.action(..)`.
- Callers: 85 error alerts in screens, 42 of them exactly this shape. Red text without an alert too: `kira-ade/plan/ask.rs:491`, `kira-ade/launch.rs:500`.

### B7. Bounded list box

- Need: bordered box around a list, as tall as its rows up to a limit.
- Nearest: `kira-connect/virtual_box.rs` (22 lines, one crate). `card` has padding and does not scroll.
- Move it to `kira-ui/list` as `list_box(max: Height)`, for virtual and plain rows, with `.thumbs()`.
- Callers: `kira-connect/filters_dialog.rs:302`, `mcp_tables.rs`, `kira-api/http/dialogs.rs:1032`, `kira-ade/automations.rs:142`,
  `kira-data/grid/preview.rs`. `Height` gets the steps it lacks. Takes `px(420.)`, `px(224.)` and `px(192.)` out of screens.

### No new block, only use

- **Loading, failed, empty**: `query_state` and `query_failed`. Retry shows only for an error a retry can fix. Hand-built ones show it always or never,
  so a converted screen can gain or lose Retry. That is the wanted behaviour; name it in the commit.
- **Tabs in a dialog**: `panel/tabs.rs`. `kira-api/environments/dialog.rs:371` draws its own; it needs an error tone on the count. Add that tone.
- **Save bar**: `save_bar`. `kira-ade/agents.rs:277` draws its own; its byte count goes in the start slot.
- **Twisty**: `twisty_button`. `kira-connect/filters_dialog.rs:382` draws its own.
- **Escape ends an edit**: 5 editors in `kira-api` and `kira-data` handle it. Cell editors differ in what Escape restores. No block.

## 4. Inventory

Hand-built column names the block that replaces it. Q = `query_state`. "None" means nothing to do for goal (c).

| Screen | Kind | Shared today | Hand-built |
|---|---|---|---|
| ade plan board, cards, rows (`plan.rs`, `plan/card.rs`, `row.rs`, `family.rs`, `branches.rs`, `shell.rs`) | list | menus, chips | rows at `card.rs:210`, `row.rs:1000`, `family.rs:62,144,210,234`, `plan.rs:904,956`, `shell.rs:258`, `branches.rs:265` (B2, B3); Q `plan.rs:1165` |
| ade Later (`plan/later.rs`) | list | menu | row `:210-247` (B2, B3); Alt+arrows stay |
| ade links (`links.rs`) | list | menu, `InlineEdit` | keys `:351` (B1); rows `:935,1071` (B2, B3); Q `:721-777` |
| ade sessions, detail panel, archive list | list | `virtual_list` in part | menus (B2); Q `sessions.rs:421,445`, `panel.rs:464`, `archived.rs:121` |
| ade automations, workflows, forward | list, form | `save_bar` | `automations.rs:109,197`, `workflows.rs:466`, `forward.rs:190` (B3); box (B7) |
| ade ask, launch hosts, port, archive, repos | dialog | `dialog`; `DialogHost` in port | `plan/ask.rs:540`, `launch.rs:526` (B5, B6); `confirm.rs`, `port.rs:361`, `repos.rs:203`, `plan/archive.rs:124` (B4) |
| ade agent files (`agents.rs`) | form | draft editor | save bar `:277` |
| api collections panel | tree | `TreePanel`, `row_shell` | row action (B3); confirm `menu.rs:397` (B4) |
| api request and call history | list | `ListHandle` | keys `request/history.rs:394`, row `:475` (B1, B3); Q `:362` |
| api responses, gRPC schema | list | `table`, tabs | `grpc/response.rs:299`, `grpc/schema.rs:525` (B3); Q `http/response.rs:389`, `grpc/schema.rs:578`, `raw.rs:88` |
| api http dialogs (`http/dialogs.rs`) | dialog | `DialogHost`, `guarded` | row `:996` (B3); box `:1032` (B7); footers (B5) |
| api environments | dialog, form | `DialogHost`, `SaveFooter` | tabs `dialog.rs:371`; confirm `reveal.rs:186`, `actions.rs:135` (B4); popover rows `history.rs:86` (B3) |
| api request settings | form | `form_*`, `field` | none |
| connect project tree | tree | `TreePanel`, `row_shell` | confirm `menu.rs:399` (B4) |
| connect start, engines | list | `search_field` | `start.rs:113`, `engines.rs:102` (B3; tile is in requests) |
| connect filters, MCP tables, masks | dialog, list | `virtual_list` in part | check rows and boxes (B3, B7); Q `filters_dialog.rs:588` |
| connect file, new, credentials, rule | dialog, form | `guarded`, `field`, `form_*` | chord `file_form.rs:88` (B5); load error `:157` (Q); confirm (B4) |
| data documents, proof | list | `row_list`, `v_virtual_list` | keys `doc_list.rs:363` (B1); `proof/step.rs:490` (B2, B3); Q `documents.rs:318`, `proof/mod.rs:366`, `proof/step.rs:703` |
| data browse, stream, key value | list | `row_list`, `virtual_list` | `stream/rows.rs:212` (B3); Q `browse/list.rs:273`, `stream/rows.rs:289`, `keyvalue.rs:409` |
| data saved and recent filters | list | `saved_row`, `text_prompt` | `saved_row.rs:59`, `filter_history.rs:290` (B3) |
| data definition, console results, previews | list | `table` in part | `definition/sections.rs:338`, `console/view/results.rs:134`, `grid/preview.rs:256` (B2, B3); Q `grid/fk.rs:399`, `grid/preview.rs:178` |
| data upload, schema | dialog | `dialog`, `DialogHost` | `objects.rs:307` (B5, B6) |
| git repository list, review tree | tree | `virtual_list`, `row_shell` | row action (B3); Q `repo_list.rs:596`; confirm `:473` (B4) |
| git branches popover, search | list | `search_field`, `Autocomplete` | `refs_popover.rs:388,466` (B1, B2, B3); `search_box.rs:465` (B3) |
| git review commits, comments, files | list | `v_virtual_list`, `query_state` in part | `review_commits.rs:486,547` (B1, B3); Q in three files, `review.rs:777` |
| git graph and commit detail | canvas, list | own canvas | graph keys stay; `list.rs:295`, `detail_pane.rs:309` (B3); Q `view.rs:1761`, `detail_pane.rs:723` |
| git name, stash, worktree, settings, force push | dialog, form | `closable`, `flag_box`, `form_*` | footers only (B5) |
| ops Docker | list, dialog | `table`, `query_state` in part | Q `overview.rs:391`, `detail.rs:569`, `unavailable.rs:23`; `host.rs:159` (B5) |
| ops automations | tree, dialog, form | `TreePanel`, `DialogHost`, `SaveFooter` | `live.rs:101`, `side.rs:1426` (B3); chord `run_dialog.rs:51` (B5); confirm (B4); Q `file_dialog.rs:421` |
| ops repo file | form | `save_bar`, `form_*` | none |
| shell operations | list | `search_field`, menu | keys `operations/mod.rs:299` (B1, B2); `detail.rs:331` (B3) |
| shell settings | form | `rows.rs`, `field`, `form_*` | prompt row `llm.rs:489` (B3); Q `llm.rs:840`, `mcp_kept.rs:176`, `about.rs:68` |
| shell hosts, build log | dialog, form | `DialogHost`, `table`, `field` | error line (B6), footer (B5) |
| shell config sync | list | `table` | `review.rs:190` (B3); Q `:303` |
| shell approvals, pairing, git credential | dialog | `chorded`, `waiting_footer` | `kinds.rs:3191` (B3); confirm `:1839` (B4); Q `:2174`, `response.rs:255` |
| review window files, submit | tree, dialog | `virtual_list`, `guarded` | chord `submit.rs:344` (B5) |
| app window | dialog | `ConfirmDialog` | questions in `window.rs:159`, `unsaved.rs:73,159` (B4) |
| `kira-review` file view, threads, tree | list, form | `virtual_list`, `row_shell` | `file_view.rs:1023` (B2); `thread.rs:302` (B5); Q `diff_view.rs:559`, `file_view.rs:930,981` |

## 5. Guards

Add to `scripts/dedup/families.ts` in the commit that adds the block. Today's hits go to `scripts/dedup/baseline.json`, and each packet lowers them.

| Family | Pattern, outside its owner | Owner |
|---|---|---|
| `gpui-hand-press` | `.on_click(` outside `kira-ui`. 61 in screens, row action wrappers included | `pressable`, `list_row` |
| `gpui-row-menu` | `"f10"`, or `on_mouse_down(MouseButton::Right`, outside `kira-ui`, `kira-terminal`, `kira-grid`, `kira-graph` | `row_menu` |
| `gpui-list-keys` | `NavRow` outside `kira-ui`. Not `navigate(`: git review has an unrelated one | `roving`, `virtual_list` |
| `gpui-confirm` | `Question {` with a `title:`, or `.confirm.update(`, outside `kira-core` | `ask`, `ask_view` |
| `gpui-submit-chord` | `.secondary` on an `Enter` action, or `modifiers.secondary` with `"enter"`, outside `kira-core` and `kira-ui` | `submits` |
| `gpui-error-alert` | `alert(AlertVariant::Error).child(text(` | `error_alert` |
| `gpui-query-state`, widened | `STATE_LOADING_LOADING` or `STATE_LOAD_FAILED_TITLE` anywhere in a screen; `ACTION_RETRY_LABEL` on a button | `query_state` |

- Widened `gpui-query-state` must allow `kira-core/view/update.rs`, `boot_failure.rs` and `kira-git-state/notice.rs`: their Retry repeats an action, not a read.
- Loading text with its own words escapes the pattern. Review catches it.
- Goal (b) needs no new guard: `lint:gpui-style` counts typed sizes and colours. Its limit for a screen crate goes to zero at packet end.
- Primitives rows: extend "Keyboard list, tree and reorder", "Destructive confirm", "One-model dialog host", "Context menu at a point",
  "Loading, failed and empty read states" and the controls row. No new row.

## 6. Packets

Blocks first, then one pass per crate. A screen packet does the style steps of `P965-share.md` section 3 (B to E) and this plan together,
so each file changes once. Step A is no goal there and stays out. Files are disjoint between packets of one wave.

| Wave | Packet | Files | Content | Size | Needs | Goal |
|---|---|---|---|---|---|---|
| 1 | **K1** | `G/kira-ui/**`, `G/kira-gallery/**` | B1, B2, B3, B6, B7, count tone of `tabs`; gallery pages | Large: 5 blocks, about 700 lines | S1 landed; same writer goes on | c, b |
| 1 | **K2** | `G/kira-core/**` | B4, B5; own copies in `view/config_secrets.rs`, `agent_start.rs`, `update.rs`, `restore/dialog.rs` | Medium: 2 blocks, about 300 lines | none | c |
| 2 | **N1** (S3) | `G/kira-ade/src/plan.rs`, `plan/**` | Board, cards, Later, ask | Large: about 20 sites plus style | K1, K2 | a, b, c |
| 2 | **N2** (S4) | rest of `G/kira-ade/src` | Links, sessions, panel, agents, port; removes `confirm.rs` | Large: about 30 sites plus style | K1, K2 | a, b, c |
| 2 | **N3** (S5) | `G/kira-api/**` | History, dialogs, environments | Large: about 35 sites plus style | K1, K2 | a, b, c |
| 3 | **N4** (S6) | `G/kira-connect/**` | Filters, MCP tables, file dialog, start | Medium: about 30 sites | K1, K2 | a, b, c |
| 3 | **N5** (S6) | `G/kira-shell/**`, `G/kira-app/**` | Operations, settings, approvals, questions | Medium: about 30 sites | K1, K2 | b, c |
| 3 | **N6** (S7, S2) | `G/kira-git/**`, `G/kira-review-window/**`, `G/kira-review/**` | Branches popover, review lists, threads | Medium: about 35 sites | K1, K2, S2 landed | b, c |
| 4 | **N7** (S7) | `G/kira-data/**` | Documents, proof, definition, previews | Medium: about 35 sites | K1, K2 | c |
| 4 | **N8** (S7) | `G/kira-ops/**` | Docker states, run dialog, confirms | Small: about 25 sites | K1, K2 | c |

- N packets replace S3 to S7 as writer units. S6 and S7 split so that each writer has one area. S0, S1 and S2 stay as planned.
- Shared by packets, additive hunks only: `families.ts` (K1: press, menu, keys, error; K2: confirm, submit, query), `primitives.md` (same split),
  `gpui-style.json`, `baseline.json`. Lower value wins; join runs `--update`.
- N1 and N2 share a crate and meet in `confirm.rs`: `plan.rs` and `plan/day.rs` (N1) and `ops.rs` (N2) use it. Each moves its own questions to
  `ask_view`. Neither edits `PlanView::ask`. N2 lands second and deletes `confirm.rs` with its field and draw call in `plan.rs`.
- If only part gets done: K1, K2, then N1 to N3. Those crates hold most hand-pressed rows and most own look.
- Order inside a packet: confirm and error lines, read states, rows and menus, list keys, dialogs, then style steps. Any prefix is safe to stop after.
- A writer who misses something in `kira-ui` writes a line in `requests-P965.md`. No local stand-in.
- `requests-P965.md` lists look faults in the same files (review window, ADE popovers). ADE lines there belong to another session:
  settle who owns `G/kira-ade` before N1 and N2 start.

Tests: extend existing specs, no new unit test for wrappers. B1 is the exception: `virtual_list` key tests must pass unchanged over the split,
plus one case for `on_leave_top`. Each converted list gets one spec step with keys only: arrow, Enter, menu key.

## 7. Risks

| Risk | Answer |
|---|---|
| Rows become focus stops, so Tab order grows | One stop per list through B1; `list_row` alone only in short lists |
| Enter on a button inside a row also presses the row | `action` stops key and click, not click alone |
| `yes` now runs after the dialog closed | `kira-data` runs that way today. Check callers that read dialog state in `yes` |
| A question asked with no overlay host is dropped silently | Same as today; `ask` logs it |
| Specs find `ade-confirm-*`, `query-retry` and own retry ids | Keep ids through `ids(..)` and `testid(..)`; change a spec only where two ids become one |
| Converted read state gains or loses Retry | Wanted; name it in the commit |

## 8. Where nothing is missing

- Side-panel trees: api, connect, ops automations, git repositories, review files. `TreePanel`, `virtual_list` and `row_shell` do all of it.
- Forms: shell settings, connect forms, ops repo file and script file, git dialogs, api request settings. `field`, `form_*`, `save_bar` hold.
- Tables: hosts, config sync, Docker. Open points sit in `requests-P965.md`.
- Backend prompts: `chorded` and `waiting_footer` hold.
- Menus, popovers, toasts, pickers, inline rename: one owner each, no copies found.

## 9. Not covered

- `kira-grid`, `kira-editor`, `kira-terminal`, `kira-graph`, `kira-markdown`: own surfaces, no screens.
- `kira-shell/approvals/kinds.rs` (3390 lines), ade launch, port, repos, activity: read in part, rest by search. More sites may turn up.
- Web keyboard behaviour per row. Web draws many of these rows as `div` too, some with own key handling. Each packet compares its own rows.
- Look faults and pictures: `requests-P965.md` holds those.
