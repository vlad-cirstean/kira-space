# P966 sampled packet review

Tree: `6b6fe79ed4`. Findings only, by reading source and specs. No build, lint, test or app run.
Rust paths are under `apps/kira-space-gpui/crates/`.

**Count: 0 High, 7 Medium, 7 Low.**

## Sampled

| Packet | GPUI code | Compared with |
| --- | --- | --- |
| Data A5: Kafka and SQS stream | `kira-data/src/stream.rs`, `stream/{write,tools,rows}.rs` | web stream views, `immediateMutation.ts`; `stream-write-states`, `stream-produce`, `sqs-poll-visibility` |
| Data shared: commits and reloads | `kira-data/src/{committed,keyvalue,paged}.rs`, `{grid,keyvalue,documents}/edit.rs`, `kira-studio/src/tree/mod.rs`, `kira-connect/src/menu.rs` | `viewCommands.ts`, `tree.ts`; `tree.spec.ts` |
| Proof C5, F1: window and screenshots | `kira-data/src/proof/{mod,saved}.rs`, `proof/shot/*` | web proof views; `proof-copy-all`, `proof-shot`, part of `proof-window` |
| Ops F4, E1: automations | `kira-ops/src/automations/{preview,vars,strip,run_view,run_log,live,actions,outcome,run_dialog,flow}.rs` | `packages/workbench/src/automations/**` |
| Git gap package A2, A3, A4, A8, A9, part of A1 | `kira-git/src/{refs_popover,ref_menu,review_comments_pane,chrome,worktree_dialog}.rs`, part of `view.rs`, `kira-git-state/src/change_requests.rs` | `packages/git-ui/src`; `repo-refs-popover.spec.ts` |
| Requests C1, part of D | `kira-api/src/http/{dialogs,send}.rs`, `request/history.rs` | `studio/api/state/collections.ts`, `ResponseHistoryList.vue`; `api-save-history.spec.ts` |
| ADE G1, G2, G4: timeline, Later | `kira-ade/src/activity.rs` (event entries), `plan/later.rs` | `AdeTimelineEntry.vue`, `later/*.vue` |
| Shell O: Operations panel | `kira-shell/src/operations/{mod,toolbar}.rs`, part of `detail.rs`, `kira-core/src/oplog.rs` | `OperationsPanel.vue`, `createOpLogStore.ts`; facet cases of `operations*.spec.ts` |
| Shell O: shared config review | `kira-shell/src/config_sync/{mod,review,toast}.rs` | `ConfigSyncReviewWindow.vue`, `queries.ts`; `config-sync.spec.ts` |

## Medium

**M1. A stream write leaves other tabs on the same topic or queue stale.** `kira-data/src/stream/write.rs:161`

- Scenario: duplicate a Kafka tab, produce in one. The other keeps its old rows. A message deleted from an SQS queue
  stays listed in the other tab.
- Web: `immediateMutation.ts:53` calls `reloadTabsForTarget`. Here `StreamView` neither announces nor observes.
- Specs: no UI spec. The web unit test `sqs-mutation-never-polls.spec.ts` held it.
- Fix: `committed::announce` after a landed write, `committed::observe` in `StreamView`. For SQS drop the page, never
  poll. Add a two-tab spec on both drivers.

**M2. A second tab on the same key stays stale after a save.** `kira-data/src/keyvalue/edit.rs:305,323`

- Scenario: open one Redis key in two tabs, save in one. The other shows, and can save over, the old value.
- Cause: only the parent path is announced, and the pane never observes.
- Fix: announce the key's own path as well and observe it. `Committed` holds one target, so announce twice.

**M3. Tree Refresh on a leaf does not reload its open tab.** `kira-studio/src/tree/mod.rs:373`, from `kira-connect/src/menu.rs:599`

- Scenario: a table is open, a row changes on the server, Refresh on the table's tree row. The tab keeps old rows.
- Web: `tree.ts:287-290` also reloads the open tabs of the target.
- Specs: `tree.spec.ts:205-213` asserts only the invalidate call.
- Fix: send the refresh through the `committed` seam (move it to `kira-studio`). Extend the spec with an open tab that
  must read twice.

**M4. New worktree from a remote branch proposes the remote name as the new local branch.** `kira-git/src/ref_menu.rs:149`

- Scenario: `origin/feature` has no local twin. Right click, New worktree. New branch is prefilled `origin/feature`.
  Submit creates a local branch of that name, ambiguous with the remote ref.
- Cause: the seed copies `checkout`, which is the full remote name in that case (`refs_popover.rs:627-641`,
  `view.rs:1072-1086`). Web uses `localNameForRemoteBranch`, so `feature`.
- Specs: none opens this item on a remote row.
- Fix: seed `branch` with `refs_popover::local_name(&name)`. Add a spec on both drivers.

**M5. Operations filters and Clear act on every window.** `kira-shell/src/operations/mod.rs:100-105,143-150`, `kira-core/src/oplog.rs:96-106`

