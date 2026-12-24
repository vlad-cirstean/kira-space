# P962 step 0b: all-pending triage

Every pending case ran once on the GPUI driver (`KIRA_UI_PENDING=include`, 20 s per case) at `3ebd87e2b`. 1676 pending, 1675 fail, 1 pass.
Causes come from the first error of each case. A case can hide a second cause behind its first.
"View missing" also covers text, attribute and count assertions that fail because the view is not built.

## Causes

| Cause | Cases |
|---|---|
| view missing | 1339 |
| window not mounted | 156 |
| other assertion | 67 |
| port: page.route | 57 |
| port: toHaveClass | 22 |
| port: webPage | 12 |
| harness: context time zone and locale | 9 |
| port: data-state or unmarked attribute | 8 |
| product: text outside the catalog | 5 |

Passing, to leave the pending list: `studio/copy-coverage-docker-automations.spec.ts › update dialog and prompt host use catalog text`.

## Files per cause, other than a missing view

- window not mounted: `ade-v2-review.spec.ts` 57, `ade-v2-task-files.spec.ts` 20, `ade-v2-review-working.spec.ts` 12, `repo-file-edit.spec.ts` 8, `ade-v2-review-since.spec.ts` 5, `ade-v2-review-rereview.spec.ts` 5, `ade-v2-task-file-edit.spec.ts` 5, `opened-file-edit.spec.ts` 4, `ade-v2-review-sync.spec.ts` 4, `ade-v2-review-deleted.spec.ts` 3, `opened-files.spec.ts` 3, `list-keyboard.spec.ts` 3, `repo-file-gate.spec.ts` 3, `ade-v2-review-removed.spec.ts` 3, `ade-v2-task-files-window.spec.ts` 3, `config-sync.spec.ts` 2, `git-bound-review.spec.ts` 2, `terminal-file-links.spec.ts` 2, `ade-v2-review-agent.spec.ts` 2, `ade-v2-review-follow.spec.ts` 2, `ade-v2-review-uncommitted.spec.ts` 2, `studio/tab-window-move.spec.ts` 1, `config-sync-repos.spec.ts` 1, `git-host-azure.spec.ts` 1, `module-actions.spec.ts` 1, `ui-leftovers.spec.ts` 1, `copy-coverage.spec.ts` 1.
- other assertion: `studio/approvals-exec-layout.spec.ts` 13, `repo-workspace.spec.ts` 4, `studio/approvals-sections.spec.ts` 4, `ade-v2-task-row.spec.ts` 4, `list-keyboard.spec.ts` 4, `studio/control-sizing.spec.ts` 4, `studio/connection-order.spec.ts` 3, `selection-colour.spec.ts` 2, `prompts-typing.spec.ts` 2, `host-offline.spec.ts` 2, `resize-handle-color.spec.ts` 2, `color-rails.spec.ts` 1, `tabs-scope-db.spec.ts` 1, `agent-provider.spec.ts` 1, `copy-coverage.spec.ts` 1, `repo-order.spec.ts` 1, `studio/ui-leftovers-docker-automations.spec.ts` 1, `ade-v2-shell-bar.spec.ts` 1, `studio/tree.spec.ts` 1, `ade-v2-orchestrator.spec.ts` 1, `module-actions.spec.ts` 1, `studio/smoke.spec.ts` 1, `copy-wording.spec.ts` 1, `ade-tui-takeover.spec.ts` 1, `ade-v2-archived.spec.ts` 1, `ade-v2-card-icons.spec.ts` 1, `copy-coverage-git.spec.ts` 1, `studio/tab-multi-select.spec.ts` 1, `ui-leftovers.spec.ts` 1, `ade-v2-review-open.spec.ts` 1, `studio/api-order.spec.ts` 1, `consistency-git.spec.ts` 1, `ade-v2-task-menu.spec.ts` 1, `studio/panel-size-per-module.spec.ts` 1.
- port: page.route: `studio/docker-module.spec.ts` 13, `studio/docker-edit.spec.ts` 8, `studio/docker-restore.spec.ts` 8, `studio/docker-disk.spec.ts` 5, `consistency.spec.ts` 4, `studio/list-keyboard-docker.spec.ts` 4, `studio/copy-wording-docker-automations.spec.ts` 3, `studio/copy-coverage-docker-automations.spec.ts` 3, `studio/ui-leftovers-docker-automations.spec.ts` 3, `studio/consistency-docker-automations.spec.ts` 2, `docker-logs-copy.spec.ts` 1, `studio/panel-find.spec.ts` 1, `studio/module-state.spec.ts` 1, `copy-wording.spec.ts` 1.
- port: toHaveClass: `automations-module.spec.ts` 6, `studio/dbmcp-approval.spec.ts` 4, `ui-leftovers.spec.ts` 3, `studio/mcp-prepare.spec.ts` 3, `studio/http-history.spec.ts` 1, `studio/grpc-request.spec.ts` 1, `automations-scripts.spec.ts` 1, `studio/http-request.spec.ts` 1, `ui-leftovers-git.spec.ts` 1, `studio/studio-mcp-settings.spec.ts` 1.
- port: webPage: `graph-blank-rows.spec.ts` 4, `scrollbars.spec.ts` 3, `studio/studio-mcp-copy.spec.ts` 1, `ade-v2-later.spec.ts` 1, `agent-usage.spec.ts` 1, `copy-icon-button.spec.ts` 1, `studio/e2e-concurrency.spec.ts` 1.
- harness: context time zone and locale: `studio/proof-markdown.spec.ts` 8, `studio/cell-editor.spec.ts` 1.
- port: data-state or unmarked attribute: `ade-v2-automations.spec.ts` 2, `hosts.spec.ts` 2, `studio/grpc-request.spec.ts` 1, `ui-leftovers-git.spec.ts` 1, `consistency.spec.ts` 1, `list-keyboard-git.spec.ts` 1.
- product: text outside the catalog: `copy-coverage.spec.ts` 5.

