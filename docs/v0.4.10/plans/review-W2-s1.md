# Review 2, wave 2, session 1: P1008, P1009 and P1010

Base `5c64d52c44`, tip `ed32e2b653`. Area: every Session 1 commit in that range: P1008, P1009, P1010, their join
commits, the shared harness commits and the fixes of `review-W1-s1.md`.

How it was checked: old and new file of each converted test compared, normalised for the harness names, with each point
the SPEC marks as weaker read in full. Breaks seeded in the Go product, each reverted. `core:map` shows 0 for `App.W`
and inside uses; `tests/contract` is unchanged. Not run: `flows:compare`, the full flow suite, any real `claude` test.
That all flow tests are green rests on the stamps.

Shortened paths: `internal/flows`, `internal/flowharness`, `internal/testseam`, `internal/bridge` and `tests/claude` are
in `apps/kira-space/`. Other `internal/` paths are at the root. `kira-*` crates are in `apps/kira-space-gpui/crates/`.

## Important

### 1. Two quit tests no longer check that the quit ends the wait for the window

`internal/flows/adeflow/supervise_test.go`: `TestQuitEndsPendingRestart` and `TestQuitEndsPendingAgentSpawn`. The old
tests asserted that the opener's context ended ("quit did not end the wait for the window"). The new ones rely on
`f.app.Quit(t)` returning. The harness gives a quit one minute (`wireapp/process.go:38`, `exitTimeout`). The product
gives up on the window by itself after 20 s (`internal/bridge/windowlaunch.go:14`, `launchAckTimeout`).

