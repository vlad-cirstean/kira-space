# v0.3.34

Chapter v0.3.34, branch `chapter/v0.3.34`, tag `v0.3.34`. First phase `P865` (highest phase: `P864`,
chapter v0.3.33 close). Starts from `main` at v0.3.33 (`ec2594919`).

Owner request 2026-12-09: spend spare tokens on four larger improvements, in this order after the first phase:
cross-layer security review, flake and robustness campaign, performance work, mobile redesign. The
architecture and duplication pass was dropped.

Order and batching (owner 2026-12-09): P865 runs alone and first (removal other phases build on). P866 to P868
run as one batch of three streams (Stream A, B, C), each its own worktree off the chapter head, one Opus plan
each, with a per-stream file-ownership table and confirmed absence of ordering dependency; shared files
(registries, i18n catalogs, route tables) listed in additive hunks. Where the plan cannot confirm independence,
the phases run sequentially. P869 runs after the batch, on top of everything landed. Owner 2026-12-10 added P870 to P874 after P869 (link intake, branch picker and input fields, runner survives an update, task colours and recurrence, status bar widgets). P870 to P874 run in table order, each alone.

Chapter end: after the last phase, the standard non-UI full run with fixes, 2 code review rounds (one Opus
reviewer each over the whole chapter diff, Sonnet fixer after each), the close phase by hand, then the PR.
Owner rule carried from v0.3.33: the PR is opened only after the v0.3.33 PR has merged (it has), and this
chapter rebases onto `main` before its PR.

| # | Phase | Status |
|---|-------|--------|
| P865: Remove the running-agents view from ADE and mobile | Owner 2026-12-09: the view listing all running agents (status bar item and list: `AdeAgentsStatusItem`, `AdeAgentsStatusList`, `AdeAgentsStatusRow` under `ade/v2/status`, caller `workbench/StatusBar.vue`) is useless. Remove it from the ADE module and from the mobile app. The plan traces every consumer first (frontend, bridge, mobile client, backend feed, i18n keys, tests, specs, contract files) and deletes backend code only when nothing else uses it. Legacy and dead code goes in the same phase. | Done |
| P866: Cross-layer security review, then fixes | Stream A. Review frontend, bridge, backend, runner, MCP, file access, secrets and mobile surface for security defects; findings in `plans/P866-findings.md` committed before one Sonnet fixer works them. | Planned |
| P867: Flake and robustness campaign | Stream B. Find and fix flaky tests (repeat runs under load for Go flow, UI and unit tests), races, timeouts and unbounded waits; harden error paths. Root-cause only, never skip or quarantine. | Planned |
| P868: Performance work | Stream C. Profile and fix hot paths (frontend render and scroll, bridge round trips, backend queries, startup, large lists and trees). Measure only where a real question is at stake. | Planned |
| P869: Mobile app redesign | Owner 2026-12-09: complete redesign, intuitive and closer to the real app. Current app is too restricted: viewing tasks, their status and so on is limited, and tasks are not even in board order. Cover task lists in the real order with full status, task detail, and the actions the owner can reasonably do from a phone. The plan inventories the current mobile surface and the bridge it uses, then designs the redesign. | Planned |
| P870: Link intake: global hotkey and manual add accept GitHub links, focused at once | Owner 2026-12-10: the global hotkey that takes a link does not work with a GitHub (`gh`) link. When its window appears the input must be focused so a key press types at once. Adding a task manually from the UI with the same link fails the same way and must work. The plan traces both entry points to one shared link-resolution path (GitHub issue and PR links, plus the existing trackers), fixes it once and adds the backend flow test and UI spec on one contract file. | Planned |
| P871: Branch picker and input fields: fast, readable, unified | Owner 2026-12-10: the branch listing in add-branch is slow and hard to read and use. Re-engineer it to be fast and efficient, and unify it with the other input fields (link input, task add, others the plan finds) so all behave the same: focus on open, keyboard flow, filtering, loading and empty states. The plan inventories every such input first and settles on one shared primitive built on shadcn-vue, VueUse and TanStack Query, with one measured latency number for the listing before and after. | Planned |
| P872: Runner survives an app update: terminals and running scripts | Owner 2026-12-10: after an app update the runner kept the agents running but every terminal was broken and had to be restarted by hand, and a running script was closed. The plan reproduces the update path (runner version handshake, reattach of terminals and script runs, protocol and state compatibility across versions) in a flow test, finds the root cause and fixes it so terminals reattach and running scripts keep running across an update. | Planned |
| P873: Task colours distinct, and recurring tasks verified | Owner 2026-12-10: task colours are not different enough (the reds look almost the same). Rework the palette so every colour is clearly distinguishable in light and dark themes, checked with a measured perceptual distance. Also verify that the repeat and no-repeat behaviour of recurring tasks works as intended; the plan states the intended semantics from the code and docs, tests each case and fixes what deviates. | Planned |
| P874: Status bar widgets: clearer and less verbose | Owner 2026-12-10: the status bar widgets are hard to read and understand at a glance. Make them more intuitive and less verbose: shorter labels, clear icons and states, consistent layout. The plan inventories each widget and its states first. P865 already removed the agents item. Visual baselines are re-recorded. | Planned |

### P865 Result

Plan `plans/P865.md`. Desktop: status-bar agents item (`AdeAgentsStatusItem`, `AdeAgentsStatusList`, `AdeAgentsStatusRow`) removed. Mobile: Agents section of the Activity tab removed (`ActivityAgentRow`, `agentsSummary`); the Activity tab dot now signals only "a script run needs you" (new label, no pulse). The session feed (`AdeTaskService.Sessions`, agent-sessions store, bridge, mobile routes) stays: Needs, All sessions, Plan and session tabs use it. Deleted with the view: `tests/ui/status-agents.spec.ts`, `TestRunningSessionsList` and contract `ade-sessions-running`, two agents baselines, `space.statusBar` i18n subtree; `status-bar-visual-linux.png` re-recorded (Inter font present locally); `lint:dup` baseline lowered. Row-meta i18n key moved to `mobile.plan.sessionMeta.label`. Side effect: the Activity tab no longer shows the board-load error alert (it still shows on Need you and Plan). Ran: typecheck, lint, knip, `lint:dup`, `lint:dead:go`, `lint:go`, targeted adeflow Go tests, UI specs (21), visual status-bar, mobile specs (15), screenshot `phone activity`. Noted for a later dead-code pass: `PlanCard.tuiSessions` in `useAgentsModel.ts`.
