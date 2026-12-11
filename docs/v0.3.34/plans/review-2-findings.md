# v0.3.34 code review round 2 findings

Base: `ec2594919` (chapter start, as round 1). Reviewed tip: `593fd890c` (`docs: review round 1
result`). Scope: full `git diff ec2594919..593fd890c` (465 files), P865 to P875, round 1 fixes
(`3f79a42db`, `ba39eb136`, `3ef15361e`, `6c0b1069f`, `8f9bfef3a`) and chapter-end full-run fixes
(`d25bda45b`, `78864c01c`, `d6f4e9451`, `36dc88594`, `cbbd0f12d`). Round 1 findings
(`review-1-result.md`) are not re-reported. Reviewer reports only; no fix applied.

Ordered by severity. Each finding verified against the tree at the tip.

## R2-01 (low) R1-02 fix does not stop the child when the runner link is down

- Dimension: (2) correctness, (3) resources. Unreviewed round 1 fix.
- Where: `apps/kira-space/internal/appwire/scriptrunner.go:30-33`,
  `apps/kira-space/internal/agentrunner/host.go:471-493` (`StopScript`, `killOrphan`),
  `internal/runner/client/client.go:275-277` (`Client.Signal`), `client.go:189-196` (`live`).
- What: `reattach` fails with a non-`ErrGone` error mainly when `cl.List` cannot reach the daemon
  within `rpcTimeout` (link not up). `StopScript` then calls `killOrphan`, whose `cl.Signal` goes
  through `send`, which returns `ErrNotLinked` at once while the link is down. `killOrphan` logs
  the failure and deletes the `runner_sessions` row anyway. With the row gone, no later start
  lists the session again, so nothing retries the kill. The same holds when `clientFor` fails
  for a remote host's older daemon: `reattach` already deleted the row, so `StopScript` finds no
  row and kills nothing.
- Failure: a terminal script runs a dev server on the runner. User quits with Keep running. On
  the next start the daemon is slow to answer (busy disk, daemon restarting); `List` times out.
  `Recover` ends the run as a restart, `Signal` fails offline, the row is deleted. The dev server
  keeps its port on the runner with no row and no UI to stop it: the R1-02 scenario, unfixed for
  its most likely trigger.
- Fix: kill only through a live link: wait for it (`c.Wait(ctx)` with `rpcTimeout`) before
  `Signal`, or keep the row when `Signal` fails so a later start (or `HeldScripts`-style sweep of
  `TagScript` PTY rows with no running run) retries the stop. Do not delete the row in `reattach`
  on a `clientFor` error that is not `ErrGone`.

## R2-02 (low) killOrphan leaves the killed session and its journal on the daemon

- Dimension: (3) resources, (1) maintainability. Unreviewed round 1 fix.
- Where: `apps/kira-space/internal/agentrunner/host.go:485-493` (`killOrphan`), callers
  `host.go:463` (`ScriptBackend`) and `host.go:476` (`StopScript`); compare `backend.release`
  (`host.go:830-840`) and `Host.DropRun` (`runs.go:373-388`), which `Forget` the session.
- What: `killOrphan` sends SIGKILL and deletes the row but never calls `Forget`. The daemon keeps
  the exited session in `Manager.sessions` and its journal on disk (`Manager.Remove` is the only
  delete, reached only through `Forget`); the daemon reloads it on restart
  (`manager.go:154`). With the row deleted, nothing will ever forget it. For an older daemon,
  `StopScript` also creates a client in `h.olders` through `clientFor` that `unfollow` never
  closes (no `follow` count), so that daemon keeps a desktop client and does not idle out until
  the app quits.
- Failure: each failed reattach or failed `ScriptBackend` open leaves up to the journal retention
  (8 MiB) of output in the current version's state dir until the next update's GC; repeated
  failures accumulate.
- Fix: after the signal, wait for the exit (bounded) and `Forget` the session, as `release` does;
  close an older client that follows no session after the stop.

## R2-03 (low) "Offline" link readers spawn `gh auth status` on every cache miss

- Dimension: (3) performance, (2) correctness of a documented contract.
- Where: `apps/kira-space/internal/ade/linkclassify.go:216-221` (`classifyLink` calls
  `ParseBranchLink` first, for every URL), `apps/kira-space/internal/githost/github/links.go:43-53`
  (`claimsLink`), `apps/kira-space/internal/githost/github/discovery.go:45-54`
  (`ConfiguredHosts`), `apps/kira-space/internal/cliprobe/cache.go:48-63` (`Cache.Get`).
  Contracts it breaks: `ClassifyIntake` "without calling a host API" (`linkintake.go:44`),
  `ReadLinkText` "offline" (`linkintake.go:54`), frontend `useReadLinkText` "the backend reads it
  offline, so the answer is cached for good" (`frontend/src/ade/v2/queries.ts:141`).
- What: any URL whose host is not `github.com` or an already probed host (a Jira, GitLab, Slack or
  docs link) reaches `ConfiguredHosts`, which runs `gh auth status` (up to `authProbeTimeout`,
  10 s). `gh auth status` validates each stored token against its host, so it is a network call.
  The result is cached 5 min when non-empty and 30 s when empty; `Cache.Get` has no single-flight
  and never stores a probe whose context was cancelled. `knownHost` exists for render paths, but
  the intake and picker readers use `claimsLink`.
- Failure: user pastes a Jira link into the hotkey popup after the cache expired. The popup's
  classify call (`bridge/capture.go:332`) waits for `gh auth status` to contact every logged-in
  host before the badge shows; on a slow or offline network that is up to 10 s. Two readers in
  flight (popup classify, then capture) spawn two `gh` processes; with `gh` installed but logged
  in nowhere, the empty result re-probes every 30 s.
