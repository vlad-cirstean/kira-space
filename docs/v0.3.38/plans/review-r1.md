# v0.3.38 code review, round 1

Base commit `cd8fed311` (v0.3.37, chapter start). Reviewed `cd8fed311..0e97d181f`: P897 (`StartTask`,
Start on header, card, phone) and P898 (one status chip, orchestrator `off`, agent indicator `idle`).
Discovery via `codegraph_explore` (index is the main checkout; every hit confirmed with Read in this
worktree), raw diffs via `rtk bypass git diff`.

Checked with no finding: task lock and `startBranchLocked` split (no behaviour change for
`StartBranch`/`StartAdHoc`), second-start refusal (`checkSingleOrchestrator` before the row loop and
again in `startBranchLocked`), mailbox delivery (`withWaitingMail` runs for the branchless launch:
`Name == ""`, no `Resume`), supervised crash restart (`superviseCrash` uses `rec.Cwd` directly),
every reader of orchestrator state (Go: `applyOrchestrator` only; frontend: `orchestratorStartable`,
`needsYou.taskItems`, `useTaskLaunch.targets`; no `'none'`/`'down'` left), removed i18n keys
(`common.moreCount`, `space.ade.orchestrator.down.*`, `space.ade.orchestrator.waiting.*`: no
reference left), phone route permission (`permAgentInput`, same as take-over), `idle` precedence in
`taskSessionsOf`. Per-card `useAgentStart` costs one idle `useMutation` observer and two store
lookups per card: negligible, no finding. Removed `OrchestratorTasks` query is one less query per
board build.

## F1 (important): Take over, Restart and restore of a Docker-host task's branchless orchestrator fail

- File: `apps/kira-space/internal/ade/launches.go:333-336` (`takeOverCwd`), reached from
  `apps/kira-space/internal/ade/starttask.go:80`.
- Defect: `StartTask` on a host task with no worktree records `rec.Cwd = Hosts.TaskRoot(taskID)`, a
  path inside the container (`/kira/work/tasks/<id>`, `hostplace/place.go:31,188`), with
  `BranchID ""`. `takeOverCwd` stats `rec.Cwd` on the local disk; it is absent there, and with no
  branch `gatePath` is `""`, so it answers `"/kira/work/tasks/<id> no longer exists"`. Branch
  sessions of host tasks escape this only because `launchGate` supplies `gatePath`.
- Failure scenario: user starts a host task's orchestrator (no branch yet), later presses Restart in
  the Sessions tab: `RestartSession` runs `closeTUILocked` (orchestrator stopped), then
  `takeOverLocked` fails, so the orchestrator is gone and Restart reports an error. Take over of the
  stopped row and Restore after an app restart fail the same way. `TestHostStartTaskNoBranch` does
  not catch it: the flow harness host work root is a local temp dir.
- Fix: in `takeOverCwd`, for a host task (`hostOfTask != ""`) skip the local stat of a task-level
  row (or recompute it as `startCwd` does: `filesDir`, after `hostStore` makes it exist), and resume
  by conversation id as the branch host path does. Add a flow assertion that Take over of a
  branchless host orchestrator succeeds, with the stat done against a path not on the local disk.

## F2 (important): Start refuses while a spawned agent runs on the first worktree row

- File: `apps/kira-space/internal/ade/starttask.go:36-45`, rule at
  `apps/kira-space/internal/ade/launches.go:495-502`.
