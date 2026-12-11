# P872 Part 2: headless, smart and prepare scripts survive an app update

Base commit `c04cae154` (docs: P872 part 1 done). Branch `chapter/v0.3.34`. Part 1 plan and Result:
`docs/v0.3.34/plans/P872.md`. Model to copy: P842 Part 14 adopt flow in
`apps/kira-space/internal/ade/runnerruns.go` (`ReattachRuns` 177, `startAdopted` 231,
`superviseAdopted` 247, `adoptedTimeout` 306).

## 1. Root causes (today)

- Headless script: `internal/scriptruns/headless.go:153` runs the child with `procgroup.RunSession`
  in this process. Quit: `Service.Close` (`smart_run.go:288`) stops it with `endQuit`;
  `runHeadless` records `EndQuit`. Boot: `Service.Recover` (`service.go:344`) fails every running
  run not in `keep`; only terminal scripts (Part 1, `appwire/scriptrunner.go`) are kept.
- Smart script: `internal/scriptruns/smart_run.go:198` calls `p.headless.RunHeadless` with no
  `Spawner`, so the child is ours. Its agent MCP endpoint is the in-process `agentmcp.Server`
  (`mcpServer`, 53) on a port that dies with the app; grants are not persisted (no `Store`). The
  `finish` call lives only in `s.finishes` (`recordFinish`, 65).
- Prepare script: local setups run `gitprepare.NewOSRunner` (`ade/deploy.go:31-35`, used by
  `runSetup`, `ade/setup.go:440`). Quit leaves the row running (`setup.go:467-470`, R18), then
  `Recover` fails it (`ade/recover.go:33`, `FailRunningSetups`). Host setups already run on the host
  runner (`ade/hosttask.go:244-256`) but never detach (`func(context.Context) bool { return false }`),
  and `ReattachRuns` drops any held `setup-` session (`runnerruns.go:189-192`).

Not in scope, reported as gap (section 11): ADE script steps (`ade/runs.go:1325`,
`superviseScript`) still end at quit.

## 2. Placement: runner or in process

Runner when all hold, else in process exactly as today (logged at debug, never refused):

| Kind | Runner when |
|---|---|
| Headless script | local runner up (`AgentFleet.Local` non-nil) and run mask sealed (section 6) |
| Smart script | above, plus provider has `harness.Streamer`, no sandbox (`sbx == nil`), prompt `len(p.sent) <= agentrunner.PromptMax`, runner script MCP port non-zero |
| Prepare script, local | local runner up and mask sealed |
| Prepare script, host | already on host runner; now detaches at quit too |

Mirrors `runnerRunFor` (`runnerruns.go:58-77`). Move `runnerPromptMax` (`runnerruns.go:23`) to
`agentrunner.PromptMax` and use it in both places (one constant, no duplicate).

## 3. Runner sessions: tag and listing

Terminal scripts already use `proto.TagScript` with `Owner = run id` in pty mode (Part 1). Headless
and smart script runs use the same tag in pipe mode, so livework dedupes them against
`runs.LiveIDs` by `(TagScript, run id)` with no new kind. Setups keep `TagRun`, id
`setup-<branchID>`.

- `agentrunner/runs.go`: `Run` gets `tag proto.Kind` and `onGap func()` (section 7). `NewRun` (30)
  sets `TagRun`; new `Host.NewScriptRun(runID, detach, onGap)` sets `TagScript`. Lines 56 and 109 use `r.tag`.
- `sessionsOf` (296) returns `map[string]proto.Kind` (empty kind from an older daemon reads as
  `TagRun`: before this patch only ADE runs and setups used pipe sessions).
- `HeldRuns` (268) keeps only `TagRun` pipe sessions. New `Host.HeldScripts(ctx) ([]string, error)`
  returns `TagScript` pipe sessions, same row cleanup. Shared loop in one private helper
  `heldPipe(ctx, kind)`; never two copies (lint:dup).
- `Fleet` (`fleet.go`): no change to `HeldRuns`/`DropRun`; script runs are local only
  (`Backend`, 193), so callers use `Fleet.Local.HeldScripts` and `Fleet.Local.DropRun`.

