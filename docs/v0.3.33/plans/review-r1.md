# v0.3.33 code review round 1

Base: `061c41790` (v0.3.32 merge). Scope: `git diff 061c41790..01b2abeb2`, phases P850-P863 plus small
fixes. Gaps a `SPEC.md` Result already accepts are not re-reported.

Counts: 0 blocker, 1 major, 3 minor, 2 nit (R1-01 to R1-03 first pass, R1-04 to R1-06 second pass).

No security findings. Performance: only R1-06, a cap overshoot.

Re-check of R1-01 to R1-03 at `966cd9e7e`: no code commit since `01b2abeb2`, all three still hold at the
cited lines.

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

## R1-04 Apostrophe in a script comment breaks every later placeholder

- Severity: major. Dimension: functional correctness (P851-01 regression).
- Where: `apps/kira-space/internal/ade/vars.go:41-88` (`scriptEnvRewrite`), called at
  `apps/kira-space/internal/ade/runs.go:788`.
- What: the quote tracker flips state on every `'` outside double quotes, comments and heredoc
  bodies included. After `# don't` the tracker believes it is inside single quotes, so the next
  placeholder becomes `'"${KIRA_VAR_X}"'`. In real bare context that is a single-quoted literal. The
  script gets the text `"${KIRA_VAR_TASK}"`, not the value. The code comment says a wrong guess
  "changes word splitting, never what executes". That is wrong here: the value is lost entirely.
  Before P851, `substitute` filled it.
- Scenario: verified with real `sh`. Script `# don't touch` then `echo {task}` with task `hello` prints
  `"${KIRA_VAR_TASK}"`. A `git checkout {branch}` after such a comment checks out a branch with that
  literal name and fails. A quoted heredoc (`<<'EOF'`) body loses its placeholders the same way.
- Fix: in bare state, skip a `#` that starts a word through end of line without changing quote
  state. Treat heredoc bodies as opaque, or document that placeholders there stay literal. Add the
  comment case to `TestScriptCommandValuesStayData`.

## R1-05 Postman environment import can overwrite another environment's secret

- Severity: minor. Dimension: functional correctness, data loss (moved code from `apifiles`).
- Where: `apps/kira-space/internal/environments/lifecycle.go:194-215` (`ImportVariables`) and `:229-262`
  (`importLocked`).
- What: secret names are `SecretName(stem, variable)`, made unique only within the import.
  `freeStem` checks only file names. Saved and referenced secret names are not consulted.
  `Duplicate` (`duplicateSecrets`, same file) does consult them. `Secrets.Put` is an upsert. The
  failure cleanup deletes every name it wrote, so it can also delete an existing secret.
- Scenario: `staging.yaml` references `${secret:staging.token}`. The user renames the file on disk to
  `stage.yaml`; the reference and the saved secret stay. Importing a Postman environment named
  "staging" gets stem `staging`, which is free. It seals `staging.token` over the existing value.
  `stage.yaml` now sends the imported token. If the file save then fails, cleanup deletes
  `staging.token` outright.
- Fix: seed `ImportVariables`' taken set from `secretNames()` (saved plus referenced), as
  `duplicateSecrets` does.

## R1-06 Search delivers results after the whole-run cap and after cancel

- Severity: nit. Dimension: performance, correctness of the cap.
- Where: `apps/kira-space/internal/filesearch/search.go:247-280`.
- What: after `cancel()`, a worker whose send case is also ready picks it at random over
  `runCtx.Done()`. The receive loop keeps calling `onFile` and counting each outcome it drains. Up to
  `NumCPU` extra files, each up to `MaxMatchesPerFile` (500), go past `MaxMatches`. A user cancel
  also keeps pushing in-flight batches through the coalescer.
- Scenario: 16 cores, a query hitting many files. The cap trips at 10,000; up to 8,000 more matches
  can still go over IPC and into the search panel. `Stats.Matches` reports more than the cap.
