# Parity review, Step D

Tip read: `02d1ac4cac`. Scope: `gpui-review-strategy.md` "Step D", P966 row of `SPEC.md`. GPUI app
against Vue app, both sides read from source. Nothing built, linted, tested or run, so scenarios are
traced, not reproduced. Data masking left out (P972).

Paths: GPUI ones are relative to `apps/kira-space-gpui/crates/`. `W/` is
`apps/kira-space/frontend/src/`, `P/` is `packages/`.

Severity as in the strategy: Important is wrong or lost data, security, broken flow, stuck screen,
weakened check. Minor is the rest.

Counts: 1 Important (D1), 19 Minor (D2 to D20). No dropped feature and no big
behaviour change found: nothing here needs the owner.

## Important

### D1 Review view has no Retry when the repository fails to open

- Web: `P/git-ui/src/components/review/ReviewView.vue:406-413`: `git.app.bootError.error` text and a
  `boot-retry` button. No repository: `:419-425`, hint "Open a repository first, then choose a branch
  to review."
- GPUI: `kira-git/src/review.rs:930-960`: `QueryState::Failed { retry: None }`, raw error text.
  Nothing on the panel opens the session again. The one Retry is in the graph tab
  (`kira-git/src/view.rs:1806-1818`), which shares the session. A locked review window without a known
  git id has no way out but closing it.
- Also: an answer other than `ok` leaves `repo_id()` empty, and the panel shows "choose a branch"
  over an empty branch list (`review.rs:775`) in place of the hint.
- Fix: retry with `session.update(cx, |s, cx| s.open(cx))`, `boot-error` and `boot-retry` testids and
  `git::APP_BOOT_ERROR_ERROR`, as `view.rs` does. Show `REVIEW_NO_REPO_EMPTY_HINT` for a blocked open.
- Fixer A: a blocked open draws the hint as an empty state in the panel.

## Minor

### D2 A failed connection test cannot be read whole

- Web: `W/studio/project/ConnectionFileDialog.vue:285-292`. `TruncatedText` in the badge: hover shows
  the whole message.
- GPUI: `kira-connect/src/file_form.rs:337-348`. `badge(..).truncate(true)`, no tooltip. `tested` is
  drawn nowhere else.
- Effect: a driver error longer than the footer is cut. The user cannot see why the test failed.
- Fix: give `Badge::truncate` (`kira-ui/src/controls/badge.rs:238`) the cut-text tooltip of
  `clipped_tip`, so each truncating badge and `value_chip` gets it (see D3).

### D3 Cut text has no way to be read whole (many sites)

Web uses `TruncatedText` at over 50 places: a cut line offers its whole text on hover. GPUI has the
twin, `clipped_tip` (`kira-ui/src/controls/quiet.rs:220`), with one caller
(`kira-review-window/src/review/mod.rs:61`). Other sites use `clipped` or `.truncate()`, which have
no tooltip. Some sites carry their own tooltip and are fine (task title, branch row, file search row,
worktree row, repository row, collection row, request line).

Sites confirmed on both sides:

