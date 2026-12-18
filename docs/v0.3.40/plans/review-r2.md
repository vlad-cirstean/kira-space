# v0.3.40 code review, round 2

Base `cfb62de13` (v0.3.39 merge). Tip `f0d807347` (`chapter/v0.3.40`). Scope: `git diff cfb62de13..f0d807347`,
P905 to P914 plus the round-1 fixer commits `4cb642dba..cc057dc71` (unreviewed until now). Discovery:
`codegraph_explore` on the worktree index, then Read for the cited lines.

Counts: 2 important, 1 nit.

Round-1 fixes checked and correct: `PostToolUseFailure` maps to `EventToolEnd`, `runningMax` caps a running
shell, `endShells` clears on turn end and stop (#1); exec outside the sandbox is now stated in the chip popover,
phone facts and `known-open-items.md` (#3); `recheckWorktreeRemove` repeats lock, dirty and gitlink checks inside
the write gate, a stale discard token refuses, anything unsure falls back to git's in-place remove (#4);
`forgetRows` on archive and detach, `prunePushTips` against all live rows (#5); `trashLive` and
`TrashKeepMarker` keep live and unrestored folders out of the sweep, and a failed op drops its `trashLive` entry
(#6); both doc lines (#7); `eachLinked` with `linkedIndex` (#8); import grouping (#9). The #1 and #2 fixes each
introduced a new defect, reported below.

Checked, nothing found: owner sandbox resolver (`agentsandbox/owner.go`: normalisation, host validation, read vs
write task worktree folder, clone root read only); exec `outside()` with `execUnknown` allow (confirm still asks,
deny still refuses); owner rule settings and their defaults; stop gate off path (`remindStop` dedupe, blocked
turn end not delivered); session fact queue (single worker owns `factCount`); per-branch numstat parse and
`changeSize`; `perRepo` error isolation; status chips and derived waits (`needsYou.ts`); unattached attach UI
(TanStack mutation, shadcn primitives, no scoped style).

Performance: nothing beyond the nit below. Security: nothing new; the exec gap is a documented open item.

## Important

### 1. A pass that places one worktree forgets every placement decision of its repo

- Where: `apps/kira-space/internal/ade/tracking.go:233-241` (`placeWorktrees`), `:249-263` (`prunePlaced`);
  `apps/kira-space/internal/ade/reconcile.go:329` (`reconSnap.moved` sets `wts` to nil).
- What: when `placeOne` changes anything (an attach, or `addUnattached`), the loop calls `snap.moved()`, which
  clears `snap.wts`. `prunePlaced(rec.ID, snap.wts)` then runs with a nil list. `held` is empty, so every
  `placed` key of the repo is deleted. `markPlaced` only spares worktrees whose `.git` predates the board start.
- Failure: board running. A person runs `git worktree add ../hotfix -b hotfix` in a terminal while no task runs
  a shell in the repo. `placeOne` leaves it alone and marks it placed. Later an agent runs `git worktree add
  <wt root>/<task>/feat/api -b feat` in Bash. That pass attaches `feat` and wipes the `hotfix` key. The agent's
  `PostToolUse` schedules a `tool` pass within `strongWindow`, so the agent's task is strong. That pass re-decides
  `hotfix` and `attach`es the person's worktree to the agent's task. Archiving the task then removes it. The same
  loop also re-adds every unattached worktree on each pass that changes anything, resetting its `seenAt` age.
  This breaks "a person's own worktree is left alone", the guarantee round-1 #1 restored.
- Fix: keep the worktree list the loop iterated (`wts := snap.wts` before the loop) and prune against it, or
  call `prunePlaced` before the loop. Add a flow case: a left-alone worktree stays unplaced after a later pass
  attaches another one while a task is strong.
- Dimension: functional correctness. Severity: important.

### 2. Adopting a branch that is already on the remote records a push that never happened

- Where: `apps/kira-space/internal/ade/reconcile.go:95-106` (`seedPushBaseline`), called at `:424`
  (`adoptWorktree`) and `apps/kira-space/internal/ade/tracking.go:383` (`attach`); check at `reconcile.go:144`.
- What: a row adopted in this pass gets baseline `""`. In the same pass `recordPushes` sees `known` true,
  `prev` `""`, and `remote.Tip == local.Tip`, so it appends a `push` event. That is true whenever the adopted
  branch already sits at its remote tip, whether or not anything was pushed.
- Failure: an agent reviews or continues an existing PR branch: `git fetch origin feat/x && git worktree add
  <wt root>/<task>/x/api feat/x`. Git creates local `feat/x` tracking `origin/feat/x` at the same commit. The path
  rule attaches the row and the timeline shows "pushed feat/x to origin/feat/x" with no push. The owner's Attach
  button on an unattached worktree of a pushed branch does the same on the next pass. The false event also
  triggers a change-request refresh.
- Fix: baseline per remote ref, not per row: remember each remote ref's tip from the previous pass of the repo
  and record a push only when a row's remote ref moved since then to the row's tip. A remote ref absent last pass
  and now equal to the local tip is a new push; one present and unchanged is not. That keeps round-1 #2's
  adoption-window case and drops the false one.
- Dimension: functional correctness. Severity: important.

## Nit

### 3. `gateGit` and `recheckWorktreeRemove` copy `runOneInDir`, `rawWorktreeList` and `WorktreeStatus`

- Where: `apps/kira-space/internal/gitsession/worktree.go:376-382` (`gateGit`), `:390-413`; originals at
  `worktree.go:55-61`, `:192-205` and `queuefacts.go:246-259`.
- What: `gateGit` is the body of `runOneInDir` without `Repo.Read`, needed because the caller holds the write
  gate. The recheck then repeats the worktree-list parse and the status spawn plus `allRecords` plus
  `ParseStatus` chain of `WorktreeStatus`.
- Fix: split each reader into a gate-free core (spawn plus parse) that the `Repo.Read` wrapper and the recheck
  both call, so the status parse lives once.
- Dimension: duplication. Severity: nit.
