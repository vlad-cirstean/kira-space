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
