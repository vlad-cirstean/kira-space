# Review P1025: runner client and runner test suite

- Base: `50a33d650b`, parent of `42cc90e801`, first P1025 commit. Earlier `suitepeer` commits `66b6c1966a`,
  `52fecc94c6` read as well.
- Tip: `c742ced3b3`.
- Commits: `42cc90e801`, `6f784d26a2`, `609bc610de`, `818805644f`, `acfbae6020`, `a0dbd799bf`, `cca1ab2f14` (shared),
  `7aa26fceca`, `bc57a67e6f`, `2eb3bb2bdd`, `99d3eab84e`, `a8bd41c8ab`, `b9c161d2fb`, `97d5e4fc8f`, `e8f9f3252b`,
  `de9597785b`, `cc1d50c030`, `857f843e44`, `791aee5b8c`, `28965df49d`, `06220be2d9`, `1403aaee5c`, `11bbcf623e`,
  `c742ced3b3`. Related: `c76cdcb767`, `7dbe58d602`, `5a46bf7f0d`, and dependency commits `062f3a3094`, `827cf25c2d`,
  `0aaa504ad4`. Commits of P1016, P1022, P1027 and P1028 lie between; not reviewed here.
- Scope: `kira-runner-client`, `kira-runner-testkit`, `kira-process` `detach`, `stream` and `forward`, `kira-files`
  layer, `internal/runner/runnertest/suitepeer`, Go `StopAll` exit wait.
- Method: Rust read beside Go `internal/runner/{client,runnertest,daemon,journal}`, each ported test compared assertion
  by assertion, owners through CodeGraph. Nothing built, linted or tested. Scenarios come from reading, none was
  reproduced. Two standalone simulations of the torn-tail junk, outside the tree.
- Not read in full: coremap ledger and architecture doc changes, licence lists.
- Count: 1 important, 6 minor.

Rust paths are under `apps/kira-space-gpui/crates/`, Go paths under `internal/runner/`, unless they start with another
root folder.

## Important

### I1. A dropped `stop_all(exit)` turns reconnect off for good

`kira-runner-client/src/client.rs:467-482`, read at `client.rs:366`; Go `client/client.go:252-259`

`stop_all(grace, true)` sets `leaving`. Only a returned error resets it. In Rust a caller gives up by dropping the
future, and then no arm runs. Go's caller gives up by `ctx`; `StopAll` returns the error and resets `leaving`.

Scenario: ssh host, network stalls. User picks "stop all and exit", the caller's time limit drops the future, or its
window closes. The request never reached the daemon. The link then dies. `run` sees `leaving`, breaks, sets `Closed` and
ends every session with `Error::Closed`. Daemon and agents still run, but this client never redials. Go redials and the
sessions resume.

`tests/scripted.rs` has no such case.

Fix direction: drop guard that resets `leaving` unless the call ended with `Ok` or `LinkLost`. One scripted test: drop
the future, cut the link, client reconnects.

## Minor

### M1. Redial waits for every peer handler

`kira-runner-client/src/conn.rs:573-574`, `client.rs:354-365`, `mcp.rs:33`

After a link ends, `run` awaits the old link, and that awaits each peer handler. Go never waits for them. Handlers get a
cancelled token, but `serve_mcp` connects with a 5 s limit that ignores it (Go: `DialContext(ctx)`), and a `git
upload-pack` that ignores SIGTERM runs out its grace.

Scenario: MCP connect to an address that drops packets, link lost in that moment. All sessions of the host stay
without a link for up to 5 s. `state()` still says `Connected` meanwhile, since `Reconnecting` is set after the join
(`client.rs:369`), while calls find no connection.

Fix direction: select on `cancel` around the connect; set `Reconnecting` before the join.

### M2. Start timeout loses the dial error

`kira-runner-client/src/daemon.rs:84-111`

`timeout_at(ends_at, polled)` drops `polled` at the deadline, nearly always inside its 25 ms sleep. The branch at `:94`
that returns the last error almost never runs. Message is then "runner daemon not reachable in 10s: timed out". Go
reports the last connect error.

Scenario: socket exists but is not accessible, or the daemon dies at start. User and log see "timed out" instead of
"permission denied" or "no such file".

Fix direction: keep the last error outside the loop and return it on timeout.

### M3. Refusal racing `close()` ends as `Failed`

`kira-runner-client/src/client.rs:311-314`

`close()` during a handshake that the daemon refuses: `connect` returns the refusal, state becomes `Failed` and sessions
end with it. Go ends `Closed`. Scenario: user closes the host while an outdated daemon refuses; a closed host shows a
failure.

Fix direction: in the error arm, break when `shared.cancel` is cancelled.

