# P852 findings: board and task state

Base commit: `9318d33e1dbfce19058454c907f628362eab93c8`.

Scope: `apps/kira-space/internal/ade` board*, status, archive*, details* (edit, submit, migrate,
drafts, handlers, prompt, mcp), plan, queuecycle, statefile, statewriter, taskfiles, taskwatch,
reconcile, history_memo, facts, holders; adewire and bridge entry points; adeflow flow tests.
Frontend `frontend/src/ade/v2/{board,plan,details,state,status,notes,later,needs,settings,shell,panel}`,
`queries.ts`, `readQueries.ts`, `readSignals.ts`, `refetchGate.ts`, `reader.ts`,
`frontend/src/ade/state.ts`.

Paths below are relative to `apps/kira-space/`.

Checked clean: boardCache gen/snapshot ordering (commit before invalidate), history memo gen,
`MarkBranchFacts` idempotent WHERE clauses, archive launch drain, `loadTaskCtx` refusing archived
tasks (no state.yaml rewrite after archive), `writeArchivedState` waiting on `w.mu`, `DiskChanges`
TryLock cache and `dropDisk` ordering, `refetchGate` single flight, `optimisticUpdate` rollback plus
invalidate, `repoFactsDeadlined` overlay (late flight only schedules one extra build).

## P852-01 Backend cycle check and frontend graph disagree on parent precedence; cycle crashes board

- Severity: important
- Dimension: correctness
- Where: `internal/ade/board_writes.go:713-746` (`queueCycle`), `frontend/src/ade/v2/board/branchGraph.ts:87-92`,
  `frontend/src/ade/v2/board/rebaseActions.ts:42-55` (`stackIds`)
- What: `queueCycle` walks `BaseBranchID`, then `QueuedAfter`, then base name. `buildBranchGraph`
  picks `plan.queuedAfter` first, then `baseBranchId`. A chain valid by backend rules is a cycle in
  the frontend graph. `stackIds.down` recurses over `graph.kids` with no visited set.
  `timeline.ts:126` already admits cycles exist ("A base/queue cycle leaves no root").
- Failure: branch A has `BaseBranchID=X` and `QueuedAfter=B`. User queues B after A.
  `SetQueuedAfter` walks A then X, finds no cycle, persists. Frontend graph: A's parent B, B's parent
  A. Any `stackIds` caller (`workingOn` line 57, `blocker` lines 67/202 via `rootOf`, `baseActs` line
  225, `dialog/compose.ts:174,189`) hits infinite recursion, `RangeError`, board actions menu dead
  until the link is removed by other means.
- Fix: one precedence on both sides (match frontend: queue link first, or move backend to frontend's
  order and add base name there). Add a visited set to `stackIds` (and any other kids walk) so a
  cycle that slips through degrades instead of throwing.

## P852-02 `SetQueuedAfter` cycle check is check-then-act with no lock

- Severity: important
- Dimension: correctness
- Where: `internal/ade/board_writes.go:618-650`
- What: reads branches, runs `queueCycle`, writes `QueuedAfter`, without `taskMu` or repo mutex.
- Failure: two windows (or UI plus agent tool) send "A after B" and "B after A" together. Both read
  pre-write state, both pass the cycle check, both write. Result A→B→A, then P852-01's crash.
- Fix: serialize queue-link writes per code repo (repo mutex or a dedicated mutex) around read,
  check and write; or re-check cycle inside one DB transaction.

## P852-03 Archive leaves the details.edit approval and pending diff behind

- Severity: moderate
- Dimension: correctness
- Where: `internal/ade/archive.go:149-222` (`ArchiveTask`); `internal/ade/detailssubmit.go:121-170`
  (`Answer`); `internal/ade/statefile.go:669`
- What: archive abandons `create_task` requests and deletes `fileErrs`, but never clears
  `df.pending[taskID]` nor calls `Approvals.Remove(detailsItemID)`. `approvals.Queue` is in memory,
  so the item stays until restart.
- Failure: agent proposes README edit, user archives task. Approval card still shows. Accept runs
  `ctxWithTask`, which refuses archived tasks: error toast. Reject's restore of README/task.yaml
  goes through `taskOf` and errors too. Card cannot be cleared without restart.
- Fix: in `ArchiveTask`, drop `df.pending[taskID]` and remove the details approval item, same place
  as `abandonTaskRequests`.

## P852-04 Every board build and push carries full archived history

- Severity: moderate
- Dimension: performance
- Where: `internal/ade/board.go:473-505` (`load`), `internal/ade/board.go:681` (`Board.History`),
  `internal/ade/history_memo.go`, `internal/bridge/adetask.go:223`
- What: `load` reads `ListArchived` plus `BranchesArchived` unbounded; result ships in every board
  payload. Memo saves the DB read on unchanged gen but not serialization or IPC transfer. Every
  board push (coalesced at 30ms, frequent during runs) resends it to each window.
- Failure: install with hundreds of archived tasks; each push serializes and parses a payload that
  grows without bound, and the board refetch cost grows with archive size, not live work.
  `readQueries.ts:41` notes history could be its own query.
- Fix: move history to its own query keyed on an archive gen, refetched only on archive/restore, or
  paginate.

## P852-05 `wireTask` loads whole tables for one task write

- Severity: moderate
- Dimension: performance
- Where: `internal/ade/board_writes.go:44-74` (`wireTask`); `internal/ade/archived.go:31`
  (`ArchivedTask`), `internal/ade/archived.go:82` (`RestoreTask`)
