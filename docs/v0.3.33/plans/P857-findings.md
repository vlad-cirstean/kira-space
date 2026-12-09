# P857 findings: ADE git, rebase and delivery

Base: `176c47ebc7332a448554db265142b020cae42407` (HEAD before this commit). Reviewer: Opus. Report only.

Counts: 1 important, 8 moderate, 5 nit. No handoff.

## P857-01 (important) Merge dialog prompt is refused by Kira's own exec git gate

- Where: `apps/kira-space/frontend/src/ade/v2/dialog/compose.ts:244-260` (`mergeWorktree`, `mergeMessage`);
  gate in `apps/kira-space/internal/ade/gitintercept.go:206-256` (`gitSite`), `:504-538` (`gateWorktreeAdd`),
  `:580-605` (`gateRemote`); `apps/kira-space/internal/execcmd/git.go:833-838` (`gitWorktreeAdd` refuses `-B`).
- Summary: the Merge/Re-merge dialog tells the agent:
  1. `git worktree add <base>/<repo>/_<target> <remote>/<target> -B <target>`: `-B` is refused by
     `gitWorktreeAdd`; the path is refused by `gateWorktreeAdd` (must be `<base>/<repo>/wt_XXXXXXXXXX`).
  2. `In <base>/<repo>/_<target>: git merge <branch>`: that folder is neither a task worktree nor under a repo
     root, so `gitSite` answers "folder ... is not a registered repo or a task worktree".
  3. `git push <remote> <target>`: `gateRemote` refuses, the integration branch is not a branch on this task.
  Every launch prompt says "Run every git command through the exec tool, never in Bash". An agent that obeys
  cannot complete any step after the fetch. `sendMerge` then waits for the turn's `Stop` and calls
  `RecordMerge`, which refuses ("not in <target> yet"), so the user sees a failed merge.
- Failure: user picks Fix > Merge into `develop` on a mine branch. Agent runs step 2 via exec, gets
  `exec refused: git worktree add -B is not supported`, tries without `-B`, gets "worktree path must be a
  fresh .../wt_XXXX", gives up or asks. No path through exec merges and pushes an integration branch.
- Also: the prompt is hand-built in TS; every other launch prompt lives in `internal/llmprompts` (registry,
  golden tests, user overrides). Nothing tests the merge text against the gate.
- Fix: move the merge prompt to an `llmprompts` entry rendered in Go, and give the merge an explicit grant:
  either (a) a backend merge run like rebase (`GitGrant` naming the target worktree and push of the target
  branch), or (b) teach `gitSite`/`gateWorktreeAdd`/`gateRemote` about the repo's configured
  `IntegrationBranches` for a task with a pending merge (worktree under `NextWorktreePath`, `-b`/existing
  branch, push of that target only). Add a flow test that drives the merge commands through `RunGit`.

## P857-02 (moderate) Base writes skip `queueMu`: the cycle check and the write are not atomic

- Where: `apps/kira-space/internal/ade/base.go:144-183` (`SetBranchBase`),
  `apps/kira-space/internal/ade/rebase.go:283,290` (cycle check in `resolveRebaseTarget` via `plannerChoice`),
  `:492-521` (`storeRebaseBase` writes `SetQueuedAfter`/`SetBranchBase`). Only `SetQueuedAfter`
  (`board_writes.go:636-671`) holds `queueMu`.
- Summary: P852 serialised queue links with `queueMu` so "two opposite links never both pass". Base changes
  feed the same `queueCycle` (base branch id, queue link and base name are all parent edges) but check and
  write under the task mutex only. Two tasks have two different task mutexes.
- Failure: window 1 sets draft `a` (task A) base to draft `b`; window 2 at the same time sets `b` (task B)
  base to `a`. Each `baseCtxFor` reads the other row before the other write; both `queueCycle` calls return
  false; both writes land: `a` and `b` are each other's parent. Same with Change base (Rebase `Onto`) racing
  a `SetQueuedAfter` or a second Change base. Both drafts then stay `parentDraft` forever and any stack walk
  relies on its `seen` guard.
