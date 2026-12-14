# v0.3.38

Chapter v0.3.38, branch `chapter/v0.3.38`, tag `v0.3.38`. First phase `P897` (highest phase: `P896`, chapter
v0.3.37 close). Starts from `main` at v0.3.37 (`cd8fed311`).

Owner request 2026-12-14: the orchestrator model does not work for starting a task. A task needs no manual branch
pick: the orchestrator starts without one, and a starting repo may be set so the agent starts there. The Start button is
always on the task; the user never goes through the Sessions menu plus button. The orchestrator is how the user
interacts with a task. Chapter end: last phase, one non-UI full run in parallel with 1 review round, close phase, PR.
Owner 2026-12-14: close the chapter itself when the phase is done, no approval step.

Owner rule 2026-12-11 (standing): after a chapter PR opens, also watch the post-merge workflows. Only a failed
release is fixed, in a new chapter with its own PR. Any other failing workflow goes to
`docs/architecture/known-open-items.md` for the next chapter.
Owner 2026-12-12 (standing): keep it simple; every plan weighs the simpler, more flexible solution first. Every
user-visible change ships on desktop and mobile; each plan names its phone surface and spec or says why none.

| # | Phase | Status |
|---|-------|--------|
| P897: Start without a branch | Owner 2026-12-14: a task with an orchestrator starts with no branch and no worktree selected. Optional starting repo: when set, the orchestrator starts in that repo's directory; otherwise it starts in a neutral directory. Nothing else is required of the user. The Start button sits on the task itself (task panel header, task card, phone `TaskScreen`), always shown while the orchestrator is down, never disabled for want of a worktree and never only inside the Sessions tab plus menu; the Sessions menu stays for extra terminals and agents. Plan inventories the gates in `launchTargets` (`board/taskLaunch.ts`: `noWorktree`, `branch.name !== ''` filter), `useTaskLaunch.startFirst`, `AdeOrchestratorState`, the backend start path and where the orchestrator's working directory comes from today. Tests: flow test and UI spec on a shared contract, phone spec; real `claude` row if the start path changes how the agent is launched. | Done |
| P898: One status indicator | Owner 2026-12-14: the task status badge and the wait chips merge into one indicator (owner sees no difference between them). The `orchestrator down` chip and wait kind go: after P897 a task always has an orchestrator and can only be off, shown by the agent status indicator; that indicator gains an on-but-idle state so on and off differ (today a running idle orchestrator and a stopped one both show the green check). Start from P897 stays reachable whenever the orchestrator is off. Desktop card, panel header and phone parity. Tests: flow and UI spec on shared contracts, phone spec. Runs after P897 (shares `AdeOrchestratorState`, `useAgentStart`, `TaskScreen`). | Done |
| P899: Close the chapter | Per root `CLAUDE.md` "Closing a chapter": mark this row Done and write its Result, append the `<!-- chapter v0.3.38 -->` history block, `git rm -r docs/v0.3.38/`, push, open the PR. Done by one Sonnet implementer, no plan. | Done |

### P897 Result

4 commits. `StartTask` (ade/starttask.go) starts the orchestrator with no branch: the first row with a worktree, else the starting repo's main checkout (the task's first repo row, no stored field), else the task folder; the session is task-level. Start shows on the panel header, the card and the phone `TaskScreen` (`PhoneOrchestratorStart`, route `POST /api/ade/tasks/start`) whenever the orchestrator is not running; `useAgentStart` is shared with the Sessions menu. Flow tests `TestStartTask*`, contract `ade-start-task`, UI spec `ade-v2-task-start`, phone spec `task-start`; real `claude` `TestAdeStartTask` and three ADE session rows pass on Sonnet (0.15 USD). Defaults: about 25 UI specs aim card-head clicks at `HEAD_AIM` because Start sits at the head centre; no flow test for state `down`. Visual baselines with a card or header of an off orchestrator are stale: re-record from the CI artifact.

### P898 Result

5 commits. Orchestrator state is `live | busy | off` (`none` and `down` collapse; `OrchestratorTasks` deleted). One chip per task (`AdeTaskStatus.vue`): the most urgent wait in its tone, else Not merging, else the status text; hover lists every wait; `AdeWaitChips` and the `orchestrator down` wait are gone, `request queued` (state off with queued requests) replaces them. `AdeOrchestratorState` became `AdeOrchestratorStart` (Start only). The agent indicator gains `idle` (open dot): running but idle differs from finished (every agent off). Flow (adeflow, mobileflow, appflow), 121 ui, 81 phone and 1045 unit tests pass. Defaults: phone row `request queued` not asserted (no known Plan-row path in the contract board). Stale visual baselines (re-record from the CI artifact): `ade-plan-branches`, `ade-plan-days`, `ade-task-tint`, `ade-links`, `links-redesign`, `colour-band`, `ade-sessions-menu`, possibly `ade-repos`, `ade-review-uncommitted`, `phone.shot.ts`, `startTask.shot.ts`.

### P899 Result

Close by hand. Review: 2 Opus rounds, all fixed (round 1: 3 important, 4 nit; round 2: 2 important, 2 nit). Round 1 important: Docker-host take over of a branchless orchestrator, Start refused beside spawned agents, phone Start left a pending launch when no window. Round 2 important: Start did not focus the task-level terminal, status button accessible name hid the wait. The owner skipped the chapter's local non-UI full run; PR CI covers it. Stale visual baselines to re-record from the CI artifact are listed in the P897 and P898 Results. Defaults decided without the owner: starting repo is the task's first repo row with no stored field, `none` and `down` collapse to `off`, agent indicator gains `idle`, `request queued` wait replaces `orchestrator down`, `Waiting for the orchestrator` chip removed.