- What: each single-task write response loads `BranchesLive` (all tasks), `Reviews` (all) and
  `BoardHandovers` (all), then filters to one task. `ArchivedTask` and `RestoreTask` also load all
  `Reviews`.
- Failure: rename, status set, repo edit each scan every live branch, review and handover row;
  cost scales with board size on every keystroke-driven write.
- Fix: per-task queries (`BranchesForTask`, `ReviewsForTask`, `HandoversForTask`), or build from the
  board snapshot when fresh.

## P852-06 Reconcile spawns uncached git inventory per row under the repo mutex

- Severity: moderate
- Dimension: performance
- Where: `internal/ade/reconcile.go:110-134`, `internal/ade/reconcile.go:159-228` (`reconcileRow`,
  line 187); `internal/gitsession/queuefacts.go:23` (`BranchInventory`)
- What: `reconcileRow` calls `lockedInventory` per row. `BranchInventory` has no cache: one
  `for-each-ref` plus one `worktree list` per call. Line 187 also reads `BranchesLive` per row.
- Failure: repo with 30 live branch rows: ~60 git spawns per reconcile, all while holding the repo
  mutex, blocking queue/rebase/launch on that repo for the whole pass.
- Fix: take inventory and `BranchesLive` once per repo per reconcile pass and pass them into each
  row; refresh only after a row mutates refs.

## P852-07 `UpdateHandover` is last-write-wins with no baseline

- Severity: moderate
- Dimension: correctness
- Where: `internal/ade/handover.go:291-328`; `frontend/src/ade/v2/notes/AdeNoteEntry.vue:49-61`
- What: edit seeds `text` from `handover.body` when editing starts; save sends the whole body. Backend
  overwrites with no version or `updatedAt` check, then mirrors with force.
- Failure: user opens a draft handover for edit; agent rewrites the same draft meanwhile (or second
  window saves). User saves: agent's newer text silently lost, history records the stale base as
  "before".
- Fix: send `updatedAt` (or body hash) seen at edit start; backend refuses on mismatch with a
  conflict the UI shows (reload or overwrite).

## P852-08 taskWatch attributes user external edits to the sole live agent

- Severity: moderate
- Dimension: correctness
- Where: `internal/ade/taskwatch.go:381-416`; comment at `internal/ade/taskwatch.go:345`
- What: while exactly one agent grant is live, every saved change in the task folder goes through
  `SyncTaskFiles` as that agent's session, including user edits in an external editor.
- Failure: user fixes README in VS Code while agent runs. Change lands as agent edit: wrong
  source/edited flag and session link in details history, and it may raise an agent-side details
  approval for the user's own text.
- Fix: attribute to agent only for writes inside the agent's tool-call window (or paths the agent
  reported), else treat as user edit.

## P852-09 `notifyBoard()` after any fact persist invalidates everything

- Severity: nit
- Dimension: performance
- Where: `internal/ade/board.go:577-600` (`writeBoardMarks`)
- What: calls `notifyBoard()` (all changed) after persisting facts, even when the update matched 0
  rows. Marks every live state.yaml writer dirty and refetches every window.
- Failure: no loop (next build reads persisted facts), but each fact write costs a full board
  rebuild plus re-render of every state.yaml.
- Fix: notify only when rows changed, and with `taskChanged` for affected tasks.

## P852-10 `taskMus` map never shrinks

- Severity: nit
- Dimension: performance
- Where: `internal/ade/runs.go:66-75`; same pattern in `detailsFiles` `lastSync` and `hostMemo`
- What: per-task mutex entries are added, never deleted, including for archived/deleted tasks.
- Failure: long-running process accumulates one entry per task ever touched. Small, unbounded.
- Fix: delete entry on archive/delete (under the map lock, when not held), or use a striped lock.

## P852-11 Idle watch keeps watches on tasks archived after start

- Severity: nit
- Dimension: performance
- Where: `internal/ade/idlewatch.go:56`
- What: archived set computed once at start; tasks archived later keep inotify watches until
  restart.
- Failure: heavy archive use in one session drifts toward the inotify watch limit.
- Fix: drop the task's watches from `ArchiveTask`, or recompute the set on archive.

## P852-12 `UpdateTask` status write takes no `taskMu`

- Severity: nit
- Dimension: correctness
- Where: `internal/ade/board_writes.go:209-264` (`UpdateTask`); `internal/ade/status.go:123`
  (`SetAutoStatus`)
- What: user status set and auto status run unlocked against each other; auto overwrites
  unconditionally.
- Failure: user sets status at the instant a step change fires; auto wins. Auto overwriting on step
  change is by design, so impact is a rare surprise, not data loss.
- Fix: take `taskMu` in `UpdateTask` so the two serialize in a defined order.

## Handoff

- P857 (git/rebase/delivery): `BaseBranchID` changes via `ChangeBase`/`setBranchBase` feed the same
  graph. Confirm they run `queueCycle` (with the precedence fix from P852-01) under the same lock as
  P852-02, or base edits can close the cycle instead.

## Not covered

Time budget ran out before: `details.go` `planHandoverFiles`, `detailsmcp.go`, `detailsprompt.go`,
`holders.go`, `facts.go`, `board.go` `Refresh` (904-954) and `ChangeRequests`, remote board variants,
adeflow tests; frontend `plan/usePlanModel`, `useTaskWrites`, `usePlanDrag`,
`details/useDetailsDisk`, `AdeDetailsDiskBanner`, `state/` stores, `ade/state.ts`,
`settings/queries.ts`. No claim of clean for these.
