# P959 step 2: files per stream, and what a writer must know

Codemod commit `5170d6e0d`, on top of `dbcfcd4ac`. Paths below are under `apps/kira-space/tests/ui/`. Every spec is in
exactly one stream (429). `driver-contract.spec.ts` belongs to the harness and to no stream.

## Writer rules

Read `docs/architecture/gpui-testing.md` ("Converting and locking specs" and "TypeScript driver") first. The plan's
step 2 rules hold: change how a value is read, never what is claimed.

- GPUI marks have no classes, ids, tags or `data-state`. `toHaveClass`, `toContainClass`, `toHaveJSProperty` and
  `toHaveScreenshot` throw on GPUI, negated too. Assert a state attribute or `toHaveCSS`, or tag the test `@web`.
- `toHaveCSS` and `style` read only `color`, `background-color`, `border-*-color`, `width`, `height` on GPUI.
- A selector may use `data-*`, `role`, `value`, `disabled` and the `aria-*` names listed there. No class, tag or
  XPath: use a test id or `part()` from `driver/parts.ts`.
- `blur`, `selectOption`, `clock.setFixedTime`, `clock.setSystemTime`, `timezoneId` and `locale` throw on GPUI.
- Every `'REASON?'` the codemod wrote needs a real reason: `settle(page, '<why time must pass>', ms)`. N28 refuses
  the placeholder. Drop the call instead only if a web-first assertion already waits for the same thing.
- A call with no mock, an app error, unrecorded text or a host leak fails a GPUI test at teardown. A spec that means
  one drains it with `report(page)` from `driver/web.ts`.
- Web-by-nature helpers live in `testing/ui/webOnly.ts`. `@web` in a title keeps a test off GPUI.
- Do not edit `scripts/checks/baselines/n28.json`: the count is lower-only, so a converted file passes as it is.
- Check each converted file with `bun scripts/spec-conversion/compare.ts dbcfcd4ac <file>` (base: before the
  codemod) and with `tsgo --noEmit -p apps/kira-space/tsconfig.neutral.json`, filtered to your files.
- A Playwright `evaluate` on a node the app replaces reads a detached node (width 0). Wait for the state that causes
  the rebuild first, as `studio/slick-grid.spec.ts` P195 does for the header key badges.
- A new part, test id or helper goes as one line into `plans/P959-requests-<stream>.md`; no own workaround.
  Web-only fates go into `plans/P959-web-only-<stream>.md`.

## Compare after the codemod

`compare.ts dbcfcd4ac`: 417 files, 240 notes, 2 failures. Both failures are one change in `panel-resize.spec.ts`:
the type annotation of the module table `releases` went from `Page` to `UiPage`. Data and claims are the same.
Notes: 237 "subject changed" (class selector to `part()`, `scrollTop`/`scrollLeft` to `scroll`), 3 "read another way"
(`getComputedStyle` to `style`). The reviewer reads them in step 3.

## Open: `lint:dup` after the codemod

`bun run lint:dup` passes at `dbcfcd4ac` and fails after the codemod: `ts.test` is 14680 clone lines, baseline 14454.
Measured with the ratchet's jscpd settings over `apps/kira-space/tests`, clone lines rose by 333, of which 272 are
import lines: the codemod adds up to three driver imports to each file. It must be green by H1. The baseline is not
raised. Fix either in the import layout (one driver specifier for types, `expect`, `part` and the web functions) or
by removing real repeats in the specs while converting; the harness owner decides before the lock.

## Residue and web-only counts

The codemod left 984 residue hits, 70 of them `'REASON?'`. It lists 16 web-only tests; the plan counted 91. The
codemod matches its pattern in a test's own body only, so a writer must also give a fate to a test that reaches the
DOM through a helper or through residue.

| Stream | Files by name | Files | Residue hits | of them `REASON?` | web-only listed |
|---|---|---|---|---|---|
| 1 | `ade-*` | 107 | 190 | 8 | 3 |
| 2 | top level except `ade`, `repo`, `git`, `settings` | 82 | 144 | 10 | 5 |
| 3 | `repo*`, `git*`, `settings*` | 52 | 104 | 5 | 4 |
| 4 | `studio/`: `api`, `http`, `grpc`, `connection*`, `dbmcp`, `docker`, `proof`, `control`, `collections`, `environments`, `secret*`, `saved`, `sqs`, `s3`, `credential`, `settings` | 73 | 174 | 2 | 1 |
| 5 | `studio/`: `grid`, `slick`, `cell`, `copy`, `data*`, `mask`, `budgets`, `perf`, `console`, `document`, `stream`, `row`, `view`, `op`, `tooltips`, `interaction`, `native`, `immediate` | 46 | 209 | 33 | 3 |
| 6 | `studio/`: every other name | 69 | 163 | 12 | 0 |

