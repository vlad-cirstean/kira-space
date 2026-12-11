# v0.3.34 code review round 2 result

Base `9369727c1`. All six findings were real.

- R2-01: `reattach` keeps the row on a non-`ErrGone` `clientFor` error. `killOrphan` waits for the link, keeps the row when the kill cannot be sent. New `Host.StopStrayScripts` (called after `reattachScripts`) retries every script PTY row not reattached. Test: `TestKillOrphanKeepsRowWhileRunnerIsDown` (dead transport, real repo).
- R2-02: `killOrphan` waits (bounded) for the exit, then `Forget`s the session and closes an older client that follows nothing (`closeIdle`). Test: none (needs a live daemon; the runnertest suite covers Forget).
- R2-03: `claimsLink` reads cached hosts only and starts one background `WarmConfiguredHosts`; no `gh auth status` on the read path. First read of an unseen enterprise host reads unclaimed until the warm lands. `TestParseLinkOffline` waits for the claim. Open: `cliprobe.Cache.Get` has no single-flight; the warm gate covers the only repeating caller.
- R2-04: `ScriptMCPPort` skips `markDown` when the caller's context is done. Test: `TestScriptMCPPortCancelDoesNotMarkDown`.
- R2-05: phone status select driven by local state, reset on a failed write. UI spec in `tests/mobile/task-status.spec.ts`.
- R2-06: `headlessOutcome` takes the run id; warning keeps `run`. No test.

## Verification

Pass: `go test -race -tags server` on agentrunner, appwire, githost/..., scriptruns, ade, bridge/..., runner/..., termflow; golangci-lint (0 issues), lint:dead:go, lint:skips, lint:cycles, lint:deps, lint:dup, lint:dead, lint, typecheck; mobile-ios `task-status` spec (4 tests, after `build:mobile`). No baseline raised.
termflow failed once under load in a combined run (output not captured); a lone rerun passed (409 s). Not run: UI suites other than the task-status spec, mobile-insecure project.