Result: ADE `ReattachRuns` no longer sees script sessions, so it never drops them.

## 4. Smart script MCP across quit

Claude reads its MCP URL once at start. URL must outlive this process: runner proxy, as ADE agent
runs do (`internal/runner/daemon/mcpproxy.go`).

- `internal/runner/proto/mcp.go`: add `MCPScript = "script"` (scriptruns' agent tools).
- `daemon/mcpproxy.go`: third listener; `mcpPorts` gains `Script int` (json `script`, omitempty).
  `mcpports.json` from an older daemon lacks it: own-version daemon only starts script runs, so a
  missing port means no runner smart runs, never an error.
- Port reply to desktop gains `Script` (additive). `Host.MCPPorts` (`host.go:163`) callers keep
  their two values; add `Host.ScriptMCPPort(ctx) (int, bool)` on the same reply.
- `appwire/agentrunner.go:143-159` `mcpAddr`: case `proto.MCPScript` returns
  `w.runs.MCPPort()` (new `Service.MCPPort`, 0 while the server is down). A newer desktop must keep
  answering `script` for an older daemon of this minor that still proxies.
- `scriptruns` `mcpServer` (53-63): `agentmcp.Options{Store: GrantStore, Provider: s.agentFor}`.
  `Service.GrantStore tokenauth.Store` set from `repositories.RunnerGrants` in appwire.
  `launchSmart` sets `grant.RunnerPort` when placed on runner; `Register` (`agentmcp/mcp.go:584`)
  then persists and uses `runnerURL`.
- `Server.Close` (`agentmcp/mcp.go:692`) keeps persisted docs (verify; it only cancels tokens).
- `ade/runnergrants.go:48` `RestoreRunnerGrants(recordIDs, alsoKeep []string)`: `alsoKeep` only
  joins `keep` for `Prune` (71); never passed to `restoreGrants` (would register a script grant on
  the ADE server). Caller `ade wire.go:296-298` passes adopted script run ids (section 8).

## 5. Quit: detach vs stop all

- `scriptruns.Service.BeginQuit(stopAll bool)`: sets `quitting` and `keep = !stopAll`. Detach
  predicate for runner runs: `s.keep && ctx cause is endQuit` (never on user stop or timeout).
- `appwire.go:799` (next to `MarkQuit`): `w.runs.BeginQuit(stopAll)`. In the `stopAll` block
  (801-808) call `w.runs.Close()` before `w.Work.StopRunners`, so every script run records
  `EndQuit` as today before the runner kills it. `Close` becomes idempotent (already guarded by
  `closed`; confirm). Line 823 stays.
- Keep mode, `Close` (288-314): runner runs return `harness.ErrDetached` (ctx detach, or
  `client.ErrClosed` after `AgentFleet.Close` at 819). Detached path: flush sink, no `FinishByRun`,
  no grant release, no worktree claim release (`p.release`), mask stays sealed, `bgWait` /
  `smartWait` still done. In-process runs unchanged (`EndQuit`).
- `Work.StopAll` (Stop all in Work panel, `wire.go:147-183`) keeps calling `runs.StopAll`; adopted
  runs are in `s.bg` / `s.smart`, so it covers them.

## 6. Secret masking: seal the exact mask

Decision D2 (recommended): seal the run's mask values at launch, open them at adopt. Re-resolving
cannot rebuild per-run typed secret params (`preview.go:146-239`, `fillSaved`) and misses a value
changed while the app was closed (old value would show unmasked).

- `internal/secrets/scope.go`: `ScopeRunMask Scope = "run-mask"`; add to `valid`; freeze in
  `cipher_test.go` with the others.
- New `internal/secrets/runmask.go`: `SealMask(st *Store, owner string, vals []string) error`
  (names `0`, `1`, ...; empty `vals` writes nothing), `OpenMask(st, owner) (*Masker, error)`,
  `DropMask(st, owner) error` (`Prune(..., nil)`), `MaskOwners(st) ([]string, error)` (`Names`).
- Owner: script run id; setup `setup-<branchID>`.
- `Store.Status()` not available, or seal error: run in process (section 2).
- Unreadable value at open (`Open` returns `unreadable`): adopt still follows, stores no output
  lines (sink drops lines, one event line "output hidden: secret mask unreadable"), outcome still
  recorded. Never write unmasked output.
- `DropMask` at settle (every end path) and at boot for owners not adopted (section 8).
- No failure tail on adopted runs (D4 from Part 1): adopted sink tail holds only post-adopt lines.

## 7. Output after quit, dedupe, timeout, outcome

- Replay: client cursor `runner_sessions.last_seq` (raised after each `Apply`) means `Follow` gets
  only records after the last applied one; the daemon journal holds what printed while the app was
  closed.
- Dedupe: `script_run_logs` PK `(run_id, seq)` (`0090_p557_baseline.sql:717`); a repeated seq fails
  the whole insert. Adopted `logSink` starts its seq at `Repo.LastLogSeq(runID)` (new, `MAX(seq)`,
  0 none). Detach path flushes the sink before returning, so quit loses and repeats nothing. App
  crash: lines applied but not flushed (one `logFlushInterval`) are lost, never repeated; write that
  limit in architecture doc. ADE setup log already continues (`AdeLogsRepo.Append` uses `next_seq`).
- Gap: journal retention (8 MiB) can drop records. Wrap the feed: read `LastSeq(id)` before
  `Follow`; first applied record seq above `last+1` adds event line "earlier output was dropped by
  the runner while the app was closed". One wrapper in `agentrunner` (`gapFeed` around the
  `lineFeed` passed to `cl.Open` in `follow`, 108-144) calls `Run.onGap` once. Script runs set it
  via `NewScriptRun(runID, detach, onGap)`, setups via a `NewRun` variant taking `onGap`. ADE step
  runs pass nil (unchanged).
