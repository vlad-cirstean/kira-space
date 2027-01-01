# Review 1, wave 1, session 1: P1001, P1002 and P1003

Base `59bf798946` (merge-base with `origin/main`), tip `5c64d52c44`. Area: P1001 (wire harness, measuring and compare
tools), P1002 (options document, `Test` calls, packaging check), P1003 (Rust backend base, router, `serve`, crate rules).
P1004 to P1006 are not covered.

All findings come from reading source. Nothing was built or run. Requests in finding 4 are read from the plans P1008 to
P1013, which are later than the tip, some still on stream branches.

Shortened paths: `internal/`, `tools/` and `cmd/` are in `apps/kira-space/`, except `internal/sidecar`, which is at the
root. `kira-*` crates are in `apps/kira-space-gpui/crates/`.

## Important

### 1. A cancelled call is never answered by the Rust server

`kira-backend/src/server.rs:125` (`Shared::cancel`) removes the call and aborts its job. `settle` never runs, so no
`result` or `error` leaves. The Go client waits for that answer: `internal/sidecar/client/client.go:226` sends `cancel`,
then loops until an answer or the end of the connection. The Go server always answers. The existing test
`a_dropped_call_is_cancelled_behind_the_pipes` uses the Rust client, which does not wait, so it cannot see this.

Failure: on Rust, each flow test whose call context ends hangs until the harness gives the backend up as stuck, then
fails. `Clock.BlockUntil` (`flowharness/wireapp/testcalls.go:35`) hits it on every `false` result.

Direction: answer a cancelled call exactly once, with what the backend returned or `E_CANCELLED`. Exactly once matters:
the Go client treats an answer with an unknown id as a protocol breach. Test it from the Go client.

### 2. A service that fails or is abandoned in `start` keeps its token

`kira-service/src/backend.rs:256` (`start_services`). Service and token enter `started` only after `start` returned `Ok`.
On an error, a panic or an abandoned start, nothing cancels `token` or `root`, and `stop` of that service is not called.
`stop_all` cancels only tokens in `started`, then waits for `spawner.tasks`.

Failure: a service spawns a task with `ctx.spawn`, then fails later in `start`. Its task waits on a token nobody cancels.
Stop uses up the rest of its 30 s, logs "tasks still running" and drops the task in the middle of its work. A failed
start, which the user sees as a launch failure, takes 30 s to end.

Direction: cancel the service's token on every path out of `start` that is no success, and say in `Service` whether
`stop` is called after a failed `start`.

### 3. Host calls of the Rust server have no cancel

`kira-backend/src/server.rs:279` (`RemoteHost::call_raw`) blocks its thread until the client answers or the connection
ends. It takes no token and never sends `cancel` on the host lane. The Go side does (`internal/sidecar/hostcalls.go`).

Failure: `TestHeldCodeHostCancel` holds a fake code host until the backend gives up. On Rust that never happens.
It cannot leave `pending-rust.txt`, and the chapter ends with that list empty. Each abandoned call keeps one thread and
one `pending` entry until the connection ends. The app's own host calls, such as a dialog, have the same gap at stop.

Direction: pass the caller's token, send `cancel` when it ends, drop the `pending` entry. Settle this before the trait
`HostCalls` has more users.

### 4. Harness is about to freeze without what the next phases need

Plans P1008 to P1013 ask for additions, which `requests-W1.md` does not hold. None is at the tip. From P1011: "If 1 is
refused, those two tests stay unconverted and the phase is not Done". P1012 says its two "must land before wave 2
starts".

