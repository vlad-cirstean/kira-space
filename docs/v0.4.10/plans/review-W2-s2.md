# Review 2, wave 2, session 2: P1011, P1012 and P1013

Base `5c64d52c44` (tip of the previous review of this area), tip `ba43530ad7`. Covers the 15 converted flow packages,
the 5 test files of `internal/hosts/dockerhost`, the CI shards of `dbmcpflow`, the fixes of review 1 (`33ad3d7e40`,
`4073b3e4c7`), and duplicates between these flows and those of P1008 to P1010.

All findings come from reading source against the file before conversion. Nothing was built or run. Paths starting with
`flows/` are in `apps/kira-space/internal/`.

**0 important, 7 minor.**

## Important

None.

## Minor

### 1. `TestOpIDs` no longer runs an `execute`

`flows/dbmcpflow/ids_test.go:28`. The test ran `Router.Execute` with no op id and asserted its row. It now runs a
disconnect, and still fails with `no op row for an id-less Execute`. Same message text, so `flows:compare` reports
nothing, and no exempt line names the change. `Test.ExecuteWithoutOpID` was added for this test; only `wireapp`'s own
tests call it.

Failure: id-less `execute` stops minting an id. This flow stays green. Only the harness test
`TestEffectExecuteWithoutOpID` notices.

Direction: run the statement through `Test.ExecuteWithoutOpID`, wait for the `execute` row.

### 2. `refresh` of `DockerService.Status` has no flow check left

`flows/dockerflow/status_test.go:22`. Every case restarts the backend before it asks with `Refresh: true`, so no client
is cached and the flag changes nothing. No other flow calls `Status`. The plan accepts this because a user cannot change
the environment of a running app. Refresh also forgets the Docker CLI's current context (`internal/docker/manager.go:178`),
and a user can change that. `TestContexts` covers only a context chosen in the app.

Failure: P1026 port ignores `refresh`. User runs `docker context use` in a terminal, presses Retry, and the app keeps the
old engine. All flows pass.

Direction: one case that changes the CLI context in `app.Home` with the app running, then asks with and without `Refresh`.

### 3. Workaround for a panic that is gone

`flows/dockerflow/status_test.go:26`. The comment says the generated client panics, so the test calls the method by name.
`api.DockerService.Status` now returns its error. The comment is false and the call skips the typed client.

Direction: call `app.W.Docker.Status`, drop the comment.

### 4. Five copies of `newApp` that the harness made needless

`flows/gitflow/helpers_test.go:32`, `flows/githostflow/host_test.go:52`, `flows/repoflow/helpers_test.go:22`,
`flows/reviewflow/helpers_test.go:25`, `flows/adeflow/shared_test.go:36`. Same body: `wireapp.New`, then `t.Setenv` of
`app.Env()`. Its stated reason is the machine's git config. `rig.Main` now isolates git for the whole test process
(`flowharness/rig/main.go`, `isolateGit`), and all five packages use it.

Failure: a new package has two ways to get a clean git, and a test that skips `newApp` looks wrong when it is not.
`t.Setenv` also rules out `t.Parallel` in these packages.

Direction: use `wireapp.New`. First check that no test there needs the app's `HOME` or `PATH` in its own process. If one
does, keep a single `wireapp` option for it.

### 5. Five hand-written readers of terminal output beside `App.TerminalOutput`

`flows/adeflow/shared_tools_test.go:692`, `flows/adeflow/reviewagent_test.go:260`, `flows/termflow/terminal_test.go:35`,
`flows/windowflow/studiowindows_test.go:54`, `flows/mobileflow/terminal_test.go:183`. Each decodes `terminal.Event` and
joins the base64 data by hand. `wireapp/output.go` does this; only `dockerflow` and `termflow/helpers_test.go` use it.
Mobile's copy takes no window, so it needs the window key or an "any window" value.

Failure: a change of the event (split data, other encoding) must be made six times. All copies drop the decode error.

Direction: call `App.TerminalOutput` and report its decode error there. Files of Session 1.

### 6. Same helper in several converted packages

Older than this chapter, but every copy was rewritten for `wireapp` in this wave, which now gives them one place.

| Helper | Copies |
|---|---|
| `dbBytes` (bytes of `kira.db*`, for secret leak checks) | `apiflow/helpers_test.go:96`, `grpcflow/helpers_test.go:156`, `httpflow/helpers_test.go:85` |
| `waitOp` (finished op row by id) | `apiflow/helpers_test.go:66`, `grpcflow/helpers_test.go:92`, `httpflow/helpers_test.go:64` |
| `waitUntil` (`testx.WaitUntil` with a name) | `dockerflow/helpers_test.go:123`, `grpcflow/helpers_test.go:112`, `httpflow/helpers_test.go:138` |
| `repoWire` | `repoflow/configfile_test.go:23`, `configsyncflow/repos_test.go:50` |
| `cloneWithMain` | `adeflow`, `appflow`, `harnessflow`, `journeyflow`, `notifyflow` |
| `importRepo` | `adeflow`, `appflow`, `claudeflow`, `journeyflow`, `notifyflow` |

Failure: the database file gets another name in P1018 and one `dbBytes` is missed. That copy fails loud, as it demands at
least one file. A file added beside `kira.db` is the silent case: each leak check must learn of it alone.

Direction: move `dbBytes`, `waitOp`, `repoWire`, `importRepo` and `cloneWithMain` to `wireapp`, beside `StartAgent`.
`primitives.md` row "Flow test over the wire" names them. No guard family: `families.ts` has none for flow helpers, and
one row is enough.

### 7. Two tree path encoders with different rules, and shard docs left behind

- `flows/dbmcpflow/literals_test.go:12` (`encodePath`) uses `url.PathEscape`. The app and `flows/dbflow/helpers_test.go:117`
  (`nodePath`) follow `encodeURIComponent`. `PathEscape` leaves `:`, `&`, `=`, `+`, `$` and `@` as they are. Failure:
  such a name still decodes, but a test that compares or looks up the path as text holds a spelling the app never
  writes. Names used today are plain. Direction: one encoder in the harness, with `nodePath`'s rule.
- `docs/DEV_ENVIRONMENT.md:687` and `docs/architecture/testing.md:57` still list container shards as `adapters` and
  `other`, with CI running `other`. `8d93fc2fe5` added `dbmcpflow1` and `dbmcpflow2`. Failure: a local run of
  `containers/other`, as the docs say, skips all `dbmcpflow` tests. Direction: name both shards.

## Checked, nothing found

- Fixes of review 1: all seven findings are addressed.
- Declared weaker checks: each does what its plan or exempt line says. `TestRepoConfigFile` compares with a snapshot, and
  the contract `git-repo-settings` holds the default values. Script references that the repository store serves are
  covered by `adeflow` `TestRepoScriptDeployedShaRun` and the prepare script tests.
- "Popup withdrawn" in `TestCredentialRoutes` and `TestDbMcpApprovalRoutes` reads the history of clears. The prompt router
  clears only a shown notice, so an early clear cannot satisfy it.
- `Test.FollowChecks` keeps the repository entry until quit, as the old test did by hand.
- Config sync rollback and recovery tests now fail a real write and kill the real process. They are stronger.
- `tests/contract` is unchanged between base and tip.
- Shards: each test name lands in exactly one slice, and `--check` still ties packages to shards. In the last green PR run
  (v0.4.9) the job's other container step took 3 min 7 s and the matrix 3 min 26 s, so two slices at their full 7 minutes
  still fit 30 minutes. Real times of the new shards are unknown until CI runs.