- Defect: `StartTask` takes the first row with a worktree and hands it to `startBranchLocked`, whose
  per-branch rule refuses when any running TUI record has that `BranchID`. Spawned agents
  (`spawn.go:103`, `agentTarget` places them on a row's worktree with no per-branch check) keep
  running after the orchestrator stops, so the orchestrator's own row is often occupied by a named
  agent.
- Failure scenario: single-repo task, orchestrator on `feat/x` spawned `impl` on the same worktree.
  The orchestrator crashes past `maxOrchestratorRestarts` (Kira asks the user) or the user closes
  it. State is `off`, Start shows on the card, header and phone; every press answers "a session is
  already open on feat/x" until `impl` ends. Supervised restart (`superviseCrash`) relaunches in the
  same worktree without that rule, so only the user's Start is blocked. P897's ask is that Start
  works whenever the orchestrator is off.
- Fix: in `StartTask`, start the orchestrator in an occupied worktree anyway (the refused case is a
  second orchestrator, already covered by `checkSingleOrchestrator`), for example by giving
  `startBranchLocked` an option to skip the open-session and pending checks for named records only.
  Alternative: skip an occupied row and fall through to the next row, then to the main checkout.
  Flow test: spawn a named agent on the row, stop the orchestrator, `StartTask` succeeds.

## F3 (important): phone Start with no desktop window blocks the next Start for two minutes

- File: `apps/kira-space/internal/bridge/mobilewrite.go:66-72`.
- Defect: `MobileWriter.StartTask` calls `Svc.StartTask` (which runs `tr.Prepare` and leaves a
  pending intent with `Name ""`) before `WindowLaunches.Open` finds out there is no window. The
  launch is never aborted, so the pending intent stays for `defaultPendingTTL` (2 minutes,
  `tracker.go:30`) and its op-log entry stays open.
- Failure scenario: desktop app runs with every window closed. The user taps Start on the phone,
  gets the no-window error, opens a desktop window and presses Start (or taps Start again). For up to
  2 minutes `checkSingleOrchestrator` refuses with "the orchestrator is already running; open it",
  while the board still shows `off` and Start. `LaunchAgent` avoids this by checking for a window
  before it prepares (`spawn.go:48-51`). The phone TakeOver path shares the defect (pre-existing).
- Fix: check `w.Launches.Window()` before `Svc.StartTask` and answer the same no-window error
  without preparing; or `Tracker.Abort(launch.TerminalID)` when `Open` fails before the window acked.
  Extend `TestPhoneStartTask` with a no-window then window retry.

## F4 (nit): mobile doc still names states `none` and `down`

- File: `docs/architecture/mobile.md:64`.
- Defect: "shows for a work task whose orchestrator is `none` or `down`"; P898 replaced both with
  `off`.
- Failure scenario: a reader looks for the removed states in `wire.ts` and finds none.
- Fix: "whose orchestrator is `off`".

## F5 (nit): review tasks are not refused by `StartTask` on the backend

- File: `apps/kira-space/internal/ade/starttask.go` (no kind check), frontend-only rule at
  `apps/kira-space/frontend/src/ade/v2/board/taskLaunch.ts:62-63`.
- Defect: "never startable for a review task" lives only in `orchestratorStartable`. The bridge
  method and `POST /api/ade/tasks/start` start an orchestrator (with spawn tools) on a review task.
- Failure scenario: the phone holds a board loaded before a task was converted to a review task
  (`board_writes.go:529`); the user taps Start and an orchestrator starts in another owner's PR
  worktree.
- Fix: `if tc.task.Kind == model.AdeTaskKindReview { return invalid(...) }` after `loadTaskCtx`, as
  `spaceWritable` does for agent tools; one flow assertion.

## F6 (nit): `Request queued` on a review task points at a Start that is never offered

- File: `apps/kira-space/frontend/src/ade/v2/board/needsYou.ts:150-157`.
- Defect: review branches accept `ForwardReviewComments` (`review.go:144`, send bar shown
  unconditionally in `AdeReviewWindow.vue:68`), so a review task can hold queued Kira requests with
  state `off`. The chip then says "A Kira request waits until you start the orchestrator", while
  `orchestratorStartable` hides Start for review tasks.
- Failure scenario: user sends review comments on a review task with no agent running; its card
  shows a warn `Request queued` chip whose tooltip asks for a Start that is not there.
- Fix: limit the wait to startable tasks (`orchestratorStartable(task) && waiting > 0`), or word the
  review-task case differently.

## F7 (nit): `worktreeIn` duplicates `worktreeOf`

- File: `apps/kira-space/internal/ade/starttask.go:58-67`, twin at
  `apps/kira-space/internal/ade/setup.go:306-314`.
- Defect: same host branch and attached lookup, differing only in the cache source.
- Failure scenario: a later change to how a row's worktree resolves (host or local) lands in one
  copy only, and `StartTask` picks a different row than spawn and setup do.
- Fix: make `worktreeOf` call `worktreeIn(ctx, b.newAttachCache(), sb)` (or give `worktreeOf` an
  optional cache) so one body remains.