### M4. Second Go builder in the journal test

`kira-runner-journal/tests/folders.rs:221-232`; owner `kira-runner-testkit/src/gobuild.rs:36`

`docs/architecture/primitives.md:246`: "never a second Go builder or fault link". `peer()` builds `muxpeer` itself. It
predates `gobuild.rs`, and `kira-runner-proto`'s tests already include that file by path; this one was left out. It
ignores `KIRA_REFERENCE_DIR`.

Scenario: Go runner leaves this tree. Suites with `KIRA_REFERENCE_DIR` set go on, this test fails to build `muxpeer`.

`kira-backend/src/testkit.rs:50` (build tags) and `kira-headless/tests/program.rs:101` (own driver) build other programs,
older than `gobuild.rs`, and are outside the runner row. No `families.ts` guard covers the pattern.

Fix direction: include `gobuild.rs` by path as `kira-runner-proto` does. Guard on `"go"` with `"build"` in Rust, those
two files excepted.

### M5. Go: an exit before a trailing gap is not found

`daemon/manager.go:203-222`, called at `:190`; `journal/session.go:89-97`. Older than this phase.

`journaledExit` looks at the newest record only. Exit append fsyncs the events log, not the output log. Power loss
after the exit record, before `session.json` says exited, can leave a corrupt output tail. `OpenSession` appends a gap
after the exit. `journaledExit` sees the gap, and `reopen` appends a second exit with `Lost`.

Scenario: agent ended with code 0, host loses power. Client applies exit 0, gap, exit lost; consumers keep the last exit
(`apps/kira-space/internal/agentrunner/host.go` `Apply`, `runs.go` `lineFeed.Apply`), so a finished run shows as lost.
Breaks "nothing lands after it" (`daemon/session.go`, `ended`).

Fix direction: search back past trailing gaps. Rust daemon port must not copy the present form.

### M6. Go `TestChaosTornTail` is stricter than recovery

`runnertest/chaos_journal_test.go:194-220`, `:249-259`; Rust `kira-runner-testkit/tests/desk/chaos_journal.rs:246-270`

See the verdict below. Go's check forbids any record after the exit; Rust's permits exactly one gap. Scenario: someone
runs the Go suite with their own `KIRA_CHAOS_SEED` and gets a false failure in about 1 of 70 seeds.

Fix direction: give Go the Rust rule, or leave it if the Go suite goes away with this chapter. Rust needs no change.

## Torn tail: real bug or test fault

Test fault. Recovery does what `docs/architecture/runner.md` says.

- `tearTail` case 1 appends 1 to 30 random bytes after the last record. `scan` (`journal/log.go`) reads them as a
  record. Mostly the length runs past the end: torn tail, cut silently. When the first length is 0 or 1, or so small
  that the record ends inside the junk, it is a bad record that is not at the end: `Corrupt`. `OpenSession` then appends
  a gap, with a seq after the exit.
- Cut and flip cases cannot put a gap after the exit by themselves; they damage the exit record.
- Rate: about 1.4 % of seeds.
- Go is not flaky with its default seeds. They are a fixed list of 32, and nothing draws from `r` before `tearTail`.
  Simulated with Go's own generator: five of the 32 draw junk, all five are plain torn tails. Only another
  `KIRA_CHAOS_SEED` reaches the gap. A failure seen with default seeds has another cause and needs its log.
- Rust draws from another generator, so its 32 seeds reach the gap. Its relaxed check is right: lines stay a prefix,
  second recovery changes nothing, at most one gap follows the exit.
- A process crash does not leave such bytes after a synced exit record. Nearest real state is M5.

## Checked and found sound

- Order: handler, store, last seq, then ack (every 64 records or when nothing is buffered). Repaint flag, one pump per
  session, attach generation, drop guards on requests.
- Ported tests: files, git, routed, mcp, stop, stdio, launcher, model (11 corpus files and proptest), soak and all chaos
  groups keep Go's assertions, limits, 32 seeds and the "fired" counts per fault kind. Two differences: M6, and the
  launcher test asks only for a non-empty version where Go compares with its stand-in.
- Secrets: client log calls hold id, kind, transport, state and code only. `logs_hold_no_secret` covers it. No token or
  environment value reaches an error text that was read.
- Detached start: own session, null stdio, no kill on drop, reaped by the runtime. Launcher install: 0700 folder,
  symlink refused. Git handler serves `upload-pack` only. ssh and docker run through their CLIs; no credential is read.
- `kira-process::stream`: back pressure, tail after the grace, stderr drained while nobody reads.
- Performance: one driver future, no task started by either crate's `src`, no polling on the steady path.
- `primitives.md` rows and the `runner-client` family name their owners.
