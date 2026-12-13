# v0.3.36 code review, round 3

Base `134d6114f` (v0.3.35 on `main`). Reviewed tip `fdc737cc6` (`chapter/v0.3.36`). Scope: full diff
`134d6114f..fdc737cc6`; round-2 fix commits (`a1cae5570..c22f1700c`) first, then the rest again.

Dimensions: (1) architecture, structure, security; (2) functional correctness; (3) performance;
(4) duplication.

## Round-2 fixes checked

- I1 one orchestrator per task (`0b74dbe05`, `b95048c3b`): holds for Start and Start ad hoc.
  `checkSingleOrchestrator` runs under the task lock before `launchGate`; stopped orchestrators and
  pending intents older than `launchGuardWindow` do not block, so restart after a crash, a stopped
  orchestrator and stale intents are fine; archived tasks never reach it (`tc.branch` refuses).
  Board gate disables Start on every branch while the state is live or busy. Gap: Take over and
  restore bypass it, I1 below.
- I2 duplicate Kira request (`a1cae5570`): holds for the posting path. Residual on the no-op path,
  I2 below.
- N1 `finishName`: fixed; unnamed non-orchestrator callers still default to the current step via
  `ownStep`.
- N2 restart budget: Take over of an orchestrator record resets; `startBranch` resets only after
  `prepareWithGrant` succeeds. Cap math: window gives up on the 4th crash in 30 minutes, total on
  the 7th since the last user start; both counted before the give-up check. Correct.
- N3 CHECK: 0133 and 0135 edited in place. All seven migrations are new this chapter, so no release
  carries the old text. `sqlitex.Migrate` tracks a version number only (no checksum), so a dev DB
  already past 0135 keeps the wider CHECK and runs; no reader depends on the narrower one.
  `migrate_p571_test` now migrates to 134 with the new CHECK and still inserts valid kinds.
- N4 clone site: `cloneNameOf` requires `root/NAME/.git`; `GIT_CEILING_DIRECTORIES` set to the
  resolved clone root in `runLoose` (only reached for clone sites, so the root is never empty).
  Fixed.
- N5, N6: fixed as claimed.

## Important

### I1. Take over and restore start a second orchestrator

- Where: `apps/kira-space/internal/ade/launches.go:143-180` (`takeOverLocked`, only
  `ensureNotOpen` at `:145`), `:121` (`TakeOver`), `apps/kira-space/internal/ade/restore.go:183`
  (`reopenSession`); `checkSingleOrchestrator` (`launches.go:515`) is called from `startBranch` only.
- Defect: a supervised restart launches a fresh record, so the crashed orchestrator's record stays
  in the sessions list as a stopped, takeable row. `ensureNotOpen` compares only the record's own
  state and its `AgentSessionID`. Nothing checks for another unnamed TUI of the task.
- Failure: orchestrator A crashes; Kira restarts it as record B on the same branch. The user picks
  Take over on A in the sessions list. A resumes next to B: two orchestrators on one branch, both
  with `agent.spawn`, `step.decide` and the orchestrator mailbox; mail goes to whichever idles first.
  Same after a user Start following a give-up, then Take over of any older orchestrator row.
- Fix: in `takeOverLocked`, when `orchestratorSession(*rec)`, call `checkSingleOrchestrator` (the
  record itself is stopped, so it never matches itself). Give `superviseCrash` the same helper
  instead of its own `ListRunning` loop (`supervise.go:105`), so a pending user Start also counts.
  Flow test: after a supervised restart, Take over of the crashed record is refused.
- Dimension: 2.

### I2. A no-op base change still rewrites the base under a queued change-base

- Where: `apps/kira-space/internal/ade/ask.go:51-57`; `openRequest` runs only after it (`:59`).
- Defect: the no-op branch calls `storeRebaseBase(p, true)` (base set, `base_pending_from` cleared)
  without checking for an undelivered request of the branch.
- Failure: base `main`, orchestrator busy. The user asks Change base onto `dev`: queued, Kira stores
  `dev` pending from `main`. The user changes their mind and picks `main`: the branch already sits
  on `main`, so the plan is a no-op; Kira stores `main` and answers NoOp. The queued "change the
  base onto dev" is still delivered at the turn end and the orchestrator rebases onto `dev` while
  Kira's row says `main`.
- Fix: run `openRequest` before the no-op branch and refuse the same way; or, when a no-op lands on
  an undelivered change-base, delete that queued message in the same lock. Flow test in
  `kirarequest_test.go`: queued change-base, then a no-op change back, leaves no undelivered
  request with a stale target (or is refused).
- Dimension: 2.

### I3. Mail is marked delivered at Prepare; a launch that never starts loses it

- Where: `apps/kira-space/internal/ade/launches.go:406-418` (`withWaitingMail`, then
  `markMailDelivered` right after `tr.Prepare`).
- Defect: an orchestrator launch folds the undelivered orchestrator mail into its first message and
  stamps `delivered_at` before the terminal opens. If the launch never composes, the messages are
  gone: `Tracker.Abort` (supervised restart whose window open fails, `supervise.go:131-133`) and
  `expirePending` (terminal never mounted within `PendingTTL`) do not put them back.
- Failure: orchestrator down; the user sends review comments (`ForwardReviewComments` posts the
  request and deletes the comments from the review store) and a step agent's finish is forwarded.
  The user clicks Start; the window fails to mount the terminal. Both messages show delivered, the
  board's waiting count drops to 0, the next Start's first message carries none of them, and the
  review comments exist nowhere else.
- Fix: carry the mail ids on `pendingIntent` and mark them delivered in `Compose` once the record
  launches (`recordLaunch` succeeded); an aborted or expired intent leaves them queued.
- Dimension: 2.

## Nit

### N1. `OrchestratorInfo.Restarts` has no reader and its doc is wrong

- Where: `apps/kira-space/internal/ade/timeline.go:521`,
  `apps/kira-space/internal/bridge/adewire/wire.go` (`OrchestratorInfo.Restarts`),
  `apps/kira-space/frontend/src/ade/v2/wire.ts:299-300`.
- Defect: no component or mobile view reads `restarts`; only flow and UI test fixtures do. The TS
  doc says "at most 3", but `bumpRestarts` records the crash that triggers the give-up, so it
  reads 4.
- Fix: drop the field (and `restartCount`'s board call) or render it; if kept, fix the doc.
- Dimension: 1.

## Clean

- Performance (3): no new defect. The single-orchestrator check reuses the one `ListRunningTUI`
  query; `cloneNameOf` adds one `Exists` per clone-site call.
- Duplication (4): no new copy found. `checkSingleOrchestrator` reuses `runningTUI` and
  `hasPending`; I1's fix extends it rather than adding a second check. Feature-level search found
  no parallel launch, mailbox or restart mechanism.
- Frontend: `launchTargets` change is a pure function with its UI spec; no Options API, no scoped
  style; the gate reads the board card through the existing TanStack Query path.
- Security (1): clone-site ceiling and `.git` check close round 2's walk-up; no new grant widening
  in the diff.