| Needed | Asked by | Without it |
|---|---|---|
| Window reported `closed` with no handshake (`Drop` in P1011, `Vanish` in P1010: one thing, two names) | P1010, P1011 | No test reaches "no window open" |
| Lookup of `claude` and `opencode` limited to `PATH`: clear the system paths in `testbackend` | P1010, P1011 | A CLI installed on the machine leaks into a test |
| `limits.notifyCooldownMs`, `limits.mcpListTtlMs` | P1010 | Package variables are set in the test process and change nothing, with no error |
| Seeds of API and environment files | P1008 to P1012 | A copy per package |
| `WaitMetrics`, `CheckMetricsTotals` | P1010, P1012 | As above |
| `StartAgent`, `LaunchAgentOn`, `OpenLaunch`, `OpenAgent`, `OpenWindow`, `FirstWindow`, `SeedWindows`, runner `Update` | P1008 to P1010, P1013 | As above |
| `Test.Counts`, `App.Pid`, `Test.HoldConfigSyncWrite` | P1013 | Six tests check less than today |
| `RequestQuit` clears `expected` after a cancelled quit | P1010 | A crash after "Cancel" passes the test |
| `rig.Snapshot` keeps file modes (`rig/snapshot.go:48`, restores all as 0644) | `requests-W1.md`, P1018 | An upgrade test cannot see a lost key file mode |

Direction: options and `Test` calls first, since they change the document, both readers and the seam table. Take them in
this fix round. Helpers alone may land later if P1007 states that additive helpers need no request.

### 5. `flowcompare empty` reports no findings for a run that broke off

`tools/flowcompare/empty.go:7` (`checkPasses`) looks only at tests with a result. `run.broken` is filled and not read,
and declared tests are not compared, as `checkPending` does. `runTests` (`run.go:74`) passes no `-timeout`, so the
10 minute default of `go test` applies. It errors only when not one test of a package ran.

Failure: a test panics, or the package runs over 10 minutes because tests wait for events that never come. All tests
after it have no result. The command prints "no findings", and a converted test that checks nothing counts as proven.
P1008 to P1013 use this command as that proof.

Direction: report each declared test without a result, and a broken package with no failing test, as `pending` does. Set
a timeout that fits the largest package.

### 6. `flowcompare` does not see a converted test that now skips in the general suite

`tools/flowcompare/facts.go:282` counts a skip only for `flowharness.Complete` and `testx.Skip*`. The function behind it
is `flowtest.Complete`. `wireapp` has no `Complete`, and a converted test may not import `flowharness`, so it calls
`flowtest.Complete`, which counts nothing. 21 calls are at stake now.

Failure: a converter gates a slow test with `flowtest.Complete(t)`. It no longer runs in PR CI, and `flows:compare` is
green. P1001 plan point 4 says a new skip fails.

Direction: count `Complete` of `flowtest`, `flowharness` and `wireapp` alike. Add the case to `testdata`.

## Minor

### 7. `KillDuring` can kill before the request leaves

`flowharness/wireapp/lifecycle.go:243`. The hook runs in the client's tap, which is called before the write
(`internal/sidecar/client/client.go:204`). It fires on the first outbound call of anyone, such as a flush answer, not on
the one `call` makes. The comment says "once call's first request left".

Failure: an interrupted write test passes although the backend never got the write.

Direction: fire after the write and match the method. Where a test needs the work begun, it needs a hold, not this.

### 8. Waits on the data stream hang when the backend ends

`flowharness/wirestream/data.go:197`, `:299`, `:455` (`ReadFire`, `ExecuteFire`, `DownloadFire`) receive from `reply` with
no limit. The read loop ends on a closed connection without telling its waiters. `send` has a limit, but sits out 60 s.
In process the connection never ended. Over the wire, `Kill`, `KillDuring` and a crash end it.

Failure: a read in flight while the test kills the backend hangs until `go test` panics, and the test report names
another cause. Git streams wait 60 s in the same case.

Direction: close all waiters with the connection's error.

### 9. An oversized stream message from a Rust service ends the connection

`kira-backend/src/server.rs:170` passes each message to `Outbound::stream` (`outbound.rs:138`), which has no size check.
`ServerStream::send` (`kira-service/src/stream.rs:22`) has none either. `Sink` checks only the other way. Go refuses it
in `Stream.Send` (`internal/sidecar/stream.go:117`).

Failure: one engine page over 64 MiB or graph frame over 32 MiB makes the client's `Reassembler` fail. All calls and
windows lose the backend, where Go fails one send.

Direction: check `lane_limit` in `ServerStream::send` and return `TooLarge`.

### 10. Stop budget of the data program equals the whole budget