| Web | GPUI |
|---|---|
| `W/studio/project/TreeRow.vue:199,223,226` name, connect error, detail | `kira-connect/src/row.rs` `render` (`tree-label`, `row_error`, `meta(detail)`) |
| `W/studio/project/ProjectTree.vue:291` unreadable file | `kira-connect/src/panel.rs:238` |
| `W/studio/views/shared/keyvalue/KeyValueRowsTable.vue:223,230` | `kira-data/src/keyvalue/rows.rs:75-87` |
| `W/studio/views/shared/celleditor/CellEditorView.vue:403,406` status, format problem | `kira-data/src/celleditor/view.rs:254-267` |
| `W/studio/views/grid/FkPreviewPopover.vue:102` | `kira-data/src/grid/fk.rs:399` |
| `W/studio/views/shared/FilterHistoryMenu.vue:154` | `kira-data/src/filter_history.rs:272` |
| `P/workbench/src/components/ViewHead.vue:53` | `kira-data/src/view.rs:409` |
| `W/studio/views/httprequest/RawExchangePane.vue:232`, `ResponseHistoryList.vue:241` | `kira-api/src/http/raw.rs:208`, `http/history.rs:292` |
| `W/studio/views/grpcrequest/SchemaBrowser.vue:179` | `kira-api/src/grpc/schema.rs:414` |
| `P/workbench/src/environments/VariableCell.vue:148,155`, `VariableHistoryMenu.vue:77` | `kira-api/src/environments/cells.rs:389`, `history.rs:123` |
| `P/workbench/src/components/OpLogPanel.vue:506`, `OpLogDetail.vue:122` | `kira-shell/src/operations/detail.rs:183-186,480` |
| `P/workbench/src/restore/RestoreRowItem.vue:56,59` | `kira-core/src/restore/dialog.rs` `draw_row` |
| `P/workbench/src/automations/ScriptBrokenRow.vue:31`, `ScriptGroupHeader.vue:43` | `kira-ops/src/automations/side.rs:1324,1388` |
| `W/ade/v2/plan/AdeTaskCard.vue:127` | `kira-ade/src/plan/card.rs:143` |
| `W/ade/v2/links/AdeLinkCard.vue:99`, `AdeLinkRow.vue:68,91` | `kira-ade/src/links.rs:1211,964,976` |
| `W/ade/v2/sessions/AdeSessionsRow.vue:111` | `kira-ade/src/sessions_menu.rs:572` |
| `W/ade/v2/repos/AdeReposPage.vue:434` | `kira-ade/src/repos.rs:928` |
| `P/git-ui/src/components/StashDetailPane.vue:60`, `CommitMeta.vue:260` | `kira-git/src/local_pane.rs:111`, `detail_pane.rs:233` |
| `W/repo/RepoIdentity.vue:56,62` | `kira-git/src/chrome.rs:239` |
| `W/views/repo/RepoMultiDiffView.vue:130` | `kira-review/src/multi_diff.rs` `multi-diff-path-dir` |
| `P/theme/src/components/PathChip.vue:25` | `value_chip`, `kira-ui/src/controls/badge.rs:363` |

Fix: put the tooltip in the shared owners first (`Badge::truncate`, `value_chip`, `row_error`), then
move the sites to `clipped_tip`. Text with highlights needs a `clipped_tip` form that takes drawn
marks. Correct
`docs/architecture/primitives.md:61`: it pairs plain `clipped` with web `TruncatedText`.

### D4 Menus opened by keyboard appear at the mouse pointer

- Web: menus and popovers anchor to the button.
- GPUI: the press handler passes `window.mouse_position()`. Tab to the button, Enter: the menu opens
  wherever the pointer lies, or in a corner. The same defect was fixed for two sites only
  (`review-P962-f1-findings.md` F1-18, `review-P962-main-r3-findings.md` M32).
- Sites: kira-core `view/new_tab.rs:81`; kira-ops `docker/edit_in_place.rs:408`,
  `automations/side.rs:1459`, `automations/file_schedule.rs:139`; kira-review `file_view.rs:1028`;
  kira-review-window `review/actions.rs:123`; kira-ade `plan/shell.rs:222`, `plan/edit.rs:174`,
  `plan/add.rs:749`, `plan/later.rs:198`, `plan/finder.rs:111`, `plan/branches.rs:156,306`,
  `plan/family.rs:246`, `plan/row.rs:1125`, `plan/sandbox.rs:148`, `header.rs:199,253`,
  `sessions_menu.rs:553`, `launch.rs:133`; kira-connect `privacy_tab.rs:167`; kira-api
  `request/chrome.rs:101`, `request/popover.rs:562`, `environments/view.rs:449,467`,
  `environments/status.rs:152`; kira-shell `settings/hosts.rs:348`, `host_indicator.rs:107`,
  `running_ops.rs:257`; kira-data `calendar.rs:150`, `grid.rs:610`, `filter_history.rs:291`,
  `proof/shot/controls.rs:105`, `grid/tools.rs:352`, `stream/filter.rs:279,471`,
  `stream/write.rs:62`, `celleditor/view.rs:174`.