## Uses in spec files that hold pending cases

Source matches in spec files, not cases. Calls made inside helpers, `page.route` among them, do not show.

| Construct | Matches | Files |
|---|---|---|
| toHaveClass | 69 | 26: `studio/cell-editor.spec.ts`, `studio/dbmcp-approval.spec.ts`, `ade-v2-review.spec.ts`, `studio/grpc-request.spec.ts`, `studio/http-history.spec.ts`, `ui-leftovers.spec.ts`, `studio/api-ui-consistency.spec.ts`, `studio/autocomplete.spec.ts` and more |
| data-state | 68 | 30: `studio/tree.spec.ts`, `studio/api-agent-access.spec.ts`, `studio/connection-privacy.spec.ts`, `ade-agent-port.spec.ts`, `ade-v2-automations.spec.ts`, `hosts.spec.ts`, `studio/connection-mask-review.spec.ts`, `ade-v2-review.spec.ts` and more |
| webPage or webEval | 67 | 35: `studio/proof-window.spec.ts`, `studio/api-field-caret.spec.ts`, `docker-logs-copy.spec.ts`, `studio/api-ui-consistency.spec.ts`, `ade-v2-plan.spec.ts`, `capture.spec.ts`, `graph-blank-rows.spec.ts`, `studio/http-request.spec.ts` and more |
| toHaveCSS | 61 | 20: `selection-colour.spec.ts`, `dialog-surface.spec.ts`, `studio/proof-task-band.spec.ts`, `ade-v2-plan.spec.ts`, `repo-graph-columns.spec.ts`, `studio/api-ui-consistency.spec.ts`, `studio/connection-files.spec.ts`, `studio/dbmcp-preview.spec.ts` and more |
| selectOption | 14 | 9: `repo-script-picker.spec.ts`, `repo-services.spec.ts`, `studio/http-request-body.spec.ts`, `ade-agent-port.spec.ts`, `agent-provider.spec.ts`, `host-offline.spec.ts`, `repo-commit-detail.spec.ts`, `studio/connection-privacy.spec.ts` and more |
| blur | 8 | 7: `studio/sqs-poll-visibility.spec.ts`, `ade-v2-panel-forward.spec.ts`, `ade-v2-task-title-line.spec.ts`, `capture.spec.ts`, `studio/autocomplete.spec.ts`, `studio/docker-edit.spec.ts`, `studio/s3-object-edit.spec.ts` |
| toHaveJSProperty | 2 | 1: `studio/dbmcp-preview.spec.ts` |
| context time zone or locale | 5 | 2: `studio/proof-markdown.spec.ts`, `studio/cell-editor.spec.ts` |
| pointer drag (page.mouse, dragTo) | 169 | 44: `panel-resize.spec.ts`, `ade-v2-review.spec.ts`, `studio/connection-order.spec.ts`, `ade-v2-plan.spec.ts`, `resize-handle-color.spec.ts`, `studio/api-order.spec.ts`, `studio/api-ui-consistency.spec.ts`, `ade-v2-panel.spec.ts` and more |
