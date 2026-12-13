# v0.3.37 review round 2

Base: `9ac31ca4e` (v0.3.36 merge on main, same base as round 1) to `038b61406` (chapter tip). Covers P893, P894, P895,
the round-1 fix commits `f3d0ac537..a97d10c0b` and the full-run fixes (`ffa6f76b7`, `280108025`, `abde56fc8`).

Discovery: `codegraph_explore` (worktree projectPath; the index is the main checkout's, so changed symbols were
confirmed with Grep/Read in the worktree), `docs/architecture/primitives.md`, `scripts/dedup/families.ts`. Finding I1
was reproduced with a throwaway flow test (deleted, not committed).

1 important, 3 nit.

## Important

### I1. Sync reminder never clears after a step is finished twice

- `apps/kira-space/internal/ade/timeline.go:111-129` (`timelineView.undecided`) lists every delivered step-session
  finish that no decision names by `FinishOf`.
- `apps/kira-space/internal/ade/timelineactions.go:158-160` (`DecideStep`) binds a decision only to `latestFinish`, the
  newest step-session finish of that step. An older delivered finish can never get a decision.
- A step session may finish its step again at any time (`FinishStep`, `finishName`: no check that the step is open),
  and each finish is forwarded once (`forwardFinish`).
- Failure: agent `ship` finishes, the forward is delivered; the orchestrator answers with `message.send` or a plain
  `step.goto` instead of `step.decide sendBack` (or the user types into the agent's TUI); the agent finishes again,
  forwarded and delivered. The orchestrator calls `step.decide accept`. Every later orchestrator stop (every other
  one, per `Tracker.Answer`) still gets "Step ship finished: state step.decide."; each further `step.decide` appends
  another accept `step.finish` event bound to the second finish and clears nothing. Reproduced: two delivered
  finishes, three `DecideStep(accept)` calls, `OnStop(orch)` returns the decide reminder after each. Contradicts
  `docs/architecture/ade.md:216` "each clears with one state call" and costs an agent turn per reminded stop for the
  rest of the task.
- Fix: make `undecided` match what `step.decide` can answer: per step, consider only the newest step-session finish
  (same rule as `latestFinish`), and list it when delivered and not decided. Extend `TestSyncReminder`
  (`adeflow/stopgate_test.go`) with a second delivered finish before the decision; the `Sync#decide` contract text
  stays.

## Nit

### N1. `filesVarsFor` takes a flag its one caller always sets

- `apps/kira-space/internal/ade/launches.go:457` passes `filesVarsFor(tc, "", "", true)`; it is the only caller of
  `filesVarsFor`/`filesVars` (`detailsprompt.go:13,21`). After the round-1 fix the `orchestrator` parameter is a
  constant, and the doc comment (`detailsprompt.go:10-12`) still describes a run passing its branch id, which no
  caller does.
- Failure: a reader looks for the non-orchestrator path that no longer exists; the next caller guesses the flag.
- Fix: drop the `orchestrator` parameter (set `Playbooks` unconditionally, keep `sessionTools(tc.task.ParentID == "")`)
  and trim the comment to what the start message uses.

### N2. `closeUnticked` repeats `railList`'s closed count

- `apps/kira-space/internal/ade/timeline.go:383-388` recounts `Closed` with the same loop as `railList`
  (`timeline.go:363-368`): done or skipped children.
- Failure: a third closed state (or a rule change) must be edited in two places; one missed copy makes the rail count
  and the `Substeps: x/y` line disagree.
- Fix: one `closedCount(steps []adewire.TimelineStep) int` helper used by both.

### N3. Stale links location in a doc and a wire comment

- `docs/architecture/task-files.md:98`: "the strip sits last on the Main tab in `AdeTaskPanel.vue`"; it is mounted in
  `panel/AdeMainTab.vue` (`AdeTaskPanel.vue` mounts only the archived copy, via `AdeActivityTab.vue`).
- `apps/kira-space/frontend/src/ade/v2/wire.ts:340`: "The Details section the link files under"; the Go side
  (`linkclassify.go:79`) was reworded to "link strip sections".
- Fix: name `AdeMainTab.vue`; reword the wire comment to "link strip section".

## Clean dimensions

- P894 otherwise: `statusAt`/`currentAt` move only on enter/goto/finish/divergence; sendBack moves `currentAt` as
  intended; done task is never reminded (`GetTask` `DoneAt`; an accept of the last step marks the task done, so no
  reminder follows it); child-task orchestrators (unnamed TUI) get the reminder like a top-level one; a restart keeps
  the timeline, so the reminder follows the new record; queued (undelivered) forwards never count.
- `EventsOf`: one query, ordered `TaskID, At, rowid` like `Events`; `currentStepKinds` covers every kind that sets or
  clears `current` in `deriveTimeline` (`steps.set` and `workflow.pick` never touch it).
- `railList`: `closeUnticked` only runs under a done or skipped parent; failed and partial substeps keep their mark;
  substeps are never current (`railList(n.steps, "", ...)`), so no current mark is overwritten.
- P895: panel tab values live in memory only (`adePanelTabs.ts`), so no persisted `details` value needs migrating;
  every task-tab setter uses `main`/`activity`/`sessions` (typed); the branch panel's own `details` tab is untouched;
  the archived panel maps `main` to `activity` and shows read-only links there; Show all uses `usePersistedState`
  and shadcn `Toggle`, filters only synthesized branch events (no server record kind is a branch addition), and the
  phone never listed branch events, so parity holds. Phone `TaskScreen` groups notes and timeline under Activity.
- `WithTaskClock` mirrors `WithMobileClock`; `appwire.Options.TaskNow` nil falls back to `time.Now` (`board.go:253`).
- Performance: the orchestrator stop adds one `timelineOf` and one `GetTask` read; fine inside the 2 s hook.
- Duplication: no parallel mechanism found beyond N2; `ActivityProps` removes the duplicated props block; spinner
  reuses theme `Spinner`.
- Prompt budget: no `budget.tsv` line is above its `9ac31ca4e` value (every changed line falls; new lines
  `space.rule.stopAgain`, `ade.stop.sync`, `space.rule.playbooks`). Dup baseline only falls.
- Comments carry no phase, plan or finding ids; every commit is a Conventional Commit.
- Tests: `TestCurrentStepFromKindSubset` guards the kind subset against the full fold (kept); flow and UI halves share
  `ade-stop-gate`, `git-review-refresh` and `tests/support/taskLayout.ts`.
