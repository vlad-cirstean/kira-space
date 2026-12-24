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

## Full run on 126d0f4f43

GPUI suite: 1450 passed, 256 failed. check:phase (base bca85ca9) red at lint:dup; past it, lint:crates
(P963-10). cargo test: kira-gallery, kira-git-state, kira-ui targets (P963-11). clippy and generated code green.

Main cause seen: UI mocks omit fields P963 made required (wire's). Mock fix sits unpushed on wire-wt-2,
untested: auto mode refused the targeted runs; asked the owner. Areas I take: those mocks only.

Failures by file (count, first lines). Owner of rows without a missing field is a guess by area:

- `repo-workspace.spec.ts` 21 (line 96, 146, 131, 207, ...): wire? (mocks patched, untested)
- `studio/grpc-request.spec.ts` 16 (line 200, 313, 268, 451, ...): wire (16 show a missing field)
- `operations.spec.ts` 14 (line 59, 88, 108, 127, ...): helper
- `studio/api-ui-consistency.spec.ts` 10 (line 80, 59, 254, 726, ...): wire (10 show a missing field)
- `terminal-file-links.spec.ts` 10 (line 124, 94, 142, 158, ...): wire? (mocks patched, untested)
- `studio/tab-window-move.spec.ts` 9 (line 252, 282, 357, 311, ...): wire? (mocks patched, untested)
- `list-keyboard.spec.ts` 8 (line 64, 113, 521, 221, ...): wire (5 show a missing field)
- `packages/workbench/src/testing/ui/scenarios/automationsSmart.ts` 7 (line 189, 364, 258, 382, ...): wire (1 show a missing field)
- `operations-db.spec.ts` 6 (line 34, 64, 79, 208, ...): helper
- `packages/workbench/src/testing/ui/scenarios/automationsRuns.ts` 6 (line 126, 152, 181, 192, ...): wire? (mocks patched, untested)
- `packages/workbench/src/testing/ui/scenarios/automationsRecurring.ts` 5 (line 163, 155, 179, 206, ...): wire? (mocks patched, untested)
- `repo-graph-failures.spec.ts` 5 (line 99, 120, 136, 156, ...): wire? (mocks patched, untested)
- `studio/api-tab-close.spec.ts` 5 (line 107, 200, 210, 255, ...): wire (5 show a missing field)
- `ade-v2-details-links.spec.ts` 4 (line 121, 150, 264, 301): main
- `packages/workbench/src/testing/ui/scenarios/terminalLinks.ts` 4 (line 46, 67, 81, 105): helper
- `studio/view-connection-drop.spec.ts` 4 (line 44, 72, 186, 202): wire (4 show a missing field)
- `ui-leftovers.spec.ts` 4 (line 151, 535, 602, 647): wire (3 show a missing field)
- `ade-v2-many-branches.spec.ts` 3 (line 56, 63, 85): wire (3 show a missing field)
- `copy-coverage.spec.ts` 3 (line 477, 554, 593): wire (2 show a missing field)
- `packages/workbench/src/testing/ui/scenarios/automationsTabs.ts` 3 (line 243, 288, 304): wire? (mocks patched, untested)
- `repo-commit-meta.spec.ts` 3 (line 13, 39, 87): main
- `repo-review-interaction.spec.ts` 3 (line 27, 41, 177): main
- `studio/redis-edit.spec.ts` 3 (line 71, 111, 92): wire (3 show a missing field)
- `studio/slick-grid.spec.ts` 3 (line 897, 1043, 942): main
- `studio/sqs-poll-visibility.spec.ts` 3 (line 91, 134, 164): wire (3 show a missing field)
- `studio/tab-filter-state.spec.ts` 3 (line 168, 203, 230): wire (2 show a missing field)
- `ade-v2-agent-ops.spec.ts` 2 (line 43, 61): main
- `automations-runs-layout.spec.ts` 2 (line 74, 87): wire? (mocks patched, untested)
- `list-keyboard-git.spec.ts` 2 (line 45, 16): main
- `module-actions.spec.ts` 2 (line 159, 193): wire? (mocks patched, untested)
- `packages/workbench/src/testing/ui/scenarios/automationsLifecycle.ts` 2 (line 79, 97): wire? (mocks patched, untested)
- `packages/workbench/src/testing/ui/scenarios/automationsResume.ts` 2 (line 55, 78): helper
- `packages/workbench/src/testing/ui/scenarios/automationsSecrets.ts` 2 (line 166, 152): wire? (mocks patched, untested)
- `panel-find.spec.ts` 2 (line 60, 76): wire? (mocks patched, untested)
- `repo-graph-change-request-index.spec.ts` 2 (line 108, 125): wire? (mocks patched, untested)
- `repo-resize.spec.ts` 2 (line 20, 44): main
- `studio/api-secret-reveal-isolation.spec.ts` 2 (line 102, 184): wire (2 show a missing field)
- `studio/browse-folder-nav.spec.ts` 2 (line 30, 45): wire (2 show a missing field)
- `studio/collections.spec.ts` 2 (line 287, 336): wire (2 show a missing field)
- `studio/credential-reveal.spec.ts` 2 (line 97, 114): wire? (mocks patched, untested)
- `studio/immediate-write-connection-drop.spec.ts` 2 (line 73, 103): wire (2 show a missing field)
- `studio/stream-produce.spec.ts` 2 (line 64, 98): wire (2 show a missing field)
- `studio/tab-switch-retention.spec.ts` 2 (line 22, 73): wire (2 show a missing field)
- `ui-leftovers-git.spec.ts` 2 (line 103, 121): main
- `ade-v2-panel-open.spec.ts` 1 (line 48): wire (1 show a missing field)
- `approvals-one-at-a-time.spec.ts` 1 (line 18): main
- `automations-module.spec.ts` 1 (line 173): wire (1 show a missing field)
- `automations-recurring.spec.ts` 1 (line 12): helper
- `automations-scripts.spec.ts` 1 (line 109): wire? (mocks patched, untested)
- `config-sync.spec.ts` 1 (line 105): main
- `consistency-git.spec.ts` 1 (line 24): wire? (mocks patched, untested)
- `copy-coverage-git.spec.ts` 1 (line 186): wire? (mocks patched, untested)
- `copy-wording.spec.ts` 1 (line 141): wire (1 show a missing field)
- `git-bound-review.spec.ts` 1 (line 109): wire (1 show a missing field)
- `git-host-azure.spec.ts` 1 (line 20): main
- `git-host-provider.spec.ts` 1 (line 60): main
- `git-worktree-remove.spec.ts` 1 (line 97): main
- `modules.spec.ts` 1 (line 47): wire? (mocks patched, untested)
- `opened-file-edit.spec.ts` 1 (line 117): wire (1 show a missing field)
- `packages/workbench/src/testing/ui/scenarios/automationsFile.ts` 1 (line 136): wire (1 show a missing field)
- `packages/workbench/src/testing/ui/scenarios/automationsOrder.ts` 1 (line 63): helper
- `packages/workbench/src/testing/ui/scenarios/scrollbars.ts` 1 (line 173): main
- `repo-commit-detail.spec.ts` 1 (line 100): main
- `repo-file-edit.spec.ts` 1 (line 226): wire? (mocks patched, untested)
- `repo-file-tree.spec.ts` 1 (line 15): main
- `repo-graph-change-request-badge.spec.ts` 1 (line 34): wire? (mocks patched, untested)
- `repo-graph-lifecycle.spec.ts` 1 (line 55): wire? (mocks patched, untested)
- `repo-graph-rewalk.spec.ts` 1 (line 70): wire? (mocks patched, untested)
- `repo-last-active.spec.ts` 1 (line 39): wire? (mocks patched, untested)
- `repo-order.spec.ts` 1 (line 81): main
- `running-ops-status.spec.ts` 1 (line 34): helper
- `session-restore.spec.ts` 1 (line 154): wire? (mocks patched, untested)
- `settings-ops-merged.spec.ts` 1 (line 69): wire? (mocks patched, untested)
- `studio/api-lifecycle.spec.ts` 1 (line 130): wire (1 show a missing field)
- `studio/api-request-conflict.spec.ts` 1 (line 88): wire (1 show a missing field)
- `studio/confirm-focus.spec.ts` 1 (line 62): wire? (mocks patched, untested)
- `studio/console-large-result.spec.ts` 1 (line 336): wire (1 show a missing field)
- `studio/data-view.spec.ts` 1 (line 630): main
- `studio/dbmcp-review-connection.spec.ts` 1 (line 61): wire (1 show a missing field)
- `studio/definition.spec.ts` 1 (line 132): main
- `studio/http-curl.spec.ts` 1 (line 154): wire? (mocks patched, untested)
- `studio/http-dynamic-values.spec.ts` 1 (line 93): wire (1 show a missing field)
- `studio/http-history.spec.ts` 1 (line 130): wire (1 show a missing field)
- `studio/http-raw.spec.ts` 1 (line 169): wire? (mocks patched, untested)
- `studio/http-request.spec.ts` 1 (line 476): wire (1 show a missing field)
- `studio/http-variables.spec.ts` 1 (line 371): wire (1 show a missing field)
- `studio/interaction.spec.ts` 1 (line 507): wire? (mocks patched, untested)
- `studio/panel-find.spec.ts` 1 (line 39): wire (1 show a missing field)
- `studio/panel-size-per-module.spec.ts` 1 (line 59): main
- `studio/script-order.spec.ts` 1 (line 142): wire? (mocks patched, untested)
- `studio/settings-apply-on-save.spec.ts` 1 (line 92): wire (1 show a missing field)
- `studio/stream-copy.spec.ts` 1 (line 55): wire (1 show a missing field)
- `studio/tab-multi-select.spec.ts` 1 (line 261): main
- `tabs-scope-db.spec.ts` 1 (line 38): main
