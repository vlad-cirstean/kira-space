# P961 red batch (H2)

State: open. Base for these numbers: whole GPUI suite with pending tests included, 783 passed, 1,733 failed, every failure listed
in `scripts/checks/baselines/gpui-pending.json`. All 335 pending files appear in a P962 slice.

## Short of P961 done criteria

1. 259 pending keys sit in P961 stream spec lists (A 7, B 16, C 99, D 19, E 108, F 10).
   No complete per-key wave 2 reason is recorded. Causes below.
2. Look compare: only grid and console have a harness (613 values, 0 differ). Gallery, editor, diff, terminal, graph, board,
   settings, approvals and the light theme were not compared.
3. Speed: only the grid was measured. The graph and terminal spike harnesses are deleted.
4. `requests-P961.md` still has lines with no `[served]` mark. Triage each: served, or copied to `requests-P962.md`.
5. `bun run test:unit`: 4 failures in `packages/theme/src/format.spec.ts`. `format-cases.json` was generated with macOS ICU;
   Linux ICU punctuates differently (`Oct 11, 2026 at 4:29 AM` against `Oct 11, 2026, 4:29 AM`). Rust passes on the same file.
   Needs a decision on what the shared cases pin. PR CI will be red until then.

## Pending keys in P961 spec lists, by first error

First error only; cause not confirmed by reading each spec. Likely wave 2: task panel (`ade-main-tab`, `ade-panel-tab-*`),
commit detail (`detail-region`). Harness: `webPage`, `toHaveClass`, `data-state`, `page.route`. Likely P961 gaps: `tab-strip-new`
(no GPUI new-tab button), agent usage, shortcut hints.