The plan's table says 47 files for stream 5 and 68 for stream 6. By the names it gives, the split is 46 and 69.

## Stream 1

Files, with residue hits in brackets:

```
ade-agent-context.spec.ts
ade-agent-port.spec.ts (3)
ade-agent-settings.spec.ts
ade-agents-tab.spec.ts
ade-ids.spec.ts
ade-mobile-approval.spec.ts
ade-repos.spec.ts
ade-terminal-lazy.spec.ts
ade-tui-takeover.spec.ts
ade-v2-add-link.spec.ts
ade-v2-add.spec.ts
ade-v2-agent-multi-worktree.spec.ts
ade-v2-agent-ops.spec.ts
ade-v2-archive.spec.ts
ade-v2-archived.spec.ts
ade-v2-artifacts-open.spec.ts (1)
ade-v2-artifacts.spec.ts
ade-v2-automations.spec.ts
ade-v2-background-ops.spec.ts
ade-v2-base-rebase.spec.ts (1)
ade-v2-board-coalesce.spec.ts (2)
ade-v2-branch-picker.spec.ts (1)
ade-v2-branch-sessions.spec.ts
ade-v2-card-icons.spec.ts (3)
ade-v2-db-audit.spec.ts (2)
ade-v2-details-autoupdate.spec.ts (3)
ade-v2-details-files.spec.ts
ade-v2-details-links.spec.ts (4)
ade-v2-details-list.spec.ts (2)
ade-v2-details-open.spec.ts
ade-v2-details-rules.spec.ts
ade-v2-details-watch.spec.ts
ade-v2-dialogs.spec.ts (4)
ade-v2-force-push.spec.ts
ade-v2-found-links.spec.ts (1)
ade-v2-git-exec.spec.ts
ade-v2-handover.spec.ts
ade-v2-kira-requests.spec.ts
ade-v2-last-said-layout.spec.ts (1)
ade-v2-last-said.spec.ts (4)
ade-v2-later.spec.ts (1)
ade-v2-launch.spec.ts
ade-v2-link-categories.spec.ts (4)
ade-v2-links-strip.spec.ts (1)
ade-v2-main-branches.spec.ts (1)
ade-v2-many-branches.spec.ts
ade-v2-merged.spec.ts
ade-v2-multi-worktree.spec.ts
ade-v2-needs-chip.spec.ts
ade-v2-notes.spec.ts (14)
ade-v2-op-kinds.spec.ts
ade-v2-orchestrator.spec.ts
ade-v2-pair-check.spec.ts (1)
ade-v2-panel-forward.spec.ts (1)
ade-v2-panel-open.spec.ts
ade-v2-panel-tabs.spec.ts
ade-v2-panel.spec.ts (1)
ade-v2-passive-base.spec.ts
ade-v2-passive-git.spec.ts
ade-v2-plan.spec.ts (23)
ade-v2-pr-glyph.spec.ts (3)
ade-v2-proof-chain.spec.ts (10)
ade-v2-repo-script.spec.ts
ade-v2-repo-updating.spec.ts
ade-v2-required-services.spec.ts
ade-v2-retention.spec.ts (3)
ade-v2-review-agent.spec.ts
ade-v2-review-deleted.spec.ts (4)
ade-v2-review-follow.spec.ts (2)
ade-v2-review-open.spec.ts (4)
ade-v2-review-removed.spec.ts
ade-v2-review-rereview.spec.ts (1)
ade-v2-review-since.spec.ts (9)
ade-v2-review-sync.spec.ts
ade-v2-review-uncommitted.spec.ts (3)
ade-v2-review-working.spec.ts (5)
ade-v2-review.spec.ts (22)
ade-v2-row-actions.spec.ts
ade-v2-row-tips.spec.ts
ade-v2-sandbox.spec.ts
ade-v2-session-status.spec.ts (1)
ade-v2-sessions-menu.spec.ts (2)
ade-v2-sessions.spec.ts (4)
ade-v2-setup-reattach.spec.ts
ade-v2-shell-bar.spec.ts (4)
ade-v2-shell.spec.ts
ade-v2-status-glance.spec.ts
ade-v2-task-branches.spec.ts
ade-v2-task-colours.spec.ts (1)
ade-v2-task-done.spec.ts
ade-v2-task-file-edit.spec.ts (1)
ade-v2-task-files-window.spec.ts (5)
ade-v2-task-files.spec.ts (7)
ade-v2-task-flow.spec.ts
ade-v2-task-kinds.spec.ts
ade-v2-task-launch.spec.ts (1)
ade-v2-task-menu.spec.ts (1)
ade-v2-task-panel.spec.ts (3)
ade-v2-task-row.spec.ts (9)
ade-v2-task-start.spec.ts (1)
ade-v2-task-step.spec.ts (1)
ade-v2-task-title-line.spec.ts (3)
ade-v2-timeline.spec.ts (1)
ade-v2-workflow-playbooks.spec.ts
ade-v2-worktree-ops.spec.ts
ade-v2-worktree-prepare.spec.ts
ade-v2-worktree-remove.spec.ts
```

