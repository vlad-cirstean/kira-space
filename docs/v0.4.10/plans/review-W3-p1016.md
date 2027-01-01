# Review W3: P1016 (Go data program, Parts A and B)

- Base: `ab6a325db5`, parent of `88cf5c3780`, first P1016 code commit. Plan's own base: `9efefa931a`.
- Tip: `c5ff409447`.
- Part A: `88cf5c3780`, `b31b179106`, `a16e81fd6d`, `18d3148398`, `b42c0bb4c8`, `30a12ebee3`, `ab480d739a`, `c64a3afb49`.
- Part B: `9ad6c359ae`, `2e29a8a7cf`, `d5126b7973`, `342c9ef562`, `c89df05dd0`, `1c96e90a5b`, `c5ff409447`.
- Docs: `554fd46335`, `805c5cdd0a`, `27975c8aab`, `d949d62f45`. Commits of other phases lie between the parts.
- Scope: `cmd/kira-data`, `doorwire`, `datastore`, `block` assembly, `dbmcp/doors.go`, `testseam/splitblock`, root
  `internal/sidecar` and `internal/secrets` changes. Rust side of the seam: `kira-backend`, `kira-service`,
  `kira-svc-secrets`.
- Method: both sides read, callers through CodeGraph. Nothing built, linted or run. Scenarios come from reading, none
  was reproduced.
- Not read in full: `program_test.go`, `doorpeer/callin.go`, `cmd/genwire` and `wirerecord` changes.
- Count: 1 important, 5 minor.

Go paths are under `apps/kira-space/`, Rust paths under `apps/kira-space-gpui/crates/`, unless they start with another
root folder.

## Important

### I1. Rust ignores the cancel of a door call

`kira-backend/src/sidecar/mod.rs:304-336`, `kira-backend/src/host.rs:53-55`, `kira-service/src/door.rs:86-112`; sender
`internal/sidecar/hostcalls.go:57-59` (repo root)

Contract: "`ctx` ending cancels the other side. `Scripts.Wait`, `Git.Run`, `Auth.Authorize` and `Installer.Install` have
no time limit of their own" (`plans/P1004.md:68-69`), and "Cancel crosses both ways"
(`docs/architecture/data-program.md:10`).

Go sends `cancel`. `host_call` hands its `HostCancel` only to the desktop's `HostCalls::cancellable`.
`DoorCalls::answer` takes no cancel. `Answering::ctx` makes its token from the backend's, so only the end of the backend
cancels it. `Answering::call` then blocks an OS thread in `answer.recv()` until the handler ends.

Scenarios, once P1022 and the service phases register handlers:

- Agent runs `git push` through exec. User presses Stop, or the time cap passes. Go tells the agent the command was
  stopped. Rust's `DoorGit.Run` goes on, and the push lands on the remote.
- Agent waits on a script that runs for an hour. Each wait that reaches its limit leaves one thread and one task in
  Rust until the script ends. `dbmcp/doors.go:71` makes this the normal path: it ends the call, then asks `Run`.
- Reveal is given up by its caller: the `DoorAuth.Authorize` prompt stays open.

Split tests cannot show it: the Go stand-in cancels its handler. `kira-service/tests/door.rs` has no cancel test.

Fix direction: give `DoorCalls::answer` the `HostCancel`; `Answering::call` cancels the handler's token from it, as
`Inner::run` does for app calls. One test over the pipe: a cancelled door call ends its handler.

## Minor

### M1. Lock wait is shorter than the stop it waits for

`cmd/kira-data/start.go:34`, `internal/block/opforward.go:13`, `internal/mcphttp/mcphttp.go:24` (repo root),
`internal/block/block.go` `stopOnce`

`data.lock` is tried for 5 s. The program before frees it last, after up to 2 s for operation events, 5 s drain of the
session server, 5 s drain of the external server, then connections.

Scenario: core crashes while a task agent and an external client each have a long `run_query` open. The old program sees
the closed pipe and stops; the two drains take 5 s each. User reopens the app within about 4 s. Start gives up with
"another program holds this home's data", and that program refuses every call from then on. With one busy server the
wait is just long enough.

A normal quit is not affected: the core waits for the program and kills it at the end of its budget.

Fix direction: bound the whole stop and keep `lockWait` above that bound, or cancel running requests before the drain
when the core is gone.

### M2. A stopped git command loses its output over the pipe