- Fix: use the cached `PeekConfiguredHosts` (as `knownHost` does) in the offline readers and warm
  `ConfiguredHosts` once in the background (app start, Settings host probe); or skip the probe for
  hosts another provider or Jira already claims. Add single-flight to `cliprobe.Cache.Get`.

## R2-04 (low) Runner probe backoff also trips on a caller's cancelled context

- Dimension: (2) correctness. Unreviewed round 1 fix (R1-04).
- Where: `apps/kira-space/internal/agentrunner/host.go:185-199` (`ScriptMCPPort`), callers
  `internal/scriptruns/headless.go` `runHeadless` (`s.runnerPort(ctx)`, run context),
  `internal/scriptruns/smart_run.go` `smartPlacement`, `apps/kira-space/internal/ade/setupruns.go:36`,
  `apps/kira-space/internal/ade/scriptsteps.go:32`.
- What: `ScriptMCPPort` derives its RPC context from the caller's and calls `markDown` on any
  `MCPEnv` error, `context.Canceled` included. The caller's context is the run's own (cancelled
  by Stop) or the board's.
- Failure: user starts a headless script and stops it while the placement probe is in flight
  (the probe waits for the link when the daemon is starting on demand). The cancel marks the
  runner down for 30 s; every headless, smart, terminal, ADE script step and prepare script
  launched in that window runs in process and ends at the next update, the defect P872/P875
  fixed.
- Fix: mark down only when the probe's own deadline passed or the link failed, never when the
  parent context was cancelled (`ctx.Err() == context.Canceled` on the parent: skip `markDown`).

## R2-05 (low) Phone status select shows the refused status after a failed write

- Dimension: (2) correctness (P869).
- Where: `apps/kira-space/frontend/mobile/components/PhoneTaskActions.vue:36-41` (`setStatus`),
  `:92-101` (`NativeSelect`); `packages/theme/src/components/ui/native-select/NativeSelect.vue`
  (`useVModel(..., { passive: true })`).
- What: `NativeSelect` keeps a local value that follows the prop only when the prop changes. On a
  failed `setTaskStatus` (permission revoked, task archived on the desktop, network), the refetch
  after `onSettled` returns the same `task.status.id`, so the watch never fires and the select
  keeps showing the status the user picked.
- Failure: phone sets "Blocked"; the write fails with an error strip; the select still reads
  "Blocked" while the desktop and the task facts show the old status. Picking the old status
  back is then a no-op (`statusId === props.task.status.id` returns early), so the user cannot
  even retry it by selecting.
- Fix: drive the select from local state reset on error (for example a `ref` set from
  `task.status.id` in the mutation's `onError` and on prop change), or key the select on the
  mutation's settled count so it re-renders from the prop.

## R2-06 (low) Headless "output may be incomplete" warning lost its run id

- Dimension: (1) maintainability (P872 Part 2 refactor).
- Where: `internal/scriptruns/headless.go:204-206` (`headlessOutcome`).
- What: moving the outcome mapping into `headlessOutcome` dropped `"run", runID` from the warning;
  the function no longer receives the id.
- Failure: a script whose background child holds stdout logs the warning with no way to tell
  which run it was; with several scheduled scripts the log line is unattributable.
- Fix: pass the run id into `headlessOutcome` (or log at the two call sites) and keep the `run`
  attribute.

## Dimensions with nothing further

- R1-01 fix (`appwire.go:574-578`): ids read before `StartAdopted`; `PruneMasks` keeps adopted
  runs' and seen setups' masks. Board `Start` and the scheduler start after it, so no fresh mask
  is pruned. Nothing found.
- R1-03 fix: one limit `adewire.MaxTaskNameBytes`, bridge aliases it; host titles clipped at a rune
  boundary in `taskTitle` and capture; typed `Title` checked in `newTaskLink` and `CaptureTask`.
  Nothing found.
- R1-05 fix: field and docs removed. Nothing found.
- Chapter-end fixes: Go 1.27.5 in both `go.mod` files and the dev image with new checksums; no
  1.27.4 pin left outside a measurements note. Scheduler `missStartBusy` overlap reason reads
  `Runs.Active` only for that reason. Nothing found.
- Runner survive-update: `gapFeed` seq arithmetic, `HeldRuns`/`HeldScripts` tag split (untagged
  older daemons read as `TagRun`), `FailRunning`/`FailRunningSetups` keep lists, smart finish in
  `finish_json` taken in one transaction, sealed masks dropped on every end path. Nothing found.
- Mobile (P869): `plan-settings` read returns only planning fields; `tasks/status` goes through
  the bridge validator and the task lock; step-move notes gated on agent input. Nothing found.
- Branch picker (P871): branch list cache dropped on refs, worktree and write signals, generation
  guard against stale fills. Nothing found.
- Task colours (P873): `pickColorSlot` and restore repick. Nothing found.
- Security (P866), CLI credentials (G5): no token, key or auth-header reads added under
  `githost/`, `issuetracker/`, `internal/docker` or `internal/harness/claude`; `gh auth status`
  output parsed for host lines only. Nothing found.
- Repo rules: no skipped tests added; all added or changed Vue files are single
  `<script setup lang="ts">` with no `<style>` block; production delays are named constants
  (`probeBackoff`, `redrawDelay`). Nothing found.

## Count

- critical: 0
- high: 0
- medium: 0
- low: 6 (R2-01 to R2-06)
