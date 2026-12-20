# v0.4.4

Chapter v0.4.4 (patch), branch `chapter/v0.4.4`, tag `v0.4.4`. First phase `P941` (highest phase: `P940`, chapter
v0.4.3 close). Starts from `main` at v0.4.3 (`b62576ac6`).

Owner requests 2026-12-20:
- Kira enforces almost nothing now; task kinds are presentation and context for the agent. Keep `parked` ("Not merging",
  rename it to what it does: no git tracking) and `review`. Both are chosen by the owner from the task right-click menu;
  the task details panel loses the "Not merging" switch. A task made from someone else's branch is classified review
  automatically. Review stays a label plus agent context (the agent knows it is someone else's work and changes need the
  owner's approval); otherwise it behaves like a normal task: estimate, shelves, notes, the orchestrator can start on it.
  Branch-kind safety stays: a foreign branch is never rebased, force-pushed or auto-followed. Drop `agent.reviewTaskWrites`
  if the plan finds it moot.
- A review (or any) task may need a worktree to execute code. Add an agent action to request worktree preparation
  (create the worktree, run the repo prepare script), with the owner's approval where it runs repo code. The task
  `state.yaml` states plainly whether each worktree is prepared, so the agent knows what to do before executing code.
  Plan decides whether every repo of the task gets its own worktree consistently, unless that is less efficient for
  the agent; owner prefers simple and consistent.
- The review window shows no agent tab today. Bring the agent tab back in the review window by transferring the
  orchestrator: the live terminal moves from the main Sessions tab to the review window (main tab shows the existing
  "Show" placeholder), and moves back when the review window closes.
- Chapter end: one code review round, no non-UI full run unless the owner asks, then close.

Streams, review and close follow `docs/WORKING_AGREEMENT.md`. Chapter end: last implementation phase, review round 1,
close phase, PR. Owner rule 2026-12-11 (standing): after a chapter PR opens, also watch the post-merge workflows. Only a
failed release is fixed, in a new chapter with its own PR. Any other failing workflow goes to
`docs/architecture/known-open-items.md` for the next chapter.
Owner 2026-12-12 (standing): keep it simple; every plan weighs the simpler, more flexible solution first. Every
user-visible change ships on desktop and mobile; each plan names its phone surface and spec or says why none.
Owner 2026-12-17 (standing): continue without stopping to ask; report defaults at the end.

| # | Phase | Status |
|---|-------|--------|
| P941 Part 1: Task kinds as presentation | Kinds as presentation (see plan `plans/P941.md` Part 1): Kinds: `parked` renamed in UI to its real meaning (no git tracking), set only from the task right-click menu (remove the `ade-task-parked` switch in `AdeMainTab.vue`; phone stays read-only); review chosen from the menu too and auto-classified for someone else's branch (`resolveKind`, `attachExistingBranch`). Review behaves like a normal task where safe (estimate, shelves, schedule, notes, panel forward, orchestrator start on a review task via `StartTask`) while keeping branch-kind safety (no rebase, force-push or auto-follow of a foreign branch) and "Make task". Agent context: the agent instructions and `state.yaml` say the task is review or no-tracking and that changes to someone else's work need the owner's approval. Drop `agent.reviewTaskWrites` and `spaceWritable` conversion if moot. | Done |
| P941 Part 2: Worktree prepare | Worktree prepare (see plan `plans/P941.md` Part 2, after Part 1): new agent `state` action (for example `worktree.prepare`) reusing `ensureWorktree`, `startSetup`, `prepareAttached`, `launchGate`; detached worktree for a review branch; owner approval where it runs repo code; `state.yaml` shows prepared or not per worktree; plan decides per-repo consistency. Desktop and phone; flow test and UI spec per `CLAUDE.md` Tests. | Planned |
| P942: Agent tab in the review window | The review window (`AdeReviewWindow.vue`, `OpenReviewWindow`) mounts the branch's agent pane and transfers the live orchestrator terminal there with `Registry.Reown` (the tab-move seam), main Sessions tab shows the "Show" placeholder while away, the terminal moves back on window close (record both window keys, for example in `ade_review_windows`), no duplicate live view; remove the vestigial `purpose === 'review'` frontend paths if unused. Plan covers a stopped orchestrator and archive. Desktop; phone has no review window (plan says so). Flow test and UI spec per `CLAUDE.md` Tests. | Planned |
| P943: Many branches on a task | A task can collect many branches and worktrees (agent temp ones included). Hide rows over a limit (5) behind "N more" on the Plan card and the panel Main tab (and the phone detail), order by what matters, and hide temp agent branches by default. Plan decides the cheapest marker (research: one `pinned` column on `ade_task_branches`, auto-adopted agent rows start unpinned, the owner's own adds pinned; a row with a PR, dirty files, an open session or running setup is always shown; owner pin/unpin from the branch menu; `position` or drag only if needed). Known facts: removing a worktree or branch does not delete a row unless folder gone and branch deleted or merged, then it is archived and its PR link stays (`reconcile.go`, `gonerow.go`, `DetachBranch`); links (`ade_artifacts`, link strip `BOX_MAX`) are separate and never touched. Desktop and phone; flow test and UI spec per `CLAUDE.md` Tests. | Planned |
| P944: Status cell shows the current step | Drop the typed task status (`status.set` text, `AdeStatusEdit` status field, `task.status`, `statusBy`, `AdeStatusMax`, `space.ade.status` strings, the agent's `status.set` text and its instructions, desktop and phone chips) and show in the status cell the step the agent is on now (from `steps.set`, `step.enter`, `step.goto`, `step.finish`; read-only: steps are the agent's internal state and never user-editable, no edit popover for steps). The computed wait chips (`AdeTaskStatus.vue`, `statusChips`, needsYou waits) and the cell become one field, current step text limited to 20 characters. The user can still edit "waiting on" (`waitingOn`, 40 characters): it keeps its own edit and moves into the cell's tooltip and the details Main tab as plain text next to the step; plan decides where it shows and whether the agent keeps `waitingOn` through `state`. Plan names the migration (drop or keep status events and columns; the timeline keeps old `status.set` events as history), what a task with no steps shows, and the single-field layout (current step plus wait chips, owner reading: one cell, step first, then chips). Desktop and phone; flow test and UI spec per `CLAUDE.md` Tests. | Planned |
| P945: Close the chapter | Per root `CLAUDE.md` "Closing a chapter": mark this row Done and write its Result, append the `<!-- chapter v0.4.4 -->` history block, `git rm -r docs/v0.4.4/`, push, open the PR. Done by one Sonnet implementer, no plan. | Planned |

## Results

### P941 Part 1: Task kinds as presentation (Done)

Kind is a label set from the task right-click menu (Kind radio: Task, Review, No git tracking); the Details switch is gone and phone stays read-only. `UpdateTask` moves between any two kinds (`ErrTaskKind` for another value); branch kinds follow the plan's D2 table, and a foreign branch stays review on a parked task. A review task behaves like a task (estimate, rename, notes, shelves, plan day, start, child tasks, Bash worktrees); `foreignRow` still refuses renaming or replacing a foreign branch, and branch-kind safety (no rebase, force-push or follow of a review branch) is unchanged. Hosts still refuse review tasks. Dropped `agent.reviewTaskWrites` (migration 0149), `spaceWritable`, `model.IsWorkKind`, review auto-placement and the review shelf and timeline skips. Agents get `ade.kindNote` in the start message and compaction reminder and `state.yaml` `task.note`; `headless.space.instructions` points at it. Flows `TestParkedForeignStaysReview`, `TestTaskKindMoves`, `TestReviewTaskLikeTask` (incl. `task.note`); UI `ade-v2-task-kinds` and phone `task-kinds` specs. Deviations: `wails3` missing, so ignored bindings were hand-edited; review-only contracts and tests removed (`ade-review-task-write`, review-unattached, timeline `kind.change`); budget lines for `ade.kindNote` and `headless.space.instructions` raised in `budget.tsv`; `lint:dup` baseline lowered. Real `claude` ADE row passed (auth probe `ok`).

