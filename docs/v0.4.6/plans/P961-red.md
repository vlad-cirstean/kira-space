# P961 red batch (H2)

State: open. Base for these numbers: whole GPUI suite with pending tests included, 783 passed, 1,733 failed, every failure listed
in `scripts/checks/baselines/gpui-pending.json`. All 335 pending files appear in a P962 slice.

## Short of P961 done criteria

1. Look compare: only grid and console have a harness (613 values, 0 differ). Gallery, editor, diff, terminal, graph, board,
   settings, approvals and the light theme were not compared.
2. Speed: only the grid was measured. The graph and terminal spike harnesses are deleted.
3. `requests-P961.md`: lines from streams C and O carry a `[served]` mark or a phase; other lines without one are P962 input.

Pending keys in P961 spec lists: 216 stay, each with one owner below (156 in streams A, B, D, E, F; 60 in C).

## Stream C: reason and owner

| Keys | Owner and cause | Files |
|---|---|---|
| 10 | P962 O1 agent usage status item | agent-usage 10 |
| 3 | P962 E1 task panel resize handle | panel-resize 3 |
| 2 | P962 E1 task panel | module-state 1, status-agents 1 |
| 12 | P962 F3 automations panel, its module and panel width | module-actions 2, module-state 3, modules 2, panel-find 1, panel-resize 1, shortcut-hints 1, studio/panel-size-per-module 2 |
| 2 | P962 F4 script runs and run view | studio/tab-window-move 1, studio/terminal-claude-missing 1 |
| 2 | P962 F2 Docker module; spec also needs `page.route` | studio/module-state 1, studio/panel-find 1 |
| 16 | P962 D1, D3, D5 HTTP, gRPC, variables | module-actions 3, shortcut-hints 2, studio/mode-switch 2, studio/module-state 2, studio/panel-find 1, studio/tab-multi-select 2, studio/tab-switch-retention 1, studio/tab-window-move 3 |
| 1 | P962 A4 browse view | studio/tab-switch-retention 1 |
| 2 | P962 C1 connection edit and file dialogs | shortcut-hints 1, studio/confirm-focus 1 |
| 1 | P962 B5 review view | panel-find 1 |
| 4 | P962 B2/O4 opened-files window content | module-actions 1, studio/tab-window-move 1, terminal-file-links 2 |
| 2 | P964 look: web fills the resize band grey on hover and drag; GPUI paints the library's grey pill over the marked hairline | resize-handle-color 2 |
| 3 | P965: probes web scrollbar CSS; rewrite or drop with the web app | scrollbars 3 |

## Streams A, B, D, E, F: reason and owner

Each key ran with `KIRA_UI_PENDING=include`; reason is its first failing
step, read against the P961 and P962 slice lists. 166 keys ran (E had 109, F 15). Two were P961 gaps and pass now: window reset at
window start (`git-graph-plane`), capture box centring (`ade-v2-shell`). 156 stay:

| Keys | Owner and cause | Files |
|---|---|---|
| 4 | P962 A1 cell editor | console 1, grid-commit-in-flight 1, grid-connection-drop 1, interaction 1 |
| 6 | P962 A2/A3 document views and console document results | autocomplete 4, console 1, console-copy-all 1 |
| 3 | P962 A4-A6 browse, stream, definition | tab-filter-state 3 |
| 8 | P962 B1 commit detail | git-host-provider 1, repo-graph-badges 1, repo-graph-columns 4, repo-graph-keep-state 1, repo-graph-rewalk 1 |
| 5 | P962 B2 repository file tab | repo-graph-keep-state 4, repo-graph-lifecycle 1 |
| 5 | P962 C1 connection edit dialog, filters, credentials | connection-lifecycle 3, tree 2 |
| 1 | P962 D requests | tab-filter-state 1 |
| 1 | P962 E1 task panel | git-host-provider 1 |
| 42 | P962 E1 task panel: header, tabs, rows, links | ade-ids 1, ade-v2-card-icons 1, ade-v2-found-links 4, ade-v2-last-said 7, ade-v2-last-said-layout 1, ade-v2-link-categories 5, ade-v2-links-strip 13, ade-v2-main-branches 5, ade-v2-pr-glyph 2, ade-v2-row-actions 1, ade-v2-task-row 2 |
| 3 | P962 E2 sessions | agent-claim 3 |
| 35 | P962 E2 sessions, terminals, launch, setup | ade-terminal-lazy 1, ade-tui-takeover 2, ade-v2-op-kinds 1, ade-v2-required-services 1, ade-v2-session-status 3, ade-v2-sessions 14, ade-v2-sessions-menu 12, ade-v2-setup-reattach 1 |
| 17 | P962 E3 branches, worktrees | ade-v2-agent-multi-worktree 2, ade-v2-many-branches 2, ade-v2-merged 6, ade-v2-multi-worktree 1, ade-v2-worktree-ops 1, ade-v2-worktree-remove 5 |
| 3 | P962 E4 board rows that open the panel | ade-v2-board-coalesce 1, ade-v2-plan 2 |
| 1 | P962 E4 repositories, agents, workflows tabs | ade-v2-shell-bar 1 |
| 4 | P962 E4 task.create approval | approvals-payload 2, prompts-typing 2 |
| 1 | P962 F3/O1 automations module | settings-agent-notify 1 |
| 6 | P962 G3 base, rebase, force push | ade-v2-base-rebase 3, ade-v2-force-push 1, ade-v2-passive-base 2 |
| 5 | P962 A1, A2, A4, A5: cell editor, document views, browse, stream | console-large-result 5 |
| 4 | P962 B: spec reads the web grid's DOM and layout worker; rewrite on GPUI graph marks | graph-blank-rows 4 |
| 2 | P962 E1: spec reads DOM child structure and the task panel's width | ade-v2-task-row 2 |

Notes on rows that also differ from the web, to check with the owning slice:

- `ade-v2-card-icons` (E1): the plan row's `ade-task-branch-menu` is not built. The card head's add button is faded, not removed as
  on the web, and keyboard focus does not reveal it. Same reveal rule as the row cluster.
- `ade-v2-task-row` line 2 (E1): the plan takes the whole width because no task panel sits beside it.