- Fix: in `SetBranchBase` and in `storeRebaseBase`, take `b.queueMu` (after the task mutex, the order every
  path already uses), re-read `BranchesLive` for the repo, re-run `queueCycle` against the fresh rows, then
  write. Keep the earlier check for the preview error text.

## P857-03 (moderate) Rebase nests a second task mutex: lock-order deadlock across tasks

- Where: `apps/kira-space/internal/ade/rebase.go:231-241` (`planRebase` commit loop),
  `:262-271` (`launchGateOf` locks `taskMu(sb.TaskID)` while the caller holds the root task's mutex).
- Summary: `Rebase` holds `taskMu(root.TaskID)`, and for every stack branch of another task calls
  `launchGateOf`, which locks that task's mutex. No lock order exists between task mutexes.
  `releaseRebaseGate` (`:633-638`) deliberately uses `goTracked` for other tasks to avoid exactly this.
- Failure: task A has `a1` (repo R1) and `a2` (R2); task B has `b1` (R1, based on `a1`) and `b2` (R2, `a2` is
  based on `b2`). User rebases `a1` in one window (holds A, waits for B to gate `b1`) while another window
  rebases `b2` (holds B, waits for A to gate `a2`). Both bridge calls hang; every later write to A or B
  (step runs, status, archive, MCP state calls) blocks until restart.
- Fix: never block on a second task mutex while holding one. Either gate other tasks' branches before taking
  the root lock (then re-validate under it), or use `TryLock` and report a `running` blocker ("task X is
  busy, try again"), or acquire all stack task mutexes in sorted task-id order.

## P857-04 (moderate) Two rebases can claim the same branch from different roots

- Where: `apps/kira-space/internal/ade/rebase.go:344-345` (blocker check), `:469-480` (`InsertRun` as
  `pending`, `startRebase` flips to `running` later); `apps/kira-space/internal/storage/repos/adetask.go:2155-2185`
  (`RunningRebaseOn` counts only `state = running`).
- Summary: the "a rebase is already running on X" blocker is check-then-insert with no shared lock across
  tasks, and a freshly inserted run is `pending`, which `RunningRebases` ignores.
- Failure: task A rebases `a1`, whose stack holds task B's `b1`; at the same time task B rebases `b1`. Each
  holds only its own task mutex, both blocker passes see no running rebase on `b1`, both insert and start.
  Two headless agents run `git rebase` in `b1`'s worktree at once; the second fails mid-way or corrupts the
  in-progress rebase state, and verification blames whichever finishes last.
- Fix: serialise rebase start per repo (a repo-level rebase mutex around blockers-check through
  `UpdateRun(running)`), and count `pending` rebase runs in `RunningRebaseOn`.

## P857-05 (moderate) `ForcePush` trusts the UI for ownership and state

- Where: `apps/kira-space/internal/ade/board.go:1205-1250` (`ForcePush`/`forcePush`).
- Summary: the backend force-pushes any branch row by id. It does not check `Kind == mine`, that the row and
  its task are live (`GetBranch` returns archived and detached rows), that no rebase or step run holds the
  branch, or `refuseOnHost`. Only the desktop UI hides the action (`branchTag` puts `review`/`parked` before
  `notPushed`; `fixItems` requires `mine`). `Unpushed` itself is computed for every kind (`board.go:668`).
- Failure: a review-task branch (someone else's PR branch) diverges after its author force-pushes; any
  caller of `AdeTaskService.ForcePush` (mobile web, a future menu, a stale window whose board still shows the
  row as mine) overwrites the author's history with the stale local tip. The lease passes because
  `ExpectedRemoteTip` is read a moment before the push.
- Fix: in `forcePush`, refuse unless the row is live, `Kind == model.AdeBranchKindMine`, its task is not
  archived or archiving, and `RunningRebaseOn`/`HasActiveStepRunOn` are clear; return the refusal in
  `out.Error` as today.

## P857-06 (moderate) Exec delete gate lets an agent delete branches it does not own

- Where: `apps/kira-space/internal/ade/gitintercept.go:454-478` (`gateDelete`), allowed from the main checkout
  at `:275-277`.
- Summary: `git branch -D NAME` and `git push --delete REMOTE NAME` are refused only for reserved names and
  for names on another live task. Any other branch passes: the user's own local branches, branches of
  archived tasks, a colleague's remote branch. `gateRemote` (`:580-605`) requires a push source to be a
  branch on this task; delete has no such rule.
- Failure: an agent "cleaning up" runs `git push --delete origin feature/colleague-x` (not on any live task)
  through exec; the gate passes and only the approval card (if the user's exec settings show one for
  destructive git) stands between it and deleting a teammate's open PR branch.
- Fix: for `GitPushDelete`, require the name to be a branch row of this task (or one this task's agent
  created, if that is tracked); for local `branch -D`, refuse names that have an upstream on the default
  remote unless the row is this task's.

## P857-07 (moderate) Repo mutex held across network and host IO

- Where: `apps/kira-space/internal/ade/gitintercept.go:78-86` (`RunGit` holds `repoMutex` for every op, reads
  included, and for `GitFetch`/`GitPull`/`GitPush`/`GitPushDelete`, which are network calls; the second
  `planGit` under the lock also runs `openCRRefusal`, a host lookup on a cache miss);
  `apps/kira-space/internal/ade/board.go:1226-1248` (`forcePush` holds it across `PushPreflight` and the
  push); `board.go:1077-1100` (`refreshFetch` holds it across the fetch).
- Summary: `repoMutex` also guards `lockedInventory` (reconcile), setup, task branch writes, review sync and
  archive. One slow remote op stalls all of them for that repo, including other agents' read-only
  `git status`/`git log` through exec. The sandbox path already does it right: `pushTarget`/`fetchTarget`
  (`sandbox.go:409-478`) plan under the lock and run the network step outside it.
- Failure: agent in task A runs `git push origin feat-a` over a slow VPN (60 s). Agents in tasks B and C
  block on `git status` for the full minute; the board's reconcile pass and a user's Start on another
  branch of the repo wait too.
- Fix: in `RunGit`, skip the mutex for `GitRead`; for remote ops, plan under the lock, release, run. In
  `forcePush`, preflight under the lock and push after it (as `PushBranch`). For `refreshFetch`, keep the
  before/after inventory reads locked but drop the lock around `runRemote`.

## P857-08 (moderate) Rebase verification runs under the task mutex on take-over finish and on abort

- Where: `apps/kira-space/internal/ade/launches.go:582-589` (`applyTUIFinish` holds `taskMu`, calls
  `applyRebaseFinish`), `apps/kira-space/internal/ade/rebase.go:652-654` (`verifyRebase`, timeout 2 min);
  `rebase.go:669-705` (`AbortRebase` holds `taskMu`, calls `recordAbort`, which runs `verifyRebase` at
  `:747-751`).
- Summary: `verifyRebase` runs several git commands per stack branch (status, HEAD, ancestry, upstream).
  `completeRebase` (`:575-589`) verifies first and locks after; these two paths verify while holding the lock.
- Failure: a five-branch stack on a large repo: a taken-over rebase's `finish_step` or an Abort holds task A's
  mutex for seconds (up to `verifyTimeout`); board writes, MCP state calls and step launches for task A queue
  behind it.
- Fix: as `completeRebase`: run `verifyRebase` before taking the lock (for the finish, read the run outside
  the lock, verify, then lock and re-check state/latest before settling); in `AbortRebase`, release the lock
  before `recordAbort`'s verify, or verify outside and write the outcome under the lock.

## P857-09 (moderate) Deployment facts run uncached git on every board build

- Where: `apps/kira-space/internal/ade/deploy.go:219,223` (`sc.entry.IsAncestor`), `:259`
  (`sc.entry.CountRange`), `:286` (`movedBack`'s `IsAncestor`).
- Summary: `deploymentRow` runs per environment per branch on each board build. Its ancestry and count calls
  go straight to git, though `isAncestorCached`/`countRangeCached` (`integration.go:94-120`) exist for the same
  immutable sha pairs in the same `repoCaches`.
- Failure: 3 environments x 20 marked branches whose tip moved since the mark: up to 120 git spawns per board
  build, repeated on every push-driven rebuild while nothing changed.
- Fix: use `isAncestorCached(ctx, sc.entry, sc.caches, ...)` and `countRangeCached(...)` in `deploymentRow`
  and `movedBack`.

## P857-10 (nit) `UpdateHandover` edits an archived task's handovers

- Where: `apps/kira-space/internal/ade/handover.go:294-341`.
- Summary: `AddNote` and `DismissHandover` refuse archived tasks through `loadTaskCtx`; `UpdateHandover` reads
  only the row and never checks the task, then calls `mirrorTask` for it.
- Failure: a stale window with an archived task's notes open saves an edit; the archived record changes and
  the archived task's mirror is rewritten.
- Fix: after the re-read under the lock, `GetTask(row.TaskID)` and refuse when `ArchivedAt != nil`.

## P857-11 (nit) Dialog messages predict a worktree path the server never creates

- Where: `apps/kira-space/frontend/src/ade/v2/dialog/compose.ts:145-149` (`wtOf`), used by `repoLine`,
  `sessionMessage`, `archiveMessage`.
- Summary: for a created branch with no worktree yet, `wtOf` returns `<base>/<repo>/<last name segment>`;
  the server creates `<base>/<repo>/wt_XXXXXXXXXX` (`worktreedir.go:24-61`). An unedited Start/Session sends
  `''` and the server composes the right path, but an edited message keeps the wrong one and `startBranch`
  sends `args.Message` verbatim. `Rebase` already rewrites its predicted path (`rebase.go:459-463`); launches do
  not.
- Fix: put the reserved worktree path on the wire branch (the server already reserves it in
  `worktreeDirFor`) and use it in `wtOf`, or replace the predicted path server-side as `Rebase` does.

## P857-12 (nit) `repoConfig` skips the repo config cache

- Where: `apps/kira-space/internal/ade/repoconfig.go:73-84`.
- Summary: `repoConfig` calls `RepoConfig.List()` each time; `repoConfigs` (`:28-48`) is the cached read.
  Callers: `RecordMerge`, `RunEnvScripts`.
- Fix: iterate `b.repoConfigs()`.

## P857-13 (nit) `stackRebaseRun` ignores the base-name parent edge

- Where: `apps/kira-space/internal/ade/rebase.go:710-732`.
- Summary: it walks `BaseBranchID`, then `QueuedAfter`; `stackParent` (`:93-104`) and `queueCycle` also follow a
  base name that names a live branch. For a row stacked by name only, Abort does not find the stack's rebase
  run, so its outcome is not marked aborted.
- Fix: resolve the parent with the same rule as `stackParent` (load the repo's live rows once).

## P857-14 (nit) Unreachable PR review states

- Where: `apps/kira-space/frontend/src/ade/v2/pr/prGlyph.ts:94-138`.
- Summary: `REVIEW_GLYPH` has `rejected`, `commented` and `pending`, but `REVIEW_DECISION` maps only
  `APPROVED`, `CHANGES_REQUESTED`, `REVIEW_REQUIRED`; no provider emits anything else (`githost/azure/map.go:161-178`
  folds an Azure reject, vote -10, into `CHANGES_REQUESTED`). Three glyph rows and their i18n keys are dead.
- Fix: drop the three entries and their message keys, or map an Azure reject to `REJECTED` and add it to
  `REVIEW_DECISION`.

## Coverage

Traced end to end (frontend, bridge, engine, git):

- Rebase: menu and panel acts (`rebaseActions`, `changeBase`, `menu.fixItems`, `AdeBranchPanel`), dialog
  (`compose.rebaseSpec`/`changeBaseSpec`, `flow.sendRebase`), bridge `RebasePreview`/`Rebase`/`AbortRebase`/
  `SetBranchBase` validation, `planRebase`, `rebaseStack`, `resolveRebaseTarget`, `fillRebaseSpec`,
  `rebaseBlockers`, `rebaseIsNoOp`, `storeRebaseBase`, `startRebase` (headless run, `GitGrant`), `completeRebase`,
  `settleRebase`, `releaseRebaseGate`, `applyRebaseFinish`, `reverifyRecovered`, `recordAbort`, `rebaseContext`,
  prompt (`rebaseprompt.go`, `ade.rebase.prompt`), verify (`rebaseverify.go`).
- Conflict check: `rebaseChecker` (inflight dedupe, failure retry with backoff, bounded failure map, close).
- Base and queue: `base.go` (`baseCtxFor`, `resolveChoice`, `plannerChoice`, `storedBase`, `SetBranchBase`,
  `descendants`, `RepoBranches`), `SetQueuedAfter`, `queueCycle` (DFS, visited set). P852 note checked: only
  `SetQueuedAfter` takes `queueMu` (P857-02).
- Git intercept: `PlanGit`/`RunGit` (double plan under repo lock, hooks off under sandbox, reconcile after),
  `gitFolder`, `within`, `gitSite`, `gitGate` and each gate (switch, rename, delete, worktree add/remove,
  remote), `NextWorktreePath`; push grammar in `execcmd.gitPush`/`gitRemoteGuard`.
- Git facts: `gitfacts.go` caches, ancestry signature cache, `remoteTwin`, `rangeFacts`, pair facts via checker,
  `forcePushRemote`.
- Push: `ForcePush` (bridge, `joinOp`, remote slot, repo lock, `PushPreflight`, `gitsession.RunRemote` lease and
  protected gates), sandbox `FetchRemote`/`PushBranch`; `withAskpass` (CLI owns credentials; Kira relays prompts
  only, no token reads).
- Merge: Fix menu merge, `mergeSpec`/`mergeMessage`, `flow.sendMerge` turn watch, `RecordMerge`, integration
  marks.
- PR: `ChangeRequests` (repo fan-out, `resolveRepoHost`), `gitsession.ResolveBranchChangeRequest` (index,
  snapshot, branch cache), `openCRRefusal`, frontend `useChangeRequests`, `AdeBranchPr`, `useOpenBranchPr`,
  `PrGlyph`, `prGlyph.ts`, `PrStatusLines`.
- Handover: `recordRunHandoverLocked`, drafts, `AddNote`, `UpdateHandover` (seenAt), `DismissHandover`,
  `Handovers`, `reopenHandoverPrompts`, `applyHandovers`.
- Deploy: `RunEnvScripts`/`RunAllEnvScripts`, `runEnvScript` (config from Kira's settings folder, not the repo),
  `deploymentFacts`/`deploymentRow`/`movedBack`.
- Repos: `repoconfig.go` (cache, `RepoConfigChanged`, folders, `importFolder`), `AdeReposPage.vue`.
- Run push merging: `pushMerge.ts` (`mergeRuns`, `appendChunks` retention cap).

Clean: `rebaseChecker` concurrency and bounds; `verifyRebase`/`decideRebaseOutcome` (done holds only when git
agrees); `queueCycle` DFS itself; exec push grammar (two positionals, no `+`, no force, source must be this
task's branch); `gitFolder`/`within` path handling; credential handling in remote ops (askpass relay, no token
reads); change request lookup caching and fork-owner match; `RecordMerge` verification; handover `seenAt`
check under the lock; env script source (Kira settings, not repo-controlled); `pushMerge.ts`; `AdeReposPage`.