Web-only, listed by the codemod:

```
ade-v2-plan.spec.ts:447: 'a card is a 6px rounded box with a 1px edge in its task colour on the plan ground, 8px from its same-day neighbour'
ade-v2-plan.spec.ts:563: 'pressing a card shows no ring, border or outline; keyboard focus still rings'
ade-v2-shell-bar.spec.ts:33: 'at 1440px the top bar is one grid line'
```

## Stream 2

Files, with residue hits in brackets:

```
agent-claim.spec.ts
agent-provider.spec.ts (3)
agent-rules.spec.ts
agent-usage.spec.ts (5)
approvals-alignment.spec.ts (12)
approvals-first-frame.spec.ts
approvals-one-at-a-time.spec.ts (1)
approvals-payload.spec.ts (1)
approvals.spec.ts
automations-environment.spec.ts
automations-file.spec.ts
automations-form.spec.ts
automations-lifecycle.spec.ts
automations-mcp.spec.ts (3)
automations-module.spec.ts (2)
automations-ops.spec.ts
automations-order.spec.ts
automations-recurring.spec.ts
automations-restore.spec.ts
automations-resume.spec.ts
automations-runs-layout.spec.ts
automations-runs.spec.ts
automations-scripts.spec.ts
automations-secrets.spec.ts
automations-smart.spec.ts
automations-tabs.spec.ts
capture.spec.ts (3)
color-rails.spec.ts (1)
config-sync-repos.spec.ts (3)
config-sync.spec.ts
consistency-git.spec.ts (1)
consistency.spec.ts (10)
copy-coverage-git.spec.ts (1)
copy-coverage.spec.ts (2)
copy-icon-button.spec.ts (5)
copy-wording-git.spec.ts
copy-wording.spec.ts
dialog-surface.spec.ts
docker-logs-copy.spec.ts (5)
focus-ring.spec.ts (6)
graph-blank-rows.spec.ts (5)
host-offline.spec.ts (1)
hosts.spec.ts
list-keyboard-git.spec.ts (1)
list-keyboard.spec.ts (3)
mobile-access.spec.ts (1)
module-actions.spec.ts
module-state.spec.ts (3)
modules.spec.ts (1)
network-offline.spec.ts (1)
opened-file-edit.spec.ts
opened-files.spec.ts
operations-db.spec.ts (2)
operations.spec.ts (5)
ops-git-hook.spec.ts
panel-find.spec.ts
panel-resize.spec.ts (1)
prompts-typing.spec.ts (1)
prompts.spec.ts
quit-confirm.spec.ts
resize-handle-color.spec.ts (5)
review-module-state.spec.ts
running-ops-db.spec.ts
running-ops-status.spec.ts (2)
script-headless-reattach.spec.ts
script-reattach.spec.ts
scrollbars.spec.ts
selection-colour.spec.ts (3)
session-restore.spec.ts (2)
shortcut-hints.spec.ts (5)
single-select-toggles.spec.ts (1)
status-agents.spec.ts (1)
stop-work.spec.ts
tabs-scope-db.spec.ts
terminal-file-links.spec.ts (12)
terminal-links.spec.ts (4)
terminal-paste.spec.ts (1)
toast-placement.spec.ts (2)
ui-leftovers-git.spec.ts (2)
ui-leftovers.spec.ts (7)
update-dialog.spec.ts (1)
window-chrome.spec.ts (7)
```