Failure: with `case <-ctx.Done()` removed from `WindowLaunches.open`, both tests stay green. The restart test takes
24.5 s in place of 9.1 s, the spawn test 5.5 s in place of 0.6 s. A quit that hangs up to 20 s on an open launch goes
unseen, in Go now and in the Rust backend later. The two lines in `flows/compare-exempt.txt` ("returns only once the
quit ended the wait for the window, and fails the test otherwise") and the two code comments are false.

Direction: bound these two quits well below both measured times of the broken product, and prove it with the same seed.
The spawn test needs a bound under 5 s, or a check that the call's error is the cancel. Correct the exempt lines.

### 2. `internal/conventiontest` is red from files of this chapter

`go test ./internal/conventiontest/` fails with 71 findings. SPEC row P1008 lists this as open with "the same number at
`d177d8fa50`". That commit is itself in this chapter. Every reported file was added in this chapter:

- 60 in generated `internal/flowharness/wiretypes/**/*_gen.go` (G2, error code literals).
- 5 more in Session 1's test code: `rig/emptybackend.go:46`, `wireapp/lifecycle.go:25`, `testseam/standin/host.go:35`,
  `testseam/testbackend/service.go:131`, `testseam/testdoc/testdoc.go:32`.
- 2 in `internal/wirereport/report.go:72,75` (Session 1).
- 4 in `internal/layeringtest/block.go:56,142,253` and `uses.go:20` (the other session).

Failure: CI runs this package (`.github/workflows/pr.yml:326`, `go-test-split.sh --each rest`), so the chapter's PR
cannot go green. While the test is red, a new violation in product code also goes unseen.

Direction: leave the generated wire copies out by path, since they must not import the core's constants. Fix the others
or list each with its reason, as the test's exception list does now.

## Minor

### 3. Review 1 finding 4, rest: a snapshot loses file modes

`internal/flowharness/rig/snapshot.go:48`. `Restore` writes each file 0644 and each folder 0755. `requests-W1.md` asks for
the modes.

Failure: a secret file kept at 0600 comes back world-readable after a crash restore, and an executable script loses its
bit. A backend that checks or repairs modes is tested on a home no crash leaves.

Direction: record and restore the mode of files and folders.

### 4. Review 1 finding 11, rest: the text of a shell panic is lost

`kira-service/src/backend.rs`, `hear`: a failed `shell.window` or `shell.os` report logs `error.code` only. `guard` puts
the panic's text in the message, which no one gets, since a report has no caller.

Direction: log the message too.

### 5. Review 1 finding 14, rest: `SetExec` races with running exec calls

`internal/testseam/testbackend/service.go:318` writes `DbMcp.ExecTimeCapScale` with no lock. `internal/bridge/dbmcp.go:309`
reads it in each exec call. Found by reading; not run with `-race`. Test builds only.

Direction: an atomic value.

### 6. The MCP tool call and its decode are written many times

Call a tool, check `IsError`, marshal `StructuredContent`, unmarshal into a type: `adeflow/calls_test.go:151`,
`adeflow/shared_tools_test.go:96`, `adeflow/worktreeprepare_test.go:103`, `adeflow/reviewreply_test.go:144`,
`mobileflow/approvals_test.go:176`, `tests/claude/ade_test.go:319`. `adeflow/dbdial_test.go` also repeats the bearer
client of `wireapp/testcalls.go`, only to get a 30 s limit. `primitives.md` names `wireapp` as the owner of agent and DB
MCP clients, but it has no typed call.

Direction: one typed call in `wireapp`, a time limit option on its DB client, and the row in `primitives.md` extended.

### 7. Other helpers written twice

- `quitPrompts`: `appflow/helpers_test.go:110`, `windowflow/windows_test.go:226`, word for word.
- `defaultSizes`: `appflow/helpers_test.go:97`, `windowflow/studiowindows_test.go:29`, word for word.
- The loop that turns `app.Dirs.Env()` into a process environment: `mobileflow/attach_test.go:36`,
  `notifyflow/helpers_test.go:139`, `usageflow/helpers_test.go:77`, `journeyflow/helpers_test.go:93`.

Direction: move each to `wireapp`, `wiretest` or `rig`.

### 8. Core access left that P1014's bar names

"Old inside access deleted" does not hold for these:

- `defaultSizes` (finding 7) takes its expected value from the core's own `storage/model.DefaultPanelSizes`. A wrong
  default passes, and the helper breaks once the core is gone. `windowflow/studiowindows_test.go:80` takes
  `WindowModes.Default` the same way. Direction: write the expected values out.
- `tests/claude/stopgate_test.go:143` inserts a session through `repos.AdeSessionsRepo` into the running backend's
  database. SPEC row P1010 says so. Direction: start a real session as `adeflow` does, or keep it as a named exception
  with its end phase.

### 9. Two checks became weaker than the SPEC rows need

- `adeflow/calls_test.go:39`: `grantArgs` sets `SpawnAgents: true` on each grant. No flow test through it can see a step
  agent get `agent.spawn` against the setting. The unit test in `internal/agentmcp/mcp_test.go:645` covers the tool list
  only, not that `launches.go:449` passes the setting on. Direction: set it from the role, and true only where a test is
  about it.
- `adeflow/stopgate_test.go`, `stepEvents`: drops spawn and Kira-actor events before the contract compare. An extra event
  by Kira goes unseen. Direction: drop only the kinds the new setup adds.

### 10. `seedBlockedPush` panics

`adeflow/hostoffline_test.go:41` uses `panic(err)`. A failure there ends the package run and hides the other tests'
results. Commit `e0db37ca14` removed that same effect elsewhere. Direction: `t.Fatal`.

## No finding

- Review 1 findings 1, 2, 3, 5 to 10, 12 and 13 are fixed, read in source. 4, 11 and 14 are fixed but for the parts above.
- Event loops: no type assertion on a decoded event is left in Session 1's packages, so no loop passes by skipping all.
- `notifyflow` "no notification" checks are real: with focus, tab and cooldown suppression off, 5 tests fail.
- `appflow` `TestQuitConfirm` and `TestQuitWithoutLiveWorkAsksNothing` are real: with the live-work gate off the first
  fails, with the quit always allowed at least the second does.
- `TestReviewWindowAgentTransfer`: the moves still go through `OpenReviewWindow`, close and claim. Only the last case uses
  a new terminal in place of `Reown`, and it still checks that the close hands it home.
- The fields P1008 names as not caught (audit `StepName` and `Summary`, prepare's `Next`, change-request `Ref`, reply
  counting): the old tests hold no stronger check of them, so the conversion lost nothing.
- Security: the `Test` service and its fakes stay behind the `kiratest` build. No new product seam.
- Performance: no product path got slower. Test time moved to process starts, as planned.
- Left unchecked: P1010's note that `windowflow` stays green on a reveal sent to a wrong window (`notifyflow` catches it).