- Timeout from `started_at`: remaining = limit minus `now - run.StartedAt`, min 1 ms, as
  `adoptedTimeout`. Limit recomputed from current definition (D3): headless from script timeout or
  `ScheduleTimeout`; smart `p.smart.TimeoutDuration()` or `SmartTimeout` (`smart_run.go:172-176`);
  setup `gitsession.ParsePrepareTimeout(settings.WorktreePrepareTimeout)` against
  `AdeWorktreeSetup.StartedAt`. Script deleted: default (`ScheduleTimeout` / `SmartTimeout` /
  `gitprepare.DefaultPrepareTimeout`).
- Outcome on adopt: same code as a live run. Headless: one shared `headlessOutcome(endedBy, exit,
  err, timeoutText)` used by `runHeadless` and adopt. Smart: `decide(...)` (`smart_run.go:220`)
  with `finish` from DB (D5 below), `res` from `Streams` handler. Setup: shared
  `settleSetup` split out of `runSetup` (`setup.go:461-501`), then `b.onSetupReady`.
- D5: `finish` before quit must survive. Migration `0129_p872_script_finish.sql`: `script_runs`
  column `finish_json TEXT NOT NULL DEFAULT ''`. `recordFinish` writes it (`Repo.SetFinish`);
  `takeFinishPtr` reads and clears (`Repo.TakeFinish`). In-memory `s.finishes` removed (one source).
  Update `storage/testdata/schema.sql` and regenerate `kiraschema` (find generator with
  codegraph `kiraschema_gen`).

## 8. Boot order

`appwire.go` Build:

1. `wireAgentRunner` (510) unchanged.
2. Line 536: `kept := w.reattachScripts(...)`, then `adopted := w.adoptScripts(runs)` (new,
   `appwire/scriptrunner.go`): `AgentFleet.Local.HeldScripts`; per id `runs.Runs.Get`; adoptable
   when `State == running`, `TerminalID == ""`, kind headless or smart, smart provider resolves and
   has `Streamer`, `OpenMask` works. Else `DropRun`. `runs.Recover(append(kept, adopted...)...)`.
   `runs.Adopt` only queues (`s.adopting`); no goroutine yet (smart needs `runs.ADE`).
3. `wireAdeTask` (560): pass `adopted` as `alsoKeep` to `RestoreRunnerGrants`. Inside
   `ReattachRuns` (section 9) adopts setups before `Recover`.