Web-only, listed by the codemod:

```
docker-logs-copy.spec.ts:14: 'docker logs: a live follow keeps the newest 20000 lines and a selection copies exactly'
terminal-paste.spec.ts:10: 'a native paste carrying ESC reaches the pty without it'
ui-leftovers.spec.ts:485: 'right-click on a KeyValue row selects it before the menu shows'
ui-leftovers.spec.ts:649: 'a tooltip layer sits above TextPromptDialog'
window-chrome.spec.ts:157: 'a pushed kira:app:metrics sample renders CPU and memory, with App, Agents and Scripts in the tooltip'
```

## Stream 3

Files, with residue hits in brackets:

```
git-bound-review.spec.ts (1)
git-bound-writes.spec.ts (1)
git-bound.spec.ts (1)
git-credential-relay.spec.ts
git-graph-plane.spec.ts (1)
git-host-azure.spec.ts (1)
git-host-provider.spec.ts (1)
git-panel-hidden.spec.ts (1)
git-panel-tab.spec.ts (1)
git-repo-settings.spec.ts
git-worktree-remove.spec.ts
github-links-browser.spec.ts (1)
repo-commit-detail.spec.ts (2)
repo-commit-meta.spec.ts (4)
repo-config-file.spec.ts
repo-config-form.spec.ts
repo-file-edit.spec.ts (2)
repo-file-gate.spec.ts
repo-file-tree.spec.ts (1)
repo-floating-geometry.spec.ts (2)
repo-graph-badges.spec.ts (5)
repo-graph-branch-order.spec.ts (9)
repo-graph-change-request-badge.spec.ts
repo-graph-change-request-index.spec.ts (3)
repo-graph-columns.spec.ts (15)
repo-graph-failures.spec.ts
repo-graph-keep-state.spec.ts (4)
repo-graph-lifecycle.spec.ts
repo-graph-lines.spec.ts (5)
repo-graph-paging.spec.ts (5)
repo-graph-refresh.spec.ts (3)
repo-graph-rewalk.spec.ts
repo-graph-stream-lanes.spec.ts (4)
repo-graph-toolbar.spec.ts (1)
repo-graph-widths.spec.ts (3)
repo-last-active.spec.ts
repo-order.spec.ts (2)
repo-refs-popover.spec.ts (4)
repo-resize.spec.ts
repo-review-interaction.spec.ts (2)
repo-script-picker.spec.ts (3)
repo-services.spec.ts
repo-workspace.spec.ts (13)
settings-about.spec.ts
settings-agent-notify.spec.ts
settings-agent.spec.ts
settings-capture.spec.ts
settings-cli-tools.spec.ts (2)
settings-file-types.spec.ts
settings-legacy-keys.spec.ts
settings-llm-prompts.spec.ts (1)
settings-ops-merged.spec.ts
```

Web-only, listed by the codemod:

```
repo-floating-geometry.spec.ts:16: 'a tooltip flips above a trigger with no room below'
repo-graph-columns.spec.ts:56: 'the grid has the four columns and no SHA cell, and the date column fits its widest rendering'
repo-graph-stream-lanes.spec.ts:23: 'rows never render without their lanes while later chunks keep streaming in'
repo-graph-toolbar.spec.ts:13: 'graph toolbar dividers are 1x14, centred, transparent'
```

## Stream 4

Files, with residue hits in brackets:

