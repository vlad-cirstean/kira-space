# Requests, wave 2

One section per session, append only.

## Session 1

- Commit H changes shapes P1007 froze: `testopts.Limits` gains `notifyCooldownMs` and `mcpListTtlMs`, `testopts.Agents`
  gains `claudeSystemPaths`, `testdoc` checks them and `kira-headless` reads them. A test backend finds the agent CLIs on
  `PATH` only, unless that field names more.
- `wireapp` has the whole of `apiseed.go`, so P1012 ports none of it. A seeded binding is a string (`BindingOff`,
  `BindingActive`).
- A window closed without the handshake is `WindowMgr.Vanish`; there is no `Drop`.

## Session 2

- `TestOpIDs` cannot run an Execute with no op id: the engine stream refuses it (`opId is required`), and every Go
  caller of `Router.Execute` passes one. The test now checks the minted id on a disconnect row. A `testseam` call
  running `Router.Execute` with an empty id would restore the original path.
- Not blocking. Git commands a test runs itself (`rig.Repo`) read the machine's git config: `wireapp` sets no environment
  in the test process, as `flowharness` did. A global `commit.gpgsign` changes commit ids and breaks contracts. `gitflow`
  sets `app.Env()` with `t.Setenv` after `New` (`newApp`). A hermetic git environment in `rig` would cover every package.
- Not blocking (accepted by Session 1): generated `DockerService.Status` should return its error instead of panicking.
- **Blocks P1011, P1012 and P1013 from Done.** After the join `check:phase 33ad3d7e40` is red on `lint:dead:go` only:
  the converted flows were the last users of parts of the old harness. Dead: `MutateWire`, `BootGen.Bump`,
  `BootGen.Probe`, `SilentAccepting`, the `wiretest` package, and the options `WithChangeRequestSync`,
  `WithWindowFocus`, `WithDockerOptions`, `WithApprovalHeldCaps`, `WithApprovalTimeout`, `WithFakeDocker`.
  `WithFakeDocker` is still used by `tests/claude/exec_bench_test.go` (nested module, not seen by the root pass), so
  it goes only with P1010's conversion of that module. `docker.WithRestoreTiming` and `docker.WithBootProbe` are not
  dead: `testseam/testbackend` calls them, but `deadcode` runs without the `kiratest` tag, so
  `scripts/checks/deadcode.ts` needs a pass with that tag. All these files are Session 1's; nothing was changed.

## P1009 writer

- `Test.StartOperation({taskId, category, kind, subject, trigger, module})` returning the op id, starting an op on the app's log
  whose cancel finishes it as cancelled. `adeflow/spaceops_test.go` stays on the old harness until then: a fake git can hold
  only `worktree add` and `remove`, and no real held op records kind `fetch`, subject `origin`, trigger `mcp` with no repo.

## Harness seams

- `Test.StartOperation(testseam.StartOperationArgs{TaskID, Category, Kind, Subject, Trigger, Module})` returns
  `StartOperationResult{OpID}`: a running, cancellable op on the app's log. `adeflow/spaceops_test.go` is on the wire
  harness.
- `Test.ExecuteWithoutOpID(testseam.ExecuteWithoutOpIDArgs{ConnectionID, Statements})` runs statements under no op id.
  The engine stream refuses such a request (`opId is required`), so no raw stream call can do it.
- `rig.Main` isolates git for the test process: its own global configuration, no system one, and none of the
  variables `loginshell.ScrubGitEnv` drops. Builds keep the environment from before.
- The typed `DockerService.Status` returns `(docker.Status, error)` (`addedError` in `cmd/genwire`). Other typed
  methods whose bound method has no error still panic on a failed call.

## Stream B

- Seeds built by the test process (`rig.gitEnv`, `os.Environ()`) read the developer's global git config. With
  `commit.gpgsign=true` the mobile SHA contracts drift locally; run with `GIT_CONFIG_GLOBAL=/dev/null`. The old
  harness isolated it.
- A shell refusal of `shortcut.register` reaches `HotkeyState.Reason` as the wire error's JSON text
  (`internal/shell/hotkey.go` takes `err.Error()`). Product follow-up; the flow test unwraps it.
- `notifysink/wire.go` answers the notify host calls. `wireapp` has no geometry seeding helper, and
  `WithUpdateChecker` takes no asset.

## Session 1, join

- The old `flowharness` root, `flowharness/fakehost` and `bridge/channeltypes/check.go` are deleted. `wiretest` stays: the
  converted tests use it. `lint:dead:go` is green, with a `kiratest` pass in `scripts/checks/deadcode.ts`.
- A typed `api` method with no error result now ends its test with `t.Fatal` (`api.Caller` has `Broke`). A panic ended the
  package run, and the empty backend run reported every later test as not finished.
- `wireapp` has `App.TerminalOutput` and `ErrorFields`.
- `TestOpIDs` can use `Test.ExecuteWithoutOpID` to run a statement with no op id.