- Fix: in the loop, once `stats.Truncated` or `ctx.Err()` is set, `continue` without `onFile` or
  stats updates; only drain.

## Coverage

Examined:

- P850: Result only.
- P851: `scriptEnvRewrite` with real `sh` (R1-04), `undoDetach`, `checkStartPoint`, Result list.
- P852: queue, plan rev (`PlanRev`/`SetPlan`), handover (`UpdateHandover` seenAt under the task mutex).
- P853: HMAC hook token (localsock), Compose release, docker `EndpointRemote`, restore tracker gate,
  idle watch (`dropArchivedFolders`, `rewatchRestored`, size short-cut in `external` against every
  `task_files` Size writer).
- P854: `ServePack` (upload-pack only), `checkPush`, `Fleet.Rejoin`, `hostgit/ops.go`, `hostplace`.
- P855: proof pending token, `create_task` cap, scheduler, DB audit (`StartCall` trim, `ListForTask`
  newest-N with approvals, `DbAudit` wire mapping), `claimFinish`/`markFinished` one-shot slot through
  both `finish_step` and `state` `step.finish`.
- P856: review rounds, `gitreview` comments and store, fallback, `AdoptSession`, `reviewstep.go`.
- P857: `RunGit`, merge grant, `gitintercept` gates, execcmd force-push refusal, `ForcePush`
  (`board.go`), rebase locking (`rebase.go`), `board_writes.go`.
- P858: tracked items `Observe`/`MarkSeen`, `ParseJiraRef`, `tracker.go`, `NormalizeArtifactURL` and
  `links.go` dedupe, files window (`AdeTaskFiles.vue` leave guard, `AdeFileViewer.vue`,
  `useTaskFiles.ts` query keys).
- P859: `kiraSlickGrid.ts` `pinGutter`, `placeGutterCells`, `gutterSticky`, `render` override,
  `_handleScroll`; `slickTheme.css` gutter rules; `gridHostShared.ts`.
- P860: prepared store, `dbmcp/prepare_tool.go`, frontend `prepared/*`.
- P861: codeworkspace write paths (`edit.go`, `files.go`, `session.go`, `list.go`), openedfiles
  allowlist and bridge, close hold (`closeflush.go`, `openwindow.go`, `lifecycle.go`,
  `useUnsavedClose.ts`), `state/fileEdit.ts`, `useFileEdit.ts`, `fileEditIo.ts`.
- P862: `runenv.go`, `migrate.go`, migration `0128_p862_environments.sql`, `reveal.go`, `edit.go`
  unlock, `effective.go`, `store.go`, `lifecycle.go` (create, delete, reorder, duplicate, import),
  `project.go` (projection, `SyncVariables`, history), `secrets.go`, `bridge/apiconfig.go` unlock
  gate, `scriptruns` env and preview, `appwire/dbmodule.go` `MoveFromAPI`, config-sync module list and
  the api-folder environment gate; workbench `environments/store.ts` and `queries.ts` (keys,
  `applyDataChange`, reconcile, secret mutations).
- P863: `filesearch` (`search.go`, `find.go`, `walk.go`): errgroup worker exit on cancel (no leak:
  the receive loop drains until close), `walkErr` publication, single-goroutine `onFile` and the
  coalescer's `Seq` accounting, rooted `Stat`/`Open`, symlink entries never entered;
  `bridge/codeworkspace.go` `runSearch`, `bridge/adetask_files.go`, `ade/taskfiles.go`, `.git` rules,
  fileservice root resolution.
- Host state-writer fix (`statefile.go`), host label and remote (`bridge/hosts.go`), `updates.go`,
  `runnerruns.go`, `agentrunner/fleet.go`.

Not reached:

- Frontend `ade/v2/files/state/fileSearch.ts` is unchanged in this range; read for context only.
- `packages/workbench/src/environments/*.vue` components (matrix, cells, menus) beyond the store and
  queries.
- `apifiles` collection-side internals left after the environment move (`variables_edit.go`,
  `form.go`) beyond confirming the environment paths are gone.