4. After `runs.ADE = w.AdeBoard` (568): `runs.StartAdopted()`: per run `bgRun`/`smart` entry,
   `srv.Restore(runID)` for smart (release kept for settle), re-claim worktree
   (`s.ADE.ClaimWorktree(branchID, scriptName)`, D7: refusal logs and follows anyway), then follow.
5. Then `w.pruneRunMasks(adoptedScripts ∪ adoptedSetups)`: `MaskOwners` minus keep, `DropMask`.

Follow helpers:

- Headless adopt: `Host.NewScriptRun(id, s.detach, sink.gapLine).Follow(ctx, procgroup.Opts{Stdout, Stderr:
  sink writers, Timeout: remaining, Grace: headlessGrace})`.
- Smart adopt: `streamer.Streams(harness.Handler{OnLine, OnResult, OnSessionID})` then `Follow`,
  as `superviseAdopted` (`runnerruns.go:264-273`). At settle: restored grant release, remove
  `automations-mcp/<runID>*` files (mirror `removeRunFiles`, 315-325), `DropMask`, `p.release`
  equivalent from re-claim.
- Sweep (`appwire.go:878`) removes only `*-app.*.json` (ticked server file, read once at start):
  unchanged. Agent MCP config of adopted run kept until settle.

## 9. Prepare scripts (ADE)

- `setup.go:440`: local runner present and mask sealed: runner =
  `gitprepare.NewLaunchRunner(func(ctx, argv, o) { return b.deps.AgentRunner.NewRun("setup-"+sb.ID,
  b.detachRun).Run(ctx, argv, o) })`; new `b.setupRunner(sb)` (do not change `scriptRunner`, used by
  `runEnvScript`). Test seam `deps.Scripts` still wins.
- `hosttask.go:253`: detach func becomes `b.detachRun`.
- `runSetup` quit case (467-470): with `harness.ErrDetached` (runner) also returns, row running.
  `launchRunner.Run` (`gitprepare/runner.go:67-92`) must pass `ErrDetached` through as an error the
  case can tell (`errors.Is`), not as a start error.
- `ReattachRuns` (177-205): id with prefix `setup-`: `GetSetup(branchID)` running and branch exists:
  queue `adoptedSetup{branch, setup}`; else `DropRun`. `ErrRunNotFound` drop stays for other ids.
- `Recover` (`recover.go:33`): `FailRunningSetups(now, reason, keep...)`, keep = adopted branch ids
  (`repos/adetask.go:2087` gets a `keep` NotIn, as `RecoverRunning`).
- `startAdopted`: also follows setups: `claimSetup`, `startSessionOp`, sink with `OpenMask`, Follow
  with remaining timeout, `settleSetup`, `onSetupReady`, `DropMask`.

## 10. Quit popup, Stop all, compat

- Popup count: runner script runs show as runner Held `TagScript` items, deduped with
  `runs.LiveIDs` (`smart_run.go:265-274`); `Keepable` true (`host.go:463-468`). Runner setups show
  under Runs (`TagRun`, D6). In-process fallbacks count as today, not keepable.