| Keys | Streams | First error | Files |
|---|---|---|---|
| 54 | E | `Error: locator([data-testid="ade-main-tab"]): did not become visible` | ade-v2-links-strip 13, ade-v2-merged 6, ade-v2-link-categories 5, ade-v2-main-branches 5, ade-v2-worktree-remove 5, ade-v2-base-rebase 3, ade-v2-found-links 3, ade-v2-agent-multi-worktree 2, ade-v2-many-branches 2, ade-v2-passive-base 2, ade-v2-pr-glyph 2, ade-terminal-lazy 1, ade-v2-board-coalesce 1, ade-v2-multi-worktree 1, ade-v2-op-kinds 1, ade-v2-required-services 1, ade-v2-worktree-ops 1 |
| 31 | EF | `Error: locator([data-testid="ade-panel-tab-sessions"]): no element` | ade-v2-sessions 12, ade-v2-sessions-menu 11, ade-v2-session-status 3, agent-claim 3, ade-v2-last-said-layout 1, ade-v2-last-said 1 |
| 21 | BCDEF | `Error: webPage: this page has no browser behind it` | studio/console-large-result 9, graph-blank-rows 4, scrollbars 3, approvals-first-frame 2, stop-work 1, agent-usage 1, quit-confirm 1 |
| 20 | C | `Error: locator([data-testid="tab-strip-new"]): no element` | terminal-file-links 10, terminal-links 5, studio/tab-window-move 3, module-state 1, studio/tab-multi-select 1 |
| 5 | C | `Error: locator([data-slot="tooltip-content"] >> {"kind":"filter","filter":{"has":[{"kind":"css","selector":"[d` | shortcut-hints 5 |
| 5 | C | `Error: locator([data-testid="agent-usage-window"]): expect(locator).toHaveText failed` | agent-usage 5 |
| 5 | D | `Error: locator([data-testid="detail-region"]): expect(locator).toBeVisible failed` | repo-graph-columns 4, repo-graph-keep-state 1 |
| 5 | D | `Error: locator([data-testid="repo-file-editor"]): expect(locator).toBeVisible failed` | repo-graph-keep-state 4, repo-graph-lifecycle 1 |
| 4 | CEF | `Error: expect(received).toHaveLength(expected)` | prompts-typing 2, ade-tui-takeover 1, module-actions 1 |
| 4 | C | `Error: no mark has the attribute "data-state"` | studio/mode-switch 2, studio/tabs 1, window-chrome 1 |
| 4 | C | `Error: toHaveClass has no meaning on GPUI marks: a mark has no classes; assert a data-* value, or tag the test` | module-state 2, panel-find 1, studio/module-state 1 |
| 4 | C | `HostFailure: not built: opened-files-window` | terminal-file-links 2, module-actions 1, studio/tab-window-move 1 |
| 3 | E | `Error: expect(received).toBeLessThanOrEqual(expected)` | ade-v2-task-row 2, ade-v2-shell 1 |
| 3 | E | `Error: locator([data-testid="ade-card"] >> {"kind":"nth","index":0} >> [data-testid="ade-card-head"] >> {"kind` | ade-v2-task-row 3 |
| 3 | E | `Error: locator([data-testid="ade-main-session"][data-session-id="tk01"] >> [data-testid="ade-main-last-said"])` | ade-v2-last-said 3 |
| 3 | C | `Error: locator([data-testid="ade-panel-resize-handle"]): expect(locator).toBeVisible failed` | panel-resize 3 |
| 3 | C | `Error: locator([data-testid="agent-usage-text"]): expect(locator).toHaveText failed` | agent-usage 3 |
| 3 | AC | `Error: locator([data-testid="api-start"]): expect(locator).toBeVisible failed` | shortcut-hints 1, studio/mode-switch 1, studio/tab-filter-state 1 |
| 3 | C | `Error: locator([data-testid="automations-panel"]): expect(locator).toBeVisible failed` | module-actions 2, modules 1 |
| 3 | B | `Error: locator([data-testid="document-view"]): expect(locator).toBeVisible failed` | studio/autocomplete 3 |
| 2 | CD | `Error: expect(received).toBe(expected) // Object.is equality` | studio/mode-switch 1, git-graph-plane 1 |
| 2 | F | `Error: locator([data-testid="approval-item-task.create:00000000-0000-4000-8000-000000000004"] >> [data-testid=` | approvals-payload 2 |
| 2 | C | `Error: locator([data-testid="new-connection-dialog"] >> [data-dialog-dismiss]): expect(locator).toBeFocused fa` | shortcut-hints 2 |
| 2 | C | `Error: locator([data-testid="new-request"]): no element` | shortcut-hints 1, studio/tab-multi-select 1 |
| 2 | C | `Error: locator([data-testid="toggle-search"]): expect(locator).toBeVisible failed` | studio/module-state 1, studio/panel-find 1 |
| 2 | C | `Error: locator([data-testid="tree-search"]): expect(locator).toBeVisible failed` | panel-find 1, studio/panel-find 1 |
| 2 | C | `TypeError: page.route is not a function` | studio/module-state 1, studio/panel-find 1 |
| 1 | C | `Error: expect(received).toBeCloseTo(): the polled function threw` | panel-resize 1 |
| 1 | E | `Error: expect(received).toBeGreaterThanOrEqual(expected)` | ade-v2-shell-bar 1 |
| 1 | C | `Error: expect(received).toEqual(expected) // deep equality` | studio/tab-multi-select 1 |
| 1 | C | `Error: locator([data-slot="resizable-handle"] >> {"kind":"nth","index":0}): workbench-shell-split-side interce` | resize-handle-color 1 |
| 1 | C | `Error: locator([data-testid="ade-add-popover"]): expect(locator).toBeVisible failed` | module-actions 1 |
| 1 | E | `Error: locator([data-testid="ade-branch-row"][data-branch-id="b_cart"] >> [data-testid="ade-task-branch-menu"]` | ade-v2-row-actions 1 |
| 1 | D | `Error: locator([data-testid="ade-links-row"][data-origin="host"] [data-testid="ade-links-row-primary"]): expec` | git-host-provider 1 |
| 1 | E | `Error: locator([data-testid="ade-main-session"]): expect(locator).toHaveCount failed` | ade-v2-last-said 1 |
| 1 | E | `Error: locator([data-testid="ade-main-session"][data-session-id="b1c2"] >> [data-testid="ade-main-last-said"])` | ade-v2-last-said 1 |
| 1 | E | `Error: locator([data-testid="ade-main-session"][data-session-id="tk01"] >> {"kind":"role","role":"button","opt` | ade-v2-last-said 1 |
| 1 | C | `Error: locator([data-testid="ade-panel"]): expect(locator).toBeVisible failed` | status-agents 1 |
| 1 | E | `Error: locator([data-testid="ade-panel-tab-activity"]): no element` | ade-v2-found-links 1 |
| 1 | E | `Error: locator([data-testid="ade-session-tab-m111"]): expect(locator).toHaveAttribute failed` | ade-v2-sessions 1 |
| 1 | E | `Error: locator([data-testid="ade-sessions-menu-popover"]): expect(locator).toBeVisible failed` | ade-v2-sessions-menu 1 |
| 1 | E | `Error: locator([data-testid="ade-sessions-tab"]): expect(locator).toBeVisible failed` | ade-v2-plan 1 |
| 1 | C | `Error: locator([data-testid="ade-tab-repos"]): no element` | module-state 1 |
| 1 | E | `Error: locator([data-testid="ade-task"][data-task-id="T_auth"] [data-testid="ade-card-head"] >> [data-testid="` | ade-v2-card-icons 1 |
| 1 | E | `Error: locator([data-testid="ade-task-branch"][data-branch-id="b_deps"]): no element` | ade-v2-force-push 1 |
| 1 | E | `Error: locator([data-testid="ade-task-branch"][data-branch-id="b_pushapi"]): expect(locator).toBeVisible faile` | ade-v2-plan 1 |
| 1 | E | `Error: locator([data-testid="ade-tui-pane"]): expect(locator).toBeVisible failed` | ade-tui-takeover 1 |
| 1 | E | `Error: locator([data-testid="ade-worktree-setup"]): expect(locator).toBeVisible failed` | ade-v2-setup-reattach 1 |
| 1 | C | `Error: locator([data-testid="automations-add"]): no element` | shortcut-hints 1 |
| 1 | C | `Error: locator([data-testid="automations-start"]): expect(locator).toBeVisible failed` | modules 1 |
| 1 | F | `Error: locator([data-testid="automations-start-new"]): no element` | settings-agent-notify 1 |
| 1 | C | `Error: locator([data-testid="browse-view"]): expect(locator).toBeVisible failed` | studio/tab-switch-retention 1 |
| 1 | A | `Error: locator([data-testid="browse-view"]): expect(locator).toHaveAttribute failed` | studio/tab-filter-state 1 |
| 1 | B | `Error: locator([data-testid="cell-editor"]): expect(locator).toBeVisible failed` | studio/console 1 |
| 1 | A | `Error: locator([data-testid="cell-editor-panel"]): did not become visible` | studio/grid-commit-in-flight 1 |
| 1 | A | `Error: locator([data-testid="cell-editor-panel"]): expect(locator).toBeVisible failed` | studio/interaction 1 |
| 1 | A | `Error: locator([data-testid="cell-editor-panel"]): expect(locator).toContainText failed` | studio/grid-connection-drop 1 |
| 1 | D | `Error: locator([data-testid="commit-meta"]): expect(locator).toContainText failed` | repo-graph-rewalk 1 |
| 1 | C | `Error: locator([data-testid="connection-password-reveal"]): no element` | studio/confirm-focus 1 |
| 1 | B | `Error: locator([data-testid="console-view"] >> [data-testid="console-result-doc-row"]): expect(locator).toHave` | studio/console-copy-all 1 |
| 1 | B | `Error: locator([data-testid="console-view"] >> [data-testid="console-result-grid"] >> [data-testid="console-re` | studio/console 1 |
| 1 | C | `Error: locator([data-testid="console-view"] >> {"kind":"role","role":"textbox","options":{}}): no element` | studio/tab-switch-retention 1 |
| 1 | A | `Error: locator([data-testid="definition-view"]): expect(locator).toBeVisible failed` | studio/tab-filter-state 1 |
| 1 | D | `Error: locator([data-testid="detail-region"]): expect(locator).toHaveCount failed` | repo-graph-badges 1 |
| 1 | B | `Error: locator([data-testid="document-row"] >> {"kind":"nth","index":0}): expect(locator).toBeVisible failed` | studio/autocomplete 1 |
| 1 | C | `Error: locator([data-testid="git-panel-tab-review"]): no element` | panel-find 1 |
| 1 | C | `Error: locator([data-testid="grpc-request-view"]): expect(locator).toBeVisible failed` | studio/tab-switch-retention 1 |
| 1 | C | `Error: locator([data-testid="http-request-view"]): expect(locator).toBeVisible failed` | module-actions 1 |
| 1 | D | `Error: locator([data-testid="meta-subject"]): expect(locator).toBeVisible failed` | git-host-provider 1 |
| 1 | C | `Error: locator([data-testid="new-connection-dialog"]): expect(locator).toBeVisible failed` | module-actions 1 |
| 1 | C | `Error: locator([data-testid="new-request-start"]): no element` | studio/tab-window-move 1 |
| 1 | C | `Error: locator([data-testid="project-panel"]): no element` | studio/panel-size-per-module 1 |
| 1 | E | `Error: locator([data-testid="repo-terminal-host"] >> {"kind":"role","role":"textbox","options":{}}): expect(lo` | ade-v2-sessions 1 |
| 1 | C | `Error: locator([data-testid="script-run-view"]): expect(locator).toBeVisible failed` | studio/tab-window-move 1 |
| 1 | C | `Error: locator([data-testid="script-smart-1"] [data-testid="script-play"]): no element` | studio/terminal-claude-missing 1 |
| 1 | C | `Error: locator([data-testid="status-bar-left"] [data-testid="agent-usage-status"]): expect(locator).toBeVisibl` | agent-usage 1 |
| 1 | A | `Error: locator([data-testid="stream-poll"]): no element` | studio/tab-filter-state 1 |
| 1 | C | `Error: locator([data-testid="tab"]): expect(locator).toHaveCount failed` | studio/tab-window-move 1 |
| 1 | C | `Error: locator([data-testid="tab"][data-tab-id="h1"]): expect(locator).toBeVisible failed` | studio/tab-window-move 1 |
| 1 | C | `Error: locator([data-testid="terminal-rows"]): expect(locator).toBeVisible failed` | module-actions 1 |
| 1 | C | `Error: locator([data-testid="toolbar-search"]): expect(locator).toHaveAttribute failed` | studio/panel-find 1 |
| 1 | C | `Error: locator([data-testid="tree-search"]): expect(locator).toBeFocused failed` | panel-find 1 |
| 1 | C | `Error: locator([data-testid="variables-matrix"]): expect(locator).toBeVisible failed` | module-actions 1 |
| 1 | C | `Error: locator([role="separator"][aria-label="Resize operations panel"]): workbench-shell-split-bottom interce` | resize-handle-color 1 |
| 1 | C | `Error: no mark has the attribute "type"` | git-credential-relay 1 |
| 1 | C | `Error: selector ".workbench-shell [data-slot=\"resizable-handle\"]": a class or id has no meaning on GPUI mark` | studio/panel-size-per-module 1 |

## Streams A, B, D, E, F: reason and owner

Supersedes the A, B, D, E, F counts and rows above. Each key ran with `KIRA_UI_PENDING=include`; reason is its first failing
step, read against the P961 and P962 slice lists. 166 keys ran (E had 109, F 15). Two were P961 gaps and pass now: window reset at
window start (`git-graph-plane`), capture box centring (`ade-v2-shell`). 164 stay:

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
| 16 | harness: page code | approvals-first-frame 2, console-large-result 9, graph-blank-rows 4, stop-work 1 |
| 3 | harness: scroll overflow | ade-v2-task-row 3 |

Notes on rows that also differ from the web, to check with the owning slice:

- `ade-v2-card-icons` (E1): the plan row's `ade-task-branch-menu` is not built. The card head's add button is faded, not removed as
  on the web, and keyboard focus does not reveal it. Same reveal rule as the row cluster.
- `ade-v2-task-row` line 2 (E1): the plan takes the whole width because no task panel sits beside it.