- Fix: one seam in kira-ui, a press that hands over the button's drawn bounds. `RowMenu`
  (`kira-ui/src/controls/press.rs`) and `row_error.rs` already measure them; share that probe. Move the
  one-offs in `kira-ops/src/docker/common.rs:349` and `kira-shell/src/operations/toolbar.rs:191` to
  it. Add the `primitives.md` row and a `families.ts` family for `mouse_position()` in a press.
- Fixer A: a menu hangs under its button's left edge. Review code by key on several choices hangs
  under the card head. The blame menu key hangs under the caret.

### D5 Async buttons turn grey with no spinner

Web passes `:pending`: spinner, busy, disabled. GPUI passes the state to `.disabled(..)`, though
`action_button` has `.pending(..)` (`kira-ui/src/controls/button.rs:308`), so a slow action shows
nothing.

| Web | GPUI |
|---|---|
| `W/configsync/ConfigSyncReviewWindow.vue:164` Pull | `kira-shell/src/config_sync/review.rs:429` |
| `W/workbench/settings/ConfigSyncPane.vue:138,188,217` Add, Fetch, Pull | `kira-shell/src/settings/config_sync.rs:301,511,383` |
| `W/workbench/settings/CliToolsPane.vue:128` | `kira-shell/src/settings/cli_tools.rs:169` |
| `W/ade/v2/AdeAddPopover.vue:317`, `W/ade/v2/links/AdeLinkTarget.vue:94` | `kira-ade/src/plan/add_link.rs:191,262` |
| `W/ade/v2/panel/AdePanelForwardBar.vue:62` | `kira-ade/src/forward.rs:154` |
| `W/ade/v2/panel/AdeUnattachedBar.vue:40` | `kira-ade/src/panel.rs:598` |
| `W/ade/v2/plan/AdeBranchRow.vue` Review code | `kira-ade/src/plan/row.rs:723`, no state at all |

Fix: `.pending(..)`; keep `.disabled(..)` for the other conditions.

### D6 ADE day menu opens on the label only

- Web: `W/ade/v2/plan/AdeDayBand.vue:101`: right click anywhere on the band.
- GPUI: `kira-ade/src/plan/day.rs:171-188`: `row_menu` on the label text. The rule, hours and empty
  part of the band do nothing.
- Fix: `pointer_menu` on the band root with the same `open_day_menu`; label keeps `row_menu` for keys.

### D7 Branch picker of "Add to plan" lost facts and a search key

- Web: `W/ade/v2/branchOptions.ts:26-42`: status "In a worktree", the last commit subject on hover,
  and the upstream name as a search keyword.
- GPUI: `kira-ade/src/plan/add.rs:880-908`: none of the three. A search for `origin/x` where the
  local name differs finds nothing.
- Fix: add the status to `detail`, `b.upstream` to `keywords`, and the subject as the option's tip if
  `PickerOption` can carry one; else extend it.
- Fixer A: status and upstream keyword done.
- Fixer B: `PickerOption::tip` draws the commit subject on hover.

### D8 Variables matrix does not explain itself

