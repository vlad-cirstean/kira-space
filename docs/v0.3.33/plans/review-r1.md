# v0.3.33 code review round 1

Base: `061c41790` (v0.3.32 merge). Scope: `git diff 061c41790..01b2abeb2`, phases P850-P863 plus small
fixes. Gaps a `SPEC.md` Result already accepts are not re-reported.

Counts: 0 blocker, 0 major, 2 minor, 1 nit.

Dimensions with no findings: security, performance and resource efficiency.

## R1-01 Host-stopped `diskRev` resets task state rev to 0

- Severity: minor. Dimension: functional correctness.
- Where: `apps/kira-space/internal/ade/statefile.go:330-346`, `diskRev` at `:396-407`.
- What: the writer loads `w.rev` once, through `diskRev(withoutHostStart(b.ctx), …)`. `diskRev`
  returns 0 on any open or read error. That includes `ErrNotStarted` from the host task store
  (`place.StoreIfStarted`). `w.loaded` is set to true before the read, so a 0 from a stopped host
  sticks for the board's lifetime.
- Scenario: the host is stopped while its task's state file on disk holds rev 12. The first change
  loads rev 0, the write fails and does `w.rev--`. The host starts, the next change writes rev 1 over
  rev 12. Any reader comparing revs (the reload path at `:375`) treats the newer file as older, or
  skips it as unchanged.
- Fix: make `diskRev` return `(int, error)`. On a read error other than not-exist, leave
  `w.loaded` false so the next change retries the load.

## R1-02 Discard on the last window keeps the close hold

- Severity: minor. Dimension: functional correctness.
- Where: `internal/shell/closeflush.go:57-69` (`Release`, `Drop`) and `:140-152`
  (`AttachCloseFlush` hook). `Drop` is registered at `apps/kira-space/main.go:217` as an
  `OnWindowClosing` listener.
- What: closing the last window calls `win.Hide()`, which never emits WindowClosing. So `Drop` never
  runs on that path. After the user picks Discard (`CloseDiscarding`, `bridge/lifecycle.go`),
  `released[key]` and `unsaved[key]` stay set. The hidden page keeps its drafts in memory.
- Scenario: open one window, edit a file, close it, pick Discard. The window hides. Reopen it from the
  dock. It shows the discarded edits as unsaved. The next close skips the prompt because `released`
  is still true, so later unsaved edits close without a question.
- Fix: on the Hide branch, call `c.Drop(key)` after `win.Hide()`. Also have the page clear its
  drafts on Discard (`useUnsavedClose.ts`), or reset its state when the window is shown again.

## R1-03 Stale `InGitDir` comment

- Severity: nit. Dimension: maintainability.
- Where: `apps/kira-space/internal/codeworkspace/edit.go:37-38`.
- What: the comment says "content search skips such paths". After P863, filesearch does its own
  `.git` filtering and does not call `InGitDir`. Its callers are the edit guards.
- Fix: reword it to describe the edit guard role only.

## Coverage

Examined:

- P850: Result only.
- P852: queue, plan rev (`PlanRev`/`SetPlan`), handover (`UpdateHandover` seenAt under the task mutex).
- P853: HMAC hook token (localsock), Compose release, docker `EndpointRemote`.
- P854: `ServePack` (upload-pack only), `checkPush`, `Fleet.Rejoin`, `hostgit/ops.go`, `hostplace`.
- P855: proof pending token, `create_task` cap, scheduler.
- P856: review rounds, `gitreview` comments and store, fallback, `AdoptSession`, `reviewstep.go`.
- P857: `RunGit`, merge grant, `gitintercept` gates, execcmd force-push refusal, `ForcePush`
  (`board.go`), rebase locking (`rebase.go`), `board_writes.go`.
- P858: tracked items `Observe`/`MarkSeen`, `ParseJiraRef`, `tracker.go`.
- P860: prepared store, `dbmcp/prepare_tool.go`, frontend `prepared/*`.
- P861: codeworkspace write paths (`edit.go`, `files.go`, `session.go`, `list.go`), openedfiles
  allowlist and bridge, close hold (`closeflush.go`, `openwindow.go`, `lifecycle.go`,
  `useUnsavedClose.ts`).
- P862: `runenv.go`, `migrate.go`, migration `0128_p862_environments.sql`, `reveal.go`, `edit.go`
  unlock, `effective.go`, `bridge/apiconfig.go` unlock gate, `scriptruns` env and preview,
  `appwire/dbmodule.go` `MoveFromAPI`.
- P863: `filesearch` (`search.go`, `find.go`, `walk.go`), `bridge/adetask_files.go`,
  `ade/taskfiles.go`, `.git` rules, fileservice `Contain`/`Refuse` root resolution.
- Host state-writer fix (`statefile.go`), host label and remote (`bridge/hosts.go`), `updates.go`,
  `runnerruns.go`, `agentrunner/fleet.go`.

Not reached:

- P851 fixes in depth.
- P859 SlickGrid.
- P853 restore and idle paths.
- P855 DB audit, `step.finish` slot.
- P858 artifacts and files window.
- Frontend Pinia stores (environments, file search) in depth.
- `apifiles`/environments `store.go`, `lifecycle.go`, `project.go` internals.