`internal/dbmcp/doors.go` `doorGit.RunGit`, `internal/dbmcp/exec_git.go:80-83` and `:100`,
`internal/sidecar/hostcalls.go:57-59` (repo root)

In process, a cancelled `RunGit` returns after git died, with what it printed, and `stoppedResult` passes that to the
agent. Over the pipe `Server.Call` returns at the cancel with an empty outcome.

Scenario: a `git fetch` hits its time cap after printing `Permission denied` or a passphrase prompt on stderr. Before,
agent read the reason. With `kira-data` it reads only that the time ran out. `d5126b7973` fixed the same difference for
`Scripts.Wait`, not for git.

Fix direction: after a cancel, `DoorGit.Run` waits a short bounded time for the answer. Rust drops the answer of a
cancelled call today (`host_answer`), so decide it together with I1.

### M3. A failed Start leaves what it built running

`cmd/kira-data/start.go:120-128` and `:143-180`, `cmd/kira-data/block.go:19-37`

`buildBlock` returns on a failed `Settings.Get` or `Life.Start` without stopping the block. `boot` recovers a panic
the same way. `start` then closes the database and frees the lock only. `p.block` stays nil, so `stop` closes nothing
later. The program does not end itself after a failed Start.

Scenario: a panic in `ApiFiles.Start`, after `StartDbMcpIfEnabled` in `internal/block/doors.go:59-61`. The MCP server
keeps its port and answers agents over a closed database until the core ends the program. On the plain error path only
the goroutines of `connections.Start` stay.

Fix direction: `buildBlock` stops the surface on every way out that is not success, a panic included.

### M4. Two hand-written copies between `blockcore.Out` and `doorwire.Core`

`cmd/kira-data/block.go:56-63`, `internal/testseam/splitblock` `doorCore`

Both structs hold the same 15 fields with the same types. Only the place of `Events` differs (`blockcore.Out` first,
`doorwire.Core` last). `In` and `Block` already convert with a Go struct conversion, which fails to compile when they
differ. These copies do not.

Scenario: a 16th group is added to both structs and missed in `coreOut`. It compiles, and the block panics on a nil
interface at the first call, in `kira-data` only.

Fix direction: same field order, then `blockcore.Out(core)` and `doorwire.Core(out)`; drop both functions.

### M5. Settings cross the pipe several times per tool call, and nobody counted

`internal/bridge/dbmcp.go:268-307`, `internal/bridge/dbmcp_api.go:19`, `cmd/kira-data/block.go:26`,
`internal/block/block.go` `New`

Plan's risk table (`plans/P1016.md:406`) asks for a count of door calls in one MCP query, and settings kept in the block
above 5 ms. No count is recorded in plan, spec or docs. Each of `previewResponses`, `explainThreshold`, `execTool`,
`execUnknown`, `execReview` and the rule set reads all settings through a new door call, rules included. Start reads
them twice. In Rust each such call also starts a thread (`host_call`).

Fix direction: record the count, then decide. `Settings.Changed` already reaches the block, so a kept value is cheap.

## Checked, nothing found

- Key: never logged (boot and key panics print only the type, `LifeStart` and `StorageKey` have `LogValue`), bytes
  cleared after use, wrong length and bad base64 refused without quoting. Created only when `create` is set, never
  changed or deleted.
- Key route against Rust: states, base64 form and 32 bytes agree with `KeyAnswer` and `Key` in `kira-svc-secrets`.
  `HoldsSealed` counts an unreadable file as yes and takes no lock.
- Start order: other calls wait, second Start and late `DoorKey.Read` are refused, failed Start refuses every call with
  one error, quit during a prompt or a Start ends the program. Door calls are answered while Start is pending, both sides.
- `app.exit` of the data program: sent only after a quit message. Rust closes its pipe instead, so the desktop never
  gets a second one.
- Ownership: `kira-data` opens no `kira.db` and no `app.lock`. No Rust source names `data.db` or `data.lock`. Schema
  test compares `data.db` with `kira.db`; file mode 0600.
- Notices: order kept, `Door*` channels never reach a window.
- Duplication: `primitives.md` rows exist for the doors over a pipe, data file, program and block build.
  `families.ts` has no family for them and none is broken. No second frame loop, lock helper, migration runner or keychain
  reader.
- Spec: P1016 row is still Open without a Result. Left to the orchestrator.
