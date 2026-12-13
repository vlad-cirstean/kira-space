# v0.3.37 review round 1

Base: `9ac31ca4e` (v0.3.36 merge on main) to `70b3d675e` (chapter tip): phases P893, P894, P895. Also the
unreviewed v0.3.36 round-3 fix commits inside the base: `c69fbfaae` (diffed against `32b18196f`) and `3a5196559`.

Discovery: `codegraph_explore` (worktree projectPath; index lags the worktree, so changed symbols were confirmed with
Grep/Read), `docs/architecture/primitives.md`, `scripts/dedup/families.ts`. `go test ./internal/llmprompts/
./apps/kira-space/internal/ade/` passes.

2 important, 4 nit.

## Important

### I1. Finish rule tells step sessions a status they are refused

- `internal/llmprompts/registry.go:297` (`space.rule.finish`): "call state step.finish once with status done, failed or
  skipped."
- `internal/agentmcp/state.go:541-543` refuses `failed` from any non-orchestrator session: `In a session status is
  "done" or "skipped"; an orchestrator may also use "failed".` (`docs/architecture/ade.md`: "`step.finish` allows
  `failed` only for the orchestrator").
- The rule reaches step sessions: `ade.stop.gate` is answered only to named step sessions, and it ends with this rule;
  `space.compact.reminder` gives it to every session.
- Failure: a spawned step agent whose work failed follows the gate text, calls `step.finish {status: failed}`, gets a
  refusal and retries, the same wasted-call pattern the trial flagged for F1.
- Fix: word the rule for both roles, e.g. "status done, or skipped with a reason; failed: orchestrator only", or keep
  the rule at `done or skipped` and let the orchestrator's own `step.finish` action line name `failed`. Update goldens,
  `ade-stop-gate` contract, `rules_test.go` phrase, budget (no line raised).

### I2. A prompt budget line was raised

- `internal/llmprompts/testdata/budget.tsv:140`: `headless.tool.state.action.step.decide` 108 to 111 (commit
  `a4a72af4f`).
- Owner standing rule and plan P894's own rule: "never raise an existing `budget.tsv` line"; the total falling (18852 to
  18328) does not excuse one line.
- Failure: the ratchet loses its meaning; the next phase cites this as precedent.
- Fix: shorten `HeadlessStateStepDecide` (`registry.go:469`) to 108 runes or fewer, e.g. drop "a step" in "(accepts a
  step off its playbook)", and set the line back to its measured value at or under 108.

## Nit

### N1. Playbooks hint: start and compaction pick the orchestrator differently

- Start: `apps/kira-space/internal/ade/launches.go:457` passes `orchestrator = tc.task.ParentID == ""` into
  `filesVarsFor`, so `detailsprompt.go:35` adds `Playbooks` only on a top-level task.
- Compaction: `apps/kira-space/internal/ade/stopgate.go:26` uses `orchestratorSession(*rec)` (TUI, no name), which also
  matches a child task's orchestrator.
- Failure: a child task's orchestrator (role orchestrator, may call `workflow.pick`) never learns the playbooks folder at
  start, yet gets it after its first compaction.
- Fix: one predicate for both. Either pass the playbooks flag separately from `sessionTools`' create_task flag at start,
  or gate compaction on the same top-level test.

### N2. Unit test duplicates the flow test

- `apps/kira-space/internal/ade/timeline_test.go:393` `TestFormatSubstepsClosedParent` asserts what flow
  `adeflow/timeline_test.go:260` `TestSubsteps` (contract `Substeps#timeline`, `stepsText`) already asserts: unticked
  substeps take the parent's done mark, partial/failed keep theirs, counts follow. Plan P893 A4 said to update the
  existing `TestFormatSubsteps`, not add a test.
- Testing rules: "Torn between two similar tests: delete one."
- Fix: delete `TestFormatSubstepsClosedParent`; if the failed-substep case matters, add one `docs:failed` substep to the
  flow scenario.

### N3. Stale doc: links mount with Details

- `docs/architecture/task-files.md:97`: "Details links: ..." and "Details mounts on a task's first visit and stays
  mounted (hidden) ... with its disk and artifacts queries paused while hidden". Links now sit on the Main tab, which is
  `v-if` mounted (no hidden mount, no pause); only the archived panel shows them on Activity.
- Fix: say links render at the end of the Main tab (Activity, read-only, for an archived task) and the keep-mounted rule
  applies to the Activity tab.

### N4. Stale doc: archived Details links

- `docs/architecture/ade.md:58`: "so the archived task's Details links show it". The tab is Activity.
- Fix: "Activity links".

## Clean dimensions

- Round-3 fixes (`c69fbfaae`): `checkSingleOrchestrator` in `takeOverLocked` and `superviseCrash` holds (crashed row is
  stopped before the check; pending intents count). Mail on `pendingIntent.MailIDs` marks delivered at Compose, restores
  on Abort, stays queued on an expired intent; `forgetLocked` clears `mailed`. `openRequest` before the no-op base write
  is correct. No finding.
- P894 sync reminder: once per stop holds through `Tracker.Answer` `gated`; `undecided` counts only delivered forwards;
  `statusAt`/`currentAt` reset correctly on finish. No loop, one `timelineOf` read.
- Performance: `EventsOf` batches child step lookups in one query ordered as `Events`; `currentStepKinds` covers every
  kind that moves `current` in `deriveTimeline`. Orchestrator stops add one timeline read and one task read; fine in the
  2 s hook.
- Duplication: `WithTaskClock` mirrors `WithMobileClock`; Show all uses `usePersistedState` and shadcn `Toggle`;
  `ActivityProps` removes a duplicated props block; spinner reuses theme `Spinner`. No parallel mechanism found.
- Comments carry no phase/plan/finding ids; all commits are Conventional Commits.
- Delivery: `adeTaskReviewAgent`/`ReviewAgent*` gone; Show all key and toggle present; phone Activity section present;
  `TestOrchestratorRestartCapSinceStart` uses `WithTaskClock`; `Try "build".` covered in `TestAgentSpawn`.