- Stop all at quit: section 5. Stop all in Work: unchanged path, covers adopted runs.
- Compat (previous minor's last patch to this minor only; no code for older minors):
  - `proto.CurrentProto` stays 1. New `MCPScript`, `mcpPorts.Script`, port reply field: additive.
  - Script pipe sessions start only on own-version daemon; older daemons never held one.
  - Held pipe session with empty tag reads as `TagRun` (section 3).
  - `finish_json` migration runs forward; v0.3.33 rows get `''`.
  - Update `docs/architecture/runner.md:222-231`: drop "Headless, smart and worktree-prepare scripts
    are unchanged"; state placement, `script` proxy kind, sealed run mask, crash loss window.

## 11. Gap (not planned here)

ADE script steps (`ade/runs.go:1325-1385`, `superviseScript`) still end at quit and are stuck at
boot. Orchestrator: add follow-up phase in `SPEC.md` if wanted; implementer adds a "Known open items"
entry in `docs/ARCHITECTURE.md` (or `docs/architecture/runner.md` if that is where the section
lives).

## 12. Steps (one Sonnet implementer, sequential; commit per step)

1. `refactor: agentrunner tags script pipe sessions` — section 3, `PromptMax`. `go test
   ./apps/kira-space/internal/agentrunner/...`.
2. `feat: runner proxies scriptruns MCP` — section 4 proto, daemon, client reply, `ScriptMCPPort`,
   `mcpAddr` case. `go test -race -tags server ./internal/runner/...`.
3. `feat: seal run secret masks` — section 6 scope and helpers. `go test ./internal/secrets/...`.
4. `feat: persist smart script finish` — section 7 D5 migration, repo, schema, kiraschema.
   `go test ./internal/scriptruns/... ./apps/kira-space/internal/storage/...`.
5. `feat: headless scripts run on the runner` — placement, `NewScriptRun` launch in `runHeadless`,
   detach, `BeginQuit`, `Close` keep mode, `LastLogSeq`, gap line, `headlessOutcome`, adopt and
   `StartAdopted` for headless.
6. `feat: smart scripts run on the runner` — placement, `Spawner`, `RunnerPort`, grant store,
   restore at adopt, re-claim, settle cleanup.
7. `feat: wire script adopt and quit order` — appwire boot (section 8), teardown (section 5),
   `RestoreRunnerGrants(alsoKeep)`, `pruneRunMasks`.
8. `feat: prepare scripts survive an update` — section 9.
9. `test: ...` flow tests, contracts, UI specs (section 13). Write failing flow tests first in step
   5 to 8 where practical; commit them with the code.
10. `docs: runner updates cover background scripts` — runner.md, open item.

Rules: no numeric delay literals (U46): reuse `rpcTimeout`, `headlessGrace`, named consts. No new
identifier family that trips lint:dup (no second `held*` loop, no hand-rolled retry or poll; tests
use `testx.WaitUntil`). Comments only for non-obvious why. Never read CLI credentials.

## 13. Tests

Flow (backend half, assert result, write contract with `KIRA_CONTRACT=write` as Part 1 did):

1. `termflow.TestHeadlessScriptSurvivesUpdate` (new file
   `apps/kira-space/internal/flows/termflow/headless_update_test.go`, `flowharness.WithRunner()`):
   - keep running: script `echo before; echo $TOKEN; wait for flag; echo after; echo $TOKEN`,
     typed per-run secret `TOKEN`. Held shows one `TagScript` owned by run; `QuitStatus` Scripts 1,
     Keepable 1. `app.Update(t, "flow-next")`. Run still running, same id. Write flag. Run ends once,
     exit 0, `Outcome` source process. Log: `before`, masked, `after`, masked; seqs contiguous, no
     repeat; no raw token in `script_run_logs`. Contract `tests/contract/script-headless-reattach.json`.
   - stop all: `SetQuitStops(true)`, `Restart`: outcome `EndQuit`, runner holds nothing.
   - timeout: script timeout short (named const), update, sleep past the limit counted from
     `started_at`: outcome timeout, child gone.
   - in-process fallback: runner off (no `WithRunner`): unchanged, ends `restart` at boot.
2. `termflow.TestSmartScriptSurvivesUpdate` (`smart_update_test.go`): fake headless provider with
   `Streamer` (reuse the ADE runner fixture's fake, `adeflow/runner_run_test.go` `runnerRunFixture`;
   share through `flowharness` if it lives in a test file). Agent calls `finish` before update via
   the runner script port, keeps printing, exits after update. Outcome from `finish`; `session_id`
   kept; grant restored (a second MCP call after update succeeds, an unknown token fails); grant row
   pruned after settle. Sandboxed smart run stays in process.
3. `adeflow.TestSetupSurvivesUpdate` (`setup_update_test.go`): prepare script waits on flag. Update.
   Setup row running, flag, then ready; log `before` and `after` once; queued launch starts
   (`onSetupReady`). Stop all subtest: failed with restart reason. Contract
   `tests/contract/setup-reattach.json`.
4. Existing must pass unchanged: `TestScriptSurvivesUpdate`, `TestAgentSurvivesUpdate`,
   `TestHeadlessRunSurvivesRestart`, `TestAgentMCPSurvivesRestart`, `TestQuitStopAll`,
   `TestStopAllWork`, `TestHostAgent`.

UI (frontend half, same contracts; Tailwind, no new component unless needed, `<script setup
lang="ts">`):

5. `apps/kira-space/tests/ui/script-headless-reattach.spec.ts`: run row shows running after
   restore, log pane shows `before` and `after`, secret masked. Setup from
   `script-reattach.spec.ts` and `automations-scripts.spec.ts`.
6. `apps/kira-space/tests/ui/ade-v2-setup-reattach.spec.ts`: branch card setup running, then ready,
   log lines in order.

Unit: none. Seal/open is a round trip; gap check is one comparison (WORKING_AGREEMENT bar).

Real `claude` (opt-in, this machine, auth probe from DEV_ENVIRONMENT first; `flock
/home/user/kira-space/.claude/worktrees/.heavy-run.lock`):

7. New `TestSmartScriptSurvivesUpdate` in `apps/kira-space/tests/claude/automation_test.go`: haiku
   smart script told to run a shell wait on a flag file, then call `finish`; update mid-run; finish
   lands through the runner script proxy after update. A few cents.
8. Rows: smart scripts `bun run test:claude -run 'TestSmartScriptRun|TestSmartScriptResume|TestSmartScriptSurvivesUpdate'`
   and `bun run test:claude:db -run TestSmartScriptRun`; hermetic row (scriptruns touched)
   `bun run test:claude -run 'TestHermeticSession|TestAgentSettingsClaude|TestRealClaudeSettingsUntouched|TestSmartScriptRun|TestTerminalAgentHooks' -count=1`;
   agent context row `bun run test:claude -run TestAgentContextHeadless -count=1`; ADE row (ade
   touched) as listed in `docs/DEV_ENVIRONMENT.md:539`; `TestRunnerAgentSurvivesRestart`.

Commands (implementer, near phase end):

```
go test -race -tags server ./internal/runner/... ./internal/secrets/... ./internal/scriptruns/...
go test ./apps/kira-space/internal/agentrunner/... ./apps/kira-space/internal/ade/... ./apps/kira-space/internal/appwire/...
go test ./apps/kira-space/internal/flows/termflow -run 'TestHeadlessScriptSurvivesUpdate|TestSmartScriptSurvivesUpdate|TestScriptSurvivesUpdate|TestRestore'
go test ./apps/kira-space/internal/flows/adeflow -run 'TestSetupSurvivesUpdate|TestAgentSurvivesUpdate|TestHeadlessRunSurvivesRestart|TestAgentMCPSurvivesRestart|TestQuitStopAll|TestStopAllWork|TestHostAgent|TestSetup'
bun run typecheck && bun run lint
bunx playwright test script-headless-reattach ade-v2-setup-reattach script-reattach automations-scripts
```

## 14. Owner-visible changes

- Background (headless) and smart script runs keep running through an app update or a quit with
  Keep running; history shows them running, log continues, Stop works.
- Worktree prepare scripts no longer fail with "app restarted" after an update; the branch becomes
  ready and queued launches start.
- Quit popup counts these runs; Keep running keeps them, Stop all ends them (`EndQuit` for scripts,
  restart for setups, as today).
- A run whose output overflowed the runner journal while closed shows one "earlier output was
  dropped" line.
- Sandboxed smart runs, prompts over 512 KiB and providers without output read-back still end at
  quit.

## 15. Acceptance greps (orchestrator)

- `rtk bypass grep -n "NewScriptRun" internal/scriptruns apps/kira-space/internal` has callers in
  headless and smart launch and adopt.
- `rtk bypass grep -n "ScopeRunMask" -r internal apps` shows seal at launch, open at adopt, drop at
  settle and boot prune.
- `rtk bypass grep -n "MCPScript" -r internal apps` in proto, daemon, `mcpAddr`.
- `rtk bypass grep -n "FailRunningSetups" -r apps` takes keep.
- `rtk bypass grep -n "finishes\[" internal/scriptruns` returns nothing.
- `rtk bypass grep -n "runnerPromptMax" -r apps` returns nothing.

## 16. Open decisions (recommended defaults)

- D1 placement: runner when section 2 holds, silent in-process fallback. Alt: refuse; rejected.
- D2 mask: seal exact values (`run-mask` scope) for the run's life. Alt: re-resolve like ADE;
  rejected (typed secrets, edits during gap).
- D3 timeout: recompute from current definition, count from `started_at`. Alt: store limit on row
  (migration); not needed.
- D4 failure tail: none on adopted runs (Part 1).
- D5 finish: persist in `script_runs.finish_json`.
- D6 popup: runner setups count under Runs; no new kind.
- D7 worktree claim: re-claim at adopt; refusal logs, follow continues.
- D8 Stop all at quit: `runs.Close` before `StopRunners`, scripts end `EndQuit`.
- D9 host setups detach at quit like local ones.
- D10 ADE script steps: separate follow-up phase (section 11).

## 17. Verification only a packaged update can check

Same binary in flow tests (Part 1 D6). After merge, on a packaged build updated to the next patch:

1. Headless script printing once a second: survives install, log has no gap or repeat, ends once.
2. Smart script mid-run: `finish` after update lands; history outcome correct.
3. New worktree with slow prepare script: update mid-setup, branch turns ready, queued agent starts.
4. Old daemon dir kept by `GC` (`host.go:523`) while its pipe session row lives; removed after.
5. macOS: daemon of the old version keeps running after the new bundle replaces the old one.
6. Quit popup counts, Keep running and Stop all on a packaged build.

## Result (Part 2)

Done. Headless, smart and local prepare scripts run on the runner and survive an update.

Commits: tags script pipe sessions (`agentrunner` `NewScriptRun`, `HeldScripts`, gap notice); runner `script` MCP proxy kind plus `run-mask` sealed secrets (one commit); `script_runs.finish_json` (migration 0129); headless and smart placement, adopt, quit order (`scriptruns/runner.go`, `appwire`); prepare scripts (`ade/setupruns.go`); flow tests; UI specs.

Deviations:

- `PromptMax` lives in `internal/harness` (`harness.PromptMax`), not `agentrunner`: `scriptruns` cannot import `apps/`. `ade/runnerruns.go` uses it too; `runnerPromptMax` is gone.
- Steps 2 and 3 share one commit (`feat: runner proxies scriptruns MCP`).
- Host (Docker) task setups keep a non-detaching run (`hosttask.go`): nothing adopts a host's `setup-` session at boot (`ReattachRuns` asks the local runner only), so detaching would orphan the child. D9 stays open for the host follow-up.
- `launchRunner.Run` already returns the start error unwrapped, so `errors.Is(err, harness.ErrDetached)` works with no change in `gitprepare`.
- `ade.RunnerHost` gained `NewRunGap`; `Fleet.NewRunGap` delegates to the local host.
- ADE script steps (`superviseScript`) stay out of scope: Known open items entry added (P875).

Tests: `termflow.TestHeadlessScriptSurvivesUpdate` (keep, stop all, timeout, no runner), `termflow.TestSmartScriptSurvivesUpdate` (finish before, finish after, none), `adeflow.TestSetupSurvivesUpdate` (keep, stop all). Contracts `script-headless-reattach`, `smart-reattach`, `setup-reattach`. UI specs `script-headless-reattach.spec.ts`, `ade-v2-setup-reattach.spec.ts`. Real claude: `TestSmartScriptSurvivesUpdate` (`tests/claude/automation_test.go`). Not covered by a flow test: a sandboxed smart run staying in process (condition in `smartPlacement`), unknown-token refusal on the script port.

Late fixes (Part 2): `TestStopAllWork` and `tests/contract/stop-work.json` now expect `keepable` 3 (smart script runs on the runner, so is keepable). `TestScheduleOverlap/smart` flaked once under full-package `-race` load; lone `-count=3 -race` rerun passed. Disk filled mid-run (Go build cache 21G); cleared with `go clean -cache`, then `lint:go` reran clean.

Follow-up: UI `automationsRuns` "Run again opens a second terminal" saw 3 `terminalOpen` calls. Cause: `openTerminalSession` registered the tab session only after awaiting `terminalClaim` (P872 Part 1), so a second mount during the claim saw no session and opened again. Fix: register the `starting` session before the claim. Specs automations-runs, automations-scripts, script-reattach, agent-claim, automations-smart, automations-tabs and terminal specs pass (57).