```
studio/api-agent-access.spec.ts
studio/api-collection-skipped.spec.ts
studio/api-config-files.spec.ts
studio/api-copy-url.spec.ts
studio/api-cross-window-sync.spec.ts
studio/api-field-caret.spec.ts (6)
studio/api-lifecycle.spec.ts (3)
studio/api-order.spec.ts (2)
studio/api-request-conflict.spec.ts
studio/api-secret-reveal-isolation.spec.ts
studio/api-tab-close.spec.ts
studio/api-tab-strip-new.spec.ts
studio/api-ui-consistency.spec.ts (36)
studio/api-variables-form.spec.ts
studio/api-variables-matrix.spec.ts (2)
studio/collections.spec.ts (14)
studio/connection-explain-threshold.spec.ts
studio/connection-files.spec.ts
studio/connection-form.spec.ts
studio/connection-lifecycle.spec.ts
studio/connection-mask-review.spec.ts
studio/connection-mcp-access.spec.ts (1)
studio/connection-mcp-expensive.spec.ts
studio/connection-mcp-masked.spec.ts
studio/connection-mcp-tables.spec.ts
studio/connection-mcp-timeout.spec.ts
studio/connection-order.spec.ts (1)
studio/connection-paste-credentials.spec.ts
studio/connection-privacy.spec.ts (1)
studio/connection-throttle.spec.ts
studio/connections.spec.ts (1)
studio/control-sizing.spec.ts (13)
studio/credential-reveal.spec.ts
studio/dbmcp-approval-mode.spec.ts
studio/dbmcp-approval-script.spec.ts
studio/dbmcp-approval.spec.ts (3)
studio/dbmcp-focus.spec.ts
studio/dbmcp-kept-params.spec.ts (1)
studio/dbmcp-preview.spec.ts (14)
studio/dbmcp-review-connection.spec.ts
studio/dbmcp-review-mode.spec.ts
studio/dbmcp-script-long.spec.ts
studio/dbmcp-unreachable.spec.ts
studio/docker-disk.spec.ts
studio/docker-edit.spec.ts
studio/docker-module.spec.ts (4)
studio/docker-restore.spec.ts
studio/environments-resolve.spec.ts
studio/grpc-request-conflict.spec.ts
studio/grpc-request.spec.ts (4)
studio/http-curl.spec.ts (2)
studio/http-dynamic-values.spec.ts
studio/http-history.spec.ts (2)
studio/http-pipes.spec.ts
studio/http-raw.spec.ts (1)
studio/http-request-body.spec.ts (1)
studio/http-request.spec.ts (9)
studio/http-variables.spec.ts
studio/proof-copy-all.spec.ts
studio/proof-grid-lines.spec.ts (5)
studio/proof-image.spec.ts (8)
studio/proof-markdown.spec.ts (18)
studio/proof-stale.spec.ts (1)
studio/proof-task-band.spec.ts (1)
studio/proof-window.spec.ts (14)
studio/s3-object-edit.spec.ts (1)
studio/saved-queries-conflict.spec.ts
studio/saved-queries-sync.spec.ts
studio/secret-reveal.spec.ts
studio/secrets.spec.ts
studio/settings-apply-on-save.spec.ts (2)
studio/settings-cache.spec.ts (1)
studio/sqs-poll-visibility.spec.ts (2)
```

Web-only, listed by the codemod:

```
studio/api-ui-consistency.spec.ts:539: 'a placeholder is muted text, and the elapsed caption is secondary (muted) text, never disabled (D8/D9)'
```

## Stream 5

Files, with residue hits in brackets:

```
studio/budgets.spec.ts (21)
studio/cell-editor.spec.ts (10)
studio/console-copy-all.spec.ts
studio/console-explain.spec.ts (1)
studio/console-format.spec.ts
studio/console-large-result.spec.ts (14)
studio/console-script.spec.ts (2)
studio/console.spec.ts
studio/copy-coverage-docker-automations.spec.ts
studio/copy-wording-docker-automations.spec.ts
studio/data-view-column-search.spec.ts (3)
studio/data-view.spec.ts (10)
studio/datagrip-import.spec.ts (2)
studio/document-edit.spec.ts (1)
studio/document-new-save-double-submit.spec.ts
studio/document-view-readonly.spec.ts (2)
studio/grid-clipboard-bytes.spec.ts (2)
studio/grid-clipboard-roundtrip.spec.ts (1)
studio/grid-commit-in-flight.spec.ts (2)
studio/grid-commit-roundtrip.spec.ts (1)
studio/grid-connection-drop.spec.ts
studio/grid-copy-insert.spec.ts
studio/grid-copy-menu.spec.ts (4)
studio/grid-copy-truncated.spec.ts (4)
studio/grid-filter-by-value.spec.ts
studio/grid-keyboard-edit.spec.ts
studio/grid-lost-ack.spec.ts (1)
studio/grid-staged-close.spec.ts
studio/grid-staged-survive.spec.ts
studio/grid-stale-row.spec.ts
studio/immediate-write-connection-drop.spec.ts
studio/interaction.spec.ts (5)
studio/mask-copy.spec.ts (2)
studio/mask-preview.spec.ts
studio/native-copy.spec.ts
studio/op-id-guard.spec.ts
studio/op-ids.spec.ts
studio/perf.spec.ts (2)
studio/row-coloring.spec.ts (1)
studio/slick-grid-layers.spec.ts (12)
studio/slick-grid.spec.ts (97)
studio/stream-copy.spec.ts (1)
studio/stream-produce.spec.ts
studio/tooltips.spec.ts (7)
studio/view-connection-drop.spec.ts
studio/view-head-band.spec.ts (1)
```

