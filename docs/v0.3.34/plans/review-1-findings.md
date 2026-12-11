# v0.3.34 code review round 1 findings

Base: `ec2594919` (chapter start). Reviewed tip: `401145c10` (`docs: P875 done`). Scope: full
`git diff ec2594919..401145c10` (447 files), P865 to P875. Reviewer reports only; no fix applied.

Ordered by severity. Each finding verified against the tree at the tip.

## R1-01 (high) Adopted script runs lose their sealed mask at startup; second adopt stores secrets unmasked

- Dimension: (1) security, (2) correctness.
- Where: `apps/kira-space/internal/appwire/appwire.go:574-576`, `internal/scriptruns/runner.go:157-175`,
  `internal/secrets/runmask.go:35-47`.
- What: `Build` calls `runs.StartAdopted()` and then
  `runs.PruneMasks(append(runs.AdoptedIDs(), …))`. `StartAdopted` ends with `s.adopting = nil`, so
  `AdoptedIDs()` returns an empty list there. `PruneMasks` then drops the `run-mask` rows of every
  script run this start just adopted. The in-memory masker in each `adoptedRun` still works, so the
  first adopt looks right. The ADE half does this correctly: `adoptedRuns.setupSeen` outlives
  `takeSetups` for exactly this read.
- Failure: a headless or smart script holding a secret param or environment secret runs long. User
  quits with Keep running (or an update restarts the app). Next start adopts it and prunes its mask.
  User quits with Keep running again while the run still runs; `followHeadless`/`followSmart` detach
  again. Next start: `adoptable` calls `secrets.OpenMask`, which finds no rows, returns
  `NewMasker()` with no values and no error, so `hidden` stays false. Every later output line goes to
  `script_run_logs`, the run view and the mobile run feed with the secret in clear text.
- Fix: capture the adopted ids before `StartAdopted` (or keep a `seen` list in `scriptruns` as the ADE
  board does) and pass that to `PruneMasks`. Extend `termflow/headless_update_test.go` (or the smart
  variant) to two quit-and-adopt cycles and assert the secret stays masked in stored log lines.

## R1-02 (low) Runner script session orphaned when its reattach or attach fails

- Dimension: (3) resources, (2) correctness.
- Where: `apps/kira-space/internal/appwire/scriptrunner.go:28-33`,
  `apps/kira-space/internal/agentrunner/host.go:390` (reattach `open` error),
  `apps/kira-space/internal/agentrunner/host.go:436-445` (`ScriptBackend`).
- What: `reattachScripts` skips a run on any `ReattachScript` error other than `ErrGone` with a log
  line only. It neither stops the runner child nor deletes the `runner_sessions` row. `Recover` then
  ends the row as a restart, and later starts never list it again (`ListRunningTerminal` reads
  running rows only). `ScriptBackend` has the same gap: when `cl.Start` succeeded but `h.open` fails,
  it returns the error and leaves the started child and its row in place.
- Failure: a terminal script runs a dev server (`npm run dev`). After a Keep-running quit the
  attach fails (link error, older daemon refusing the repaint attach). The run shows as ended by
  restart, but the server keeps its port on the runner with no UI to stop it, until the daemon is
  killed by hand.
- Fix: on a non-`ErrGone` reattach error, stop the session through the runner (as `DropRun` does for
  pipe runs) and delete its row. In `ScriptBackend`, stop the started session and delete the row when
  `open` fails.

## R1-03 (low) Link capture refuses a long host title; New task stores it unchecked

- Dimension: (2) correctness, (1) maintainability.
- Where: `apps/kira-space/internal/ade/board_writes.go:657-690` (`CaptureTask`),
  `apps/kira-space/internal/ade/board_writes.go:124-150` (`newTaskLink`),
  `apps/kira-space/internal/bridge/adetask.go` `CaptureTask` (name check removed).
- What: `CaptureTask` takes the title from the host (`in.taskTitle()`) and then refuses it past
  `taskNameMaxBytes` (500) with `nameTooLong`. The user typed only a link, so the refusal names a
  title they never wrote. `buildNewTask` takes the same host title through `newTaskLink` with no
  length check at all, so the same link makes a task through New task but fails through capture or
  the phone. `taskNameMaxBytes` also duplicates `adeMaxNameBytes` (bridge) with a second constant.
- Failure: capture `https://github.com/o/r/issues/1` whose title is 256 CJK characters (768 bytes).
  Hotkey popup and phone capture fail with "name too long"; New task with the same link succeeds and
  stores a 768-byte title.