- Web: `P/workbench/src/environments/EnvironmentsMatrix.vue:349,371,379` and
  `VariableCell.vue:103,143,210,215`: tooltips for make active, default column, broken column ("The
  file has a problem. Its values are read-only until it is fixed"), inherited value, overridden
  default, "Set a default", shared with agents.
- GPUI: `kira-api/src/environments/table.rs:785-803`, `cells.rs:230-480`: a broken column shows a bare
  warning icon and its cells refuse edits with no reason; the other hints are missing. An empty cell
  draws nothing.
- Fix: same catalog texts through `tooltip_card`. Broken column first.

### D9 Automations row: icons without a reason

- Web: `P/workbench/src/automations/ScriptRow.vue:67-87`, `smart/SmartBadge.vue:8`.
- GPUI: `kira-ops/src/automations/side.rs:1230-1238`, `strip.rs:109`: problem, MCP and smart icons
  have no tooltip. The row's own tooltip shows the command only.
- Fix: `delayed_tooltip` with the web's texts.

### D10 Config sync review: failed preview keeps "loading"

- Web: `ConfigSyncReviewWindow.vue`: loading ends once the read fails; the alert stays.
- GPUI: `kira-shell/src/config_sync/review.rs:342-348`: `content(None)` draws the loading state under
  the error alert for good. No Retry on either side.
- Fix: draw the failed query state with a Retry instead of loading and alert.

### D11 "Not created" branch tag repeats its label

- Web: `W/ade/v2/board/actions.ts:~193`: "{agent} creates this branch when the task starts".
- GPUI: `kira-ade/src/plan/row.rs:378` (`tag_tip`; also feeds the branch tip's status note).
- Fix: use `ADE_BOARD_BRANCH_TAG_NOT_CREATED_TOOLTIP`.

### D12 Operations Clear does not say what it clears

- Web: `W/workbench/OperationsPanel.vue:341`: "Clears this window’s list only. History is kept 30
  days. …"
- GPUI: `kira-shell/src/operations/toolbar.rs:231`, no hint. A user may take it for deletion.
- Fix: tooltip with `space.operations.clearHint.hint`.

### D13 to D20 Missing tooltips, one site each

| Id | Text | Web | GPUI |
|---|---|---|---|
| D13 | Incognito chip: "Nothing from this tab is saved" | `W/studio/views/grpcrequest/GrpcRequestView.vue:304`, `httprequest/HttpRequestView.vue:324` | `kira-api/src/request/chrome.rs:291` |
| D14 | Why "Last page" is disabled | `W/studio/views/shared/page/PagerControls.vue` `lastTooltip` (`DocumentToolbar.vue:85`, `DataToolbar.vue:226`) | `kira-data/src/pager.rs:250` |
| D15 | Document filter and sort: what each field takes | `DocumentFilterRow.vue:152,170` | `kira-data/src/documents/tools.rs:157` |
| D16 | Stream hide duration; "Filter by partition" | `StreamToolbar.vue:209`, `StreamFilterRow.vue:217` | `kira-data/src/stream/tools.rs:51`, `stream/filter.rs` |
| D17 | Watch switch of a repository folder | `W/ade/v2/repos/AdeReposPage.vue:451` | `kira-ade/src/repos.rs:838` |
| D18 | Activity tab: tooltips of the Timeline and DB audit toggles; the "open external" icon | `W/ade/v2/details/AdeTaskChain.vue:101,122`, `AdeLinkOpenExternal.vue` | `kira-ade/src/activity.rs` `chain_heading`, `:1081` |
| D19 | Docker edit network: "Static address, kept as is" | `P/docker-ui/src/components/EditInPlaceSection.vue:416` | `kira-ops/src/docker/edit_in_place.rs:371` |
| D20 | "Add repository" picker: created when work starts. Worktree dialog: example placeholders for path and branch | `W/ade/v2/panel/AdeMainBranches.vue:100`, `P/git-ui/src/components/dialogs/WorktreeDialog.vue:211,248` | `kira-ade/src/plan/branches.rs:136`, `kira-git/src/worktree_dialog.rs:69` |

Fix for all: the existing catalog text through `.tooltip(tooltip_card(..))`; for a toggle, extend
`ToggleSpec` with a tooltip.

## Spec lock

All 1,371 rows of `scripts/checks/baselines/spec-lock/` scanned by a word filter for drops, skips and
looser checks; the filtered reasons read, not each diff. No weakened check found by reason. Dropped
cases name a cause (graph layout worker absent in GPUI, notes toolbar by owner decision).
`gpui-pending.json` is empty. No new `test.skip` for GPUI.

Gap in the specs: the locked specs did not catch the lost tooltips and spinners. Fixes for D1, D4
and D6 should each add one two-driver case.

## Nothing found

Compared side by side, no finding:

- Docker (except D19).
- ADE activity chain, notes, proofs, steps, origin (except D18); plan day roll, history bar, finder,
  archive, task menu, capture box.
- Git review state, comparison, resume, stale answers; graph search state and paging; ref and tag menu.
- SQL completion, hover, diagnostics.
- Tab strip, its menus and selection; restore dialog (except D3); keep awake.
- Approvals command glyphs: maps are equal, compared by script.
- Settings: CLI tools, config sync choices and modes.
- Automations preview, panel list and run list, except D9.

Read on the GPUI side only, nothing suspicious: tab stores (open, save, reuse), terminal file links,
mobile holds, status bar items, approvals exec values, connection engines, script variables,
Settings appearance and about.

## Checked and dropped

- Tag push and remote tag delete: off in the web app too.
- Setup duration detail (`needs.rs:515`): the web builds it and shows it nowhere.
- Hover "Not committed yet" on an uncommitted blame line: repeats the annotation.
- Config sync: conflicts default to "mine", no Cancel on the form, a bad interval ignored: same in web.
- Git number fields say "Enter a whole number" for "Enter a number": fine, they take integers.
- Settings Save, schema Save and dismiss buttons that only disable: web does the same or shows no
  state.

## Not read

- kira-grid `header`, `layout`, `scrollbar`, `lib`.
- kira-studio `frame`, `page_store`, `path`, `glossary`, `tree`; `sql/tokens`, `ddl`, `refs`.
- kira-data `grid/tips`, `grid/run_state`, `console/mongo`, `names`, `redis`, `console/view/plan`.
- kira-editor except its diff; kira-graph `lib`.
- kira-git-state `review_comments`, `review_ranges`, `diff`.
- kira-shell `capture_window`, `prompts`, `running_ops`, `window`, `operations/tree` and `words`.
- kira-ade-state `links`, `activity`, `agents`, and `board/` except `drop.rs`; kira-ade
  `plan/pr_tip`, `plan/model`, `text`, `status`.
- kira-api tails of `grpc/schema`, `http/tables`.
- Harness: kira-testhost and the driver's diffs.

Earlier packets read parts of these. No claim is made here.

## Fix split

Two fixers (20 findings), file-disjoint by crate.

1. Shared seams, first, one commit group: `kira-ui` (cut-text tooltip in `Badge::truncate`,
   `value_chip`, `row_error`; `clipped_tip` over drawn marks; bounds press; `ToggleSpec` tooltip),
   `docs/architecture/primitives.md`, `scripts/dedup/families.ts`. Done by fixer B, landed before the
   D3 and D4 sites.
2. Fixer A: kira-ade, kira-git, kira-review, kira-review-window. D1, D6, D7, D11, D17, D18, D20, then
   its rows of D3, D4, D5. The first seven need no seam except the toggles of D18.
3. Fixer B: kira-connect, kira-data, kira-api, kira-shell, kira-ops, kira-core. D2, D8, D9, D10, D12
   to D16, D19, then its rows of D3, D4, D5.

Shared files: spec-lock rows only, one file per stream.

## Choices (fixer B)

- D2: `Badge::truncate` shows the full words only when cut; a badge with its own `tip` keeps that.
- D3: a tooltip shows the whole text as one line, multi-line commands included.
- D4: a menu hangs from its button's bottom-left, whether pointer or keyboard opened it.
- D8: "Set a default" shows on cell hover, and stays while the cell has focus.
- D10: a failed preview draws the failed query state with Retry; web offers no Retry.