Web-only, listed by the codemod:

```
studio/budgets.spec.ts:245: 'interaction budgets — scroll, cell→editor, cached tab switch, cached tree expand'
studio/console-script.spec.ts:117: 'a typed MySQL DELIMITER script runs as the contract statement list'
studio/data-view.spec.ts:625: 'data view — pagination, count, projection, sort, filter, search, stop, NULLs'
```

## Stream 6

Files, with residue hits in brackets:

```
studio/approvals-confirm.spec.ts
studio/approvals-db-select-review.spec.ts
studio/approvals-db-select.spec.ts
studio/approvals-exec-cli.spec.ts (5)
studio/approvals-exec-input.spec.ts (1)
studio/approvals-exec-kept.spec.ts
studio/approvals-exec-layout.spec.ts (11)
studio/approvals-exec-order.spec.ts (3)
studio/approvals-exec-review.spec.ts
studio/approvals-exec.spec.ts (12)
studio/approvals-exemption.spec.ts
studio/approvals-sections.spec.ts (4)
studio/autocomplete.spec.ts (20)
studio/browse-folder-nav.spec.ts
studio/browse-s3-connection-drop.spec.ts
studio/confirm-focus.spec.ts
studio/consistency-docker-automations.spec.ts (3)
studio/definition.spec.ts (5)
studio/e2e-approvals-sessions.spec.ts
studio/e2e-concurrency.spec.ts
studio/e2e-cross-mcp.spec.ts
studio/e2e-db-params.spec.ts (1)
studio/e2e-db-select-chain.spec.ts
studio/e2e-deny-timeout.spec.ts
studio/e2e-exec-kept.spec.ts
studio/e2e-exec-kube-select.spec.ts (1)
studio/e2e-exec-review-chain.spec.ts
studio/e2e-exec-secret.spec.ts (1)
studio/e2e-exec-vars.spec.ts (1)
studio/e2e-held-writes-db.spec.ts
studio/e2e-held-writes-exec.spec.ts
studio/e2e-kept-delete.spec.ts
studio/e2e-kept-expiry.spec.ts
studio/e2e-mask-echo.spec.ts (1)
studio/e2e-review-request.spec.ts (1)
studio/e2e-select-failures-db.spec.ts
studio/e2e-settings-db.spec.ts
studio/e2e-settings-exec.spec.ts
studio/e2e-user-value.spec.ts
studio/font-roles.spec.ts (7)
studio/kept-variables-user.spec.ts (2)
studio/kept-variables.spec.ts (1)
studio/leaks.spec.ts (3)
studio/list-keyboard-docker.spec.ts
studio/mcp-prepare.spec.ts (1)
studio/mode-switch.spec.ts (2)
studio/module-state.spec.ts (1)
studio/mutations.spec.ts (3)
studio/ops-exec-stop.spec.ts
studio/panel-find.spec.ts
studio/panel-size-per-module.spec.ts
studio/preconnect.spec.ts
studio/readonly-connection.spec.ts
studio/redis-edit.spec.ts
studio/script-order.spec.ts (2)
studio/scroll-trace.spec.ts (6)
studio/smoke.spec.ts
studio/sql-schema.spec.ts (12)
studio/studio-mcp-copy.spec.ts (1)
studio/studio-mcp-settings.spec.ts
studio/tab-filter-state.spec.ts
studio/tab-multi-select.spec.ts (3)
studio/tab-switch-retention.spec.ts (4)
studio/tab-window-move.spec.ts (6)
studio/tabs.spec.ts (7)
studio/terminal-claude-missing.spec.ts
studio/tree.spec.ts (23)
studio/ui-leftovers-docker-automations.spec.ts (5)
studio/workbench.spec.ts (4)
```