- Fix: one shared limit; trim a host-derived title to it at a rune boundary in `resolveIntake`
  (or `taskTitle`), and apply the same check to a caller-typed title in both paths.

## R1-04 (low) Script launches wait up to 15 s on a wedged runner

- Dimension: (3) performance.
- Where: `apps/kira-space/internal/agentrunner/host.go:180-195` (`ScriptMCPPort`, `LocalUp`),
  `host.go:436` (`ScriptBackend` `Start`), callers `internal/scriptruns/runner.go:58-63`,
  `apps/kira-space/internal/ade/scriptsteps.go:32`, `apps/kira-space/internal/ade/setupruns.go:36`.
- What: P872/P875 put a runner RPC with `rpcTimeout` (15 s) in front of every headless and smart
  script start, every terminal script open, every ADE script step and every prepare script. Before
  the chapter none of these depended on the runner. Nothing remembers a failed probe, so each launch
  pays the full timeout again.
- Failure: the local daemon hangs (socket accepts, never answers). Every scheduled script, ADE script
  step and worktree prepare stalls 15 s before falling back in process, and a terminal script window
  opens blank for 15 s; a board with several steps queued stalls once per step.
- Fix: probe with a short budget (1 to 2 s) for these fallbacks, or cache a failed probe briefly
  (for example 30 s) so later launches go straight to the in-process path.

## R1-05 (low) P865 left dead code and stale architecture docs

- Dimension: (1) maintainability; repo rule "legacy and dead code goes in the same phase", docs
  upkeep.
- Where: `apps/kira-space/frontend/mobile/state/usePhoneBoard.ts:81,225` (`PlanCard.tuiSessions`,
  written, never read: no reader in `frontend`, `tests` or `packages`);
  `docs/architecture/ui.md:152` (names `RunsStatusItem`, deleted this chapter);
  `docs/architecture/ade-board.md:146` (names `PlanTaskCard.vue`, deleted by P869).
- What: the P865 Result itself parks `tuiSessions` "for a later dead-code pass", which the rule does
  not allow. The two doc lines describe components that no longer exist.
- Fix: delete the field and its fill; rewrite both doc lines for the current components
  (`RunningOpsStatusItem` alone; the phone step-move notes field in its new screen component).

## Dimensions with nothing further

- Credential rule G5: no token, key or auth-header reads added under `githost/`, `issuetracker/`,
  `internal/docker` or `internal/harness/claude`. `gh auth status` output is parsed for host lines
  only.
- Mobile write `POST /api/ade/tasks/status`: behind the route table's CSRF, device cookie, `permWrite`,
  rate limit, idempotency and audit; strict JSON decode; the writer builds a status-only patch through
  `adeUserCtx`. Step-move notes need the agent input pair. Nothing found.
- Hook token: per-terminal HMAC with constant-time compare; nothing found.
- Exec file pins (`VerifyFiles`) and rooted redirect writes: nothing found.
- Migration 0129: additive `ADD COLUMN` with a constant default satisfying its CHECK; schema
  testdata and `kiraschema` regenerated. Safe.
- Log replay dedupe and seq cursors: runner cursor dedupes records; `resumeLogSink` continues stored
  seqs; repaint feeds only records at or below the stored seq and never moves the cursor. Nothing
  found.
- Timeouts from `started_at` (`remaining`, `adoptedSetupTimeout`, `adoptedTimeout`): nothing found.
- Quit and Stop-all ordering: `BeginQuit(stopAll)` before `ShutdownBound`; Stop all closes script runs
  before `StopRunners`; keep mode detaches through `AgentFleet.Close`. Nothing found.
- Colour pick and restore (`liveColorCounts`, `pickColorSlot`, `RestoreTask`): nothing found.
- Repo rules: patch bump, so no minor-bump legacy drop applies; e2e split present for P869 to P875
  (flow test plus UI or phone spec on a shared contract); lint baselines only lowered
  (`skips.json`, `dedup/baseline.json`); 50 added or changed Vue files are all a single
  `<script setup lang="ts">` with no `<style>` block; new server state uses TanStack Query; new
  dependency `@leeoniya/ufuzzy` is MIT.
- Repaint buffer: bounded by the runner journal retention (8 MiB); no unbounded growth found.

## Count

- critical: 0
- high: 1 (R1-01)
- medium: 0
- low: 4 (R1-02, R1-03, R1-04, R1-05)