- Scenario: type a filter in window A. Window B hides rows too, with an empty filter field. A new window starts with an
  active filter and a blank field. Clear in one window empties all.
- Cause: filter text, status, facets, `show_background` and `cleared_at` live in the one app-wide `OpLog`.
  `docs/architecture/ui.md:170` says Clear is per window.
- Specs: none opens two windows.
- Fix: keep only records in the shared log. Filters and `cleared_at` move to the panel. Clear must then hide records,
  not empty them.

**M6. Operations has no Automations facet, and no facet hides script runs.** `kira-shell/src/operations/mod.rs:182-204`, `operations/toolbar.rs:30-60`

- Scenario: pick "Git" while script runs exist. All runs stay listed. Runs cannot be shown alone.
- Web: `AUTOMATION_FACET` in `OperationsPanel.vue:44-50,112-114`.
- Specs: none asserts `ops-facet-automation`.
- Fix: add the facet while runs exist, gate `run_records` by `facet_allows("automation")`, add a spec on both drivers.

**M7. The shared config review shows a stale diff after Deactivate.** `kira-shell/src/config_sync/review.rs`, `diff`

- Scenario: a file has two changed entries. Select one, tick Deactivate on the other. The preview is read again with a new
  `after` text, but the pane keeps the first diff. The user then pulls against a diff that is not what gets written.
- Cause: the held `DiffView` is keyed by module and file only. Web passes the new `modified` text to `MonacoDiff`.
- Specs: `config-sync.spec.ts` never uses Deactivate in the review window.
- Fix: when the texts differ, call `DiffView::set_texts` on the held view. Spec: deactivate, serve a second preview,
  expect its text in the diff.

## Low

**L1. A late send reply clears a new draft.** `kira-data/src/stream/write.rs`, `send` callback. Send, close the form, open it
again and type before the reply: the reply clears the new form. Fix: tie the outcome to the form that sent.

**L2. Enter in the Kafka key field sends the message.** `kira-data/src/stream/write.rs:61-65`. The web field does nothing on
Enter, and a produce cannot be undone. Fix: drop the submit on that field.

**L3. The save-all failure text is doubled.** `kira-data/src/proof/shot/run.rs`, `save_all`: "Screenshot failed: Screenshot
failed: ...". Fix: wrap once.

**L4. A failed proof delete shows the raw error code.** `kira-data/src/proof/mod.rs:261` prints `CallError` as
`CODE: message`. Fix: `kira_query::error::error_text`, as every other dialog.

**L5. The No repository panel lost Retry and its error texts.** `kira-git/src/chrome.rs:95`. Web `NoRepositoryPanel.vue`
says when the folder list failed to load, offers Retry, and shows why opening a folder failed. Fix: show all three.

**L6. Deactivate during a pull keeps the review window open.** `kira-shell/src/config_sync/review.rs`, `deactivate` and
`pull` share one `AsyncAction`. `run_latest` drops the pull's callback, so the pull lands but the window never closes, and
a failure is not shown. Fix: one action per call.

**L7. "Moving window focus never polls" is `@web` only.** `sqs-poll-visibility.spec.ts`. A poll takes messages, so the GPUI
half needs its own assert.

## Checked, nothing found

- Automations: run outcome, run dialog, replace and rerun flow, preview after a failed start.
- Proof screenshots: PNG encoding, names, folder choice; specs assert pixels and names.
- Refs popover: sort, filter, caps, tag, stash and worktree rows, rename, force delete. Its spec has real asserts.
- Review comment anchors, change request focus sync, API save with history adoption, ADE timeline entries.
- Security: no secret, token or shell path problem in the sampled code.
- Performance: no main-thread or unbounded work found beyond known items.
- Duplication, against `primitives.md`, `families.ts` and codegraph: no parallel copy. M1 to M3 are gaps in the use of one
  seam (`committed.rs`), which also has no `primitives.md` row. Add one with the fix.
- Specs weakened since the lock (`4344f4d084`): compared `expect` line counts of all changed specs and read the seven with
  a net loss, two of them in part. No cover lost: the Docker log highlight moved to a `@web` case in one spec, but
  `ui-leftovers-docker-automations.spec.ts:69` still asserts it on both drivers. `@web` mentions fell from 149 to 135.

## Not covered

- Data: documents and S3 browse beyond their commit path, SQS and Kafka retention tools, console, real adapters.
- Git: graph, commit detail, review diff, conflict and rebase flows (B3 onward).
- Requests: gRPC, environments, import and export. ADE: board, plan model and status, G3, G5.
- Ops: Docker except the log view, automations side panel, panel, ADE runs and file tabs.
- Shell and shared: approvals, settings, capture window, prompts, `kira-ui` overlays, pickers and lists.
- `ade-v2-later.spec.ts` was not read. Whether the Later page keeps its scroll (web `useKeptScroll`) is unverified.
- Equal or higher `expect` counts can still hide a weaker assert; those specs were not read line by line.
- Look, formatting and anything a guard decides.
