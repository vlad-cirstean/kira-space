# P963 wire session status

Session 3, stopped. No agents running, no scheduled checks, no subscriptions.

- Landed: P963 packets A, B, C (strict requests, recorded values, required fields, completeness check), both reviews
  fixed. Mocks must carry every always-sent field; a new bound method or channel needs a recorded value.
- `check:phase` (base `bca85ca9`): not green. Green: lint, dead code, cycles, licences, Go tests, clippy, generated
  wire code, cargo-shear. Failing, filed as P963-9 to P963-11: duplication, crate rules, three Rust test targets.
- P963 is not complete: needs that gate green. Not confirmed by hand: a missing field and a removed recorded entry
  each fail (the unknown field case was).
- P961 closing check: same gate, not green.
- Open requests: `requests-P963-wire.md`. P967 planned only, P969 not started.

## Full run on 34f4784b2b (pending tests included)

GPUI: 1742 passed, 776 failed: 157 not listed as pending, the rest pending. Mock fixes and P969 pushed after.
gpui-pending: 684 to 619. Left per area: ade 302, studio 155, repo 36, copy 15, consistency 14, others 97.
check:phase (base bca85ca9): red at lint:dup (helper). P969 writer also saw clippy result_large_err at
kira-data/src/paged.rs:254,261 (helper). CI jobs of P969 are untried. specs/*.spec.ts run nowhere in CI.

Failing and not pending, by file (owner is a guess by area):

- `operations.spec.ts` 14: helper?
- `ade-v2-review.spec.ts` 13: main
- `ade-v2-panel.spec.ts` 10: main
- `terminal-file-links.spec.ts` 10: unheld or main?
- `ade-v2-task-branches.spec.ts` 9: main
- `ade-v2-merged.spec.ts` 6: main
- `operations-db.spec.ts` 6: helper?
- `repo-workspace.spec.ts` 6: unheld or main?
- `ade-v2-main-branches.spec.ts` 5: main
- `ade-v2-review-working.spec.ts` 5: main
- `terminal-links.spec.ts` 5: unheld or main?
- `ade-v2-details-links.spec.ts` 4: main
- `ade-v2-review-rereview.spec.ts` 4: main
- `ade-v2-worktree-remove.spec.ts` 4: main
- `ade-v2-repo-script.spec.ts` 3: main
- `ade-v2-sandbox.spec.ts` 3: main
- `studio/grpc-request.spec.ts` 3: helper?
- `ade-v2-agent-multi-worktree.spec.ts` 2: main
- `ade-v2-agent-ops.spec.ts` 2: main
- `ade-v2-many-branches.spec.ts` 2: main
- `ade-v2-review-uncommitted.spec.ts` 2: main
- `automations-recurring.spec.ts` 2: helper?
- `automations-restore.spec.ts` 2: helper?
- `list-keyboard.spec.ts` 2: unheld or main?
- `module-actions.spec.ts` 2: unheld or main?
- `ade-v2-automations.spec.ts` 1: main
- `ade-v2-multi-worktree.spec.ts` 1: main
- `ade-v2-panel-tabs.spec.ts` 1: main
- `ade-v2-review-open.spec.ts` 1: main
- `ade-v2-setup-reattach.spec.ts` 1: main
- `ade-v2-task-panel.spec.ts` 1: main
- `ade-v2-worktree-ops.spec.ts` 1: main
- `automations-lifecycle.spec.ts` 1: helper?
- `automations-mcp.spec.ts` 1: helper?
- `automations-module.spec.ts` 1: helper?
- `config-sync.spec.ts` 1: unheld or main?
- `copy-coverage.spec.ts` 1: unheld or main?
- `git-worktree-remove.spec.ts` 1: unheld or main?
- `modules.spec.ts` 1: unheld or main?
- `opened-file-edit.spec.ts` 1: unheld or main?
- `repo-file-edit.spec.ts` 1: unheld or main?
- `repo-graph-failures.spec.ts` 1: unheld or main?
- `repo-review-interaction.spec.ts` 1: unheld or main?
- `running-ops-status.spec.ts` 1: helper?
- `scrollbars.spec.ts` 1: unheld or main?
- `session-restore.spec.ts` 1: unheld or main?
- `settings-ops-merged.spec.ts` 1: helper?
- `studio/api-tab-close.spec.ts` 1: helper?
- `studio/data-view.spec.ts` 1: unheld or main?
- `studio/grpc-request-conflict.spec.ts` 1: helper?
- `studio/http-raw.spec.ts` 1: helper?
- `studio/panel-size-per-module.spec.ts` 1: unheld or main?
- `studio/settings-apply-on-save.spec.ts` 1: unheld or main?
- `studio/tab-multi-select.spec.ts` 1: unheld or main?
- `tabs-scope-db.spec.ts` 1: unheld or main?
- `widgets/forms.spec.ts` 1: unheld or main?

## Triage of the 157 (wire)

Taking: mock data and harness under `apps/kira-space/tests/ui` for non-ade specs, and unheld crates that the
terminal link, repo workspace, module, config sync, copy coverage, list keyboard and widget specs need.
Not taking: `ade-v2-*` specs (main), held crates (helper, main).

Result: 45 non-ADE failures fixed (mock data). Changed specs pass on web `ui` (109) and GPUI, except those below.
Left, with likely owner (guessed by area):

- helper (`kira-shell`): `operations.spec.ts:238`, `:266`, `operations-db.spec.ts:208` (expanded rows clipped or
  not listed).
- helper: `studio/http-raw.spec.ts:169` ("Added" not marked).
- main (`kira-ui` gallery): `widgets/forms.spec.ts:7`, `gallery/forms.rs:566` sets "Placeholder", web says "Name".
- not triaged, owner open: `copy-coverage.spec.ts:382` (`approval-chord-approve` text "Ctrl+Enter" outside the
  catalog), `config-sync.spec.ts:105` (Pull sends no apply), `repo-graph-failures.spec.ts:140` (auto-fetch marker),
  `repo-review-interaction.spec.ts:177` (comment chips), `studio/data-view.spec.ts:630` (run-state colour),
  `studio/panel-size-per-module.spec.ts:59` (pushed width 420 not applied).
- main: all `ade-v2-*`.

## Full run on 994a1efaf1 (pending included)

41 failing and not pending (22 in ade-*). gpui-pending 554 to 553; left per area: ade 239, studio 155, repo 36, copy 15, consistency 14, others 94.

`ade-v2-review.spec.ts` 16 main, `terminal-links.spec.ts` 5 open, `ade-v2-details-links.spec.ts` 4 main, `ade-v2-review-agent.spec.ts` 2 main, `git-bound-review.spec.ts` 2 open, `operations.spec.ts` 2 helper?, `config-sync.spec.ts` 1 open, `copy-coverage.spec.ts` 1 open, `operations-db.spec.ts` 1 helper?, `repo-graph-failures.spec.ts` 1 open, `repo-review-interaction.spec.ts` 1 open, `scrollbars.spec.ts` 1 open, `studio/data-view.spec.ts` 1 open, `studio/http-raw.spec.ts` 1 helper?, `studio/panel-size-per-module.spec.ts` 1 open, `widgets/forms.spec.ts` 1 main

check:phase on 994a1efaf1 (base bca85ca9): red at lint:licenses, direct.rust review entries missing for arc-swap,
raw-window-handle, objc2, objc2-app-kit, objc2-foundation (from b9dca7bc31, dd084effaf; owner P964). Stops there.

## Full run after 994a1efaf1 moved (pending included)

75 failing and not pending. gpui-pending 452 to 450; most left: studio 155, ade 142, repo 36, copy 15, consistency 14.
Owners: ade-* main; repo-*, git-* git-screens writer; operations helper?. `ade-v2-task-files.spec.ts` 20, `ade-v2-proof-chain.spec.ts` 12, `ade-v2-db-audit.spec.ts` 8, `ade-v2-last-said.spec.ts` 5, `terminal-links.spec.ts` 5, `ade-v2-task-file-edit.spec.ts` 4, `ade-v2-timeline.spec.ts` 4, `ade-v2-details-list.spec.ts` 3, `list-keyboard.spec.ts` 3, `ade-v2-details-autoupdate.spec.ts` 2, `ade-v2-details-open.spec.ts` 1, `ade-v2-last-said-layout.spec.ts` 1, `config-sync.spec.ts` 1, `copy-coverage.spec.ts` 1, `repo-graph-failures.spec.ts` 1, `repo-review-interaction.spec.ts` 1, `scrollbars.spec.ts` 1, `studio/http-raw.spec.ts` 1, `widgets/forms.spec.ts` 1

## Fix pass, `wt-3` (2026-12-24)

Taken: UI harness only, `packages/workbench/src/testing/ui/scenarios/terminalLinks.ts`,
`apps/kira-space/tests/ui/config-sync.spec.ts`, their spec-lock rows. Then, given by main: `kira-ui` `gallery/forms.rs` (input-lg placeholder, fixed).

Left for the owner (held areas), by failure:

- main, `kira-shell`: `copy-coverage.spec.ts` DB MCP approval dialog. `approvals/dialog.rs` names the chord chip
  `approval-chord-approve`, so the `-shortcut` data rule misses it and "Ctrl+Enter" reads as chrome.
- main, `kira-ui`: `scrollbars.spec.ts` nested scroller. The scenario injects a DOM probe and has no GPUI branch;
  it needs a nested scroller surface in the gallery, then a branch in `scenarios/scrollbars.ts`.
- helper, `kira-api`: `studio/http-raw.spec.ts:169`, "Added" text with no mark (`http/edit_raw.rs` view).
- main: `repo-graph-failures.spec.ts`, `repo-review-interaction.spec.ts` (`repo-*`), all `ade-v2-*`.

Pass now with no change: `list-keyboard`, `studio/data-view`, `studio/panel-size-per-module`.

## Textarea cell wraps (fixed)

`gpui-base` is vendored (`vendor/gpui-base/KIRA-PATCH.md`): the measure pass does not wrap at near-zero width.
`studio/http-raw` "the editor" passes. Left: `studio/api-agent-access` matrix, unmarked truncated secret dots.

## Full run on 57e4109c70 (pending included)

9 failing and not pending. gpui-pending 362 to 354; most left: studio 135, ade 100, repo 24, copy 14, agent 13.
`ade-v2-review-agent.spec.ts` 2, `ade-v2-panel.spec.ts` 1, `ade-v2-review-uncommitted.spec.ts` 1, `ade-v2-task-flow.spec.ts` 1, `ade-v2-worktree-remove.spec.ts` 1, `copy-coverage.spec.ts` 1, `scrollbars.spec.ts` 1, `studio/http-raw.spec.ts` 1

## Full run on 887b2ca8c0 (pending included)

2207 passed, 318 failed; 24 failing and not pending. gpui-pending 294 to 294; most left: ade 97, studio 97, repo 24, copy 14, consistency 9.
`agent-usage.spec.ts` 10, `ui-leftovers.spec.ts` 5, `panel-resize.spec.ts` 3, `studio/copy-coverage-docker-automations.spec.ts` 2, `ade-v2-dialogs.spec.ts` 1, `ade-v2-review-uncommitted.spec.ts` 1, `host-offline.spec.ts` 1, `scrollbars.spec.ts` 1
Phase check: conventions red (N23, N27 fixed after this tip; N28 mixed lock commits 03346b8f36, 96f32e6319, 70f1f5939d need the owner).

## Full run on 55e6b8f2c8 (pending included)

2249 passed, 276 failed; 7 failing and not pending: `agent-usage.spec.ts` 4, `studio/copy-coverage-docker-automations.spec.ts` 2, `scrollbars.spec.ts` 1. gpui-pending 243.
Phase check: conventions red, 26 N28 hits from 96f32e6319, 03346b8f36, 70f1f5939d (owner decides).

## Full run on 223cfedad9 (pending included, after the rem fix)

2289 passed, 236 failed; 27 failing and not pending. gpui-pending 209.
`ade-agent-settings.spec.ts` 8, `host-offline.spec.ts` 3, `list-keyboard.spec.ts` 3, `shortcut-hints.spec.ts` 3, `ade-v2-task-row.spec.ts` 2, `copy-coverage.spec.ts` 2, `ade-agent-port.spec.ts` 1, `ade-agents-tab.spec.ts` 1, `ade-v2-card-icons.spec.ts` 1, `ade-v2-needs-chip.spec.ts` 1, `ade-v2-workflow-playbooks.spec.ts` 1, `studio/connection-mcp-access.spec.ts` 1

## Hand checks (2026-12-25, `wt-3`, base `29273e32d5`)

`sh scripts/cargo.sh test --locked --all-features -p kira-wire@0.0.0 --test contract` passed 2 of 2 before and failed
with two temporary edits to `kira-wire/testdata/recorded`, then restored:

- Missing required field: `go` removed from the `AppService.Info` result: `AppService.Info result: missing field \`go\``.
- Removed recorded entry: `kira:adetask:board` removed from `events.json`:
  `kira:adetask:board payload: no recorded value in events.json`.

The unknown-field case failed by hand earlier. All three checks of `P963.md` are done.

## P963-8, refused and dropped events (2026-12-25)

- `29273e32d5`: a refused event fails the running gRPC call; git state only events feed is read again.
- `kira-git-state`: a lost event (refused, or dropped: `hub::on_resync`) reads the state again, remote progress and
  auto-fetch included (`scope.rs` `on_repo_event`, `on_repo_changed`; `repo_heads.rs`). Stale progress is cleared.
- A refused gRPC event fails only the call whose `callId` it names (`Push::refused` keeps the value as sent). With no
  readable `callId` every running call still fails: the event could be any of theirs, and nothing reads it again.