`kira-service/src/backend.rs:414` with `kira-backend/src/sidecar/mod.rs:37`. `program.shutdown` waits up to 30 s, then
kills. `stop_all` has 30 s in all, and start and calls come first. So the wait for the program always ends before the kill
does. What is left for each Rust service and for tasks is 100 ms.

Failure: the Go program hangs in its stop. Rust services get 100 ms to save, and the Go program is left behind, holding
the lock on the home. Next start finds it locked.

Direction: give the program a grace below the whole budget with a part kept for the Rust services, or stop both at once.

### 11. Failures of tasks and starts are logged without a reason

`kira-service/src/error.rs:64` turns any error into text in `message` and keeps no cause. `ctx.rs:130` and
`backend.rs:269` log `code` and `cause` only. Report failures (`backend.rs:312`, `:317`) log the code only.

Failure: a task ends on an I/O error through `?`. The log says `code=E_INTERNAL cause=""`.

Direction: keep the error as `cause` in `From`. Message text stays out of the log, as the rule says.

### 12. Messages sent right before a stream closes can be lost

`kira-service/src/stream.rs:52`. `close` drops the queue's sender and cancels the handler's token at the same moment. A
handler that selects on its token stops with up to 64 messages unread. Go hands out what is queued first.

Direction: cancel the token once the queue is empty, or state in `ServerStream` that a handler reads to `None`.

### 13. No route for `test.*` host calls into an assembled backend

`kira-headless/src/main.rs` builds services and seams, then calls `serve`. `RemoteHost::call_raw` exists only after that,
and `HostCalls` lists the app's calls only. `kira-assembly` takes its seams before both.

Failure: the first port phase with a fake (clock, code host, runner) must change the assembly options or add its own
late-bound slot. Several sessions would each do it.

Direction: one late-bound handle in `kira-headless`, made here, before the router freezes.

### 14. Smaller items

- `kira-service/src/backend.rs:37`: `ENGINE_LIMIT` and `GRAPH_LIMIT` repeat `lane_limit` of `kira-backend/src/backend.rs:23`.
- `kira-service/src/backend.rs:666`: `serve_host` stores the `HostCalls` and no stop releases them, as `Sidecar` does. A
  host that holds the backend handle then keeps both alive.
- `internal/testseam/testbackend/service.go:299`: `SetExec` writes `DbMcp.ExecTimeCapScale` with no lock while calls read
  it. P1011 plans a run with `-race`.
- `internal/testseam/testbackend/service.go:362`: `follow` holds `b.mu` over `Registry().Acquire`. A slow acquire blocks
  `Release` and the release at teardown.
- `docs/architecture/primitives.md`: two rows for one seam, "Backend task (Rust)" and "Backend task in Rust", both with
  family `backend-task`.
- `scripts/dedup/families.ts`, family `backend-task`: matches only `tokio::spawn` by full path. `use tokio::task` with
  `task::spawn`, `JoinSet` and `std::thread::spawn` in a service crate pass.

## No finding

- Security: options document and `Test` calls are behind tag `kiratest`. Hooks of the normal build are empty.
  `verify-packaging.sh` checks both the packages linked and the built files, with a self-test. Door names are refused for
  the app at the router, in `genwire` and in registration. A panic fails one call and logs no value.
- Options readers, Go and Rust: both refuse unknown fields, a wrong version and a bad document before storage opens.
- Order of events and results in `Pump`, `Call::after`, the relay and `serve`: sound.
- `internal/sidecar`: the split of `Reassembler`, `Inbox` and `Writer` keeps its behaviour. Close order, tap and end of
  the Go client are sound.
- `wireapp` process handling: generations, stale events, restart, revive, output after a crash.
- `genwire`: refuses generic types, own JSON without a hand copy, duplicate names and services named `Door*`.
- Crate rules in `scripts/checks/crates.ts` walk the whole graph, dev-dependencies of the crate itself included.
- Performance: no finding beyond 2, 3 and 10.
- Duplication, checked by `primitives.md`, `families.ts` and `codegraph_explore`: none beyond 14. `wirestream`, `rig` and
  the fakes replaced the old harness's bodies, which now wrap them. `wiretypes` is a copy by design, exempt as E4.
  `ipcfixture` also decodes pages, into the phone fixture shape. It is older than this chapter and untouched by it.
