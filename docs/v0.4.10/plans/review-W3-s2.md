# Review W3, session 2: P1017 (runner protocol and journal in Rust)

- Base: `cd2db98632`, parent of `e9d6391667`, first P1017 commit. Protocol part starts after `eba3e73fe1`.
- Tip: `027308e46a`.
- Commits: `e9d6391667`, `00ed49b9da`, `539e580de8`, `6622d70bf5` (journal); `ea5c3577ad`, `11722e0b55`,
  `96071081ef`, `a93adbc207`, `116e648fe1`, `bcf0978d9e`, `9885718fed`, `22710d2b2f`, `b96ad877b4` (protocol).
- Scope: crates `kira-runner-proto` and `kira-runner-journal`, their Go recorders, guard, ledger and doc rows.
- Method: source read side by side with the Go packages and `xtaci/smux` v1.5.62. Nothing built, linted or run.
  Scenarios below come from reading, none was reproduced.
- Count: 1 important, 3 minor.

Paths below are under `apps/kira-space-gpui/crates/`.

## Important

### I1. A process link owned by a mux session can only be killed, never closed

`kira-runner-proto/src/mux/session.rs:51-82`, `src/handshake.rs:98-112`, `src/transport/process.rs:102-130`

`Session::client` takes the link by value and the driver drops it when the session ends. `ByteStream::close`
is then out of reach: no method of `Session`, and no end path of the driver, calls it. Dropping `ProcessStream`
drops its `DropGuard`, which cancels with `Kill::Now`: SIGKILL to the whole group at once.
`client_handshake` drops the link the same way on failure.

Go ends the link in order. `smux.Session.Close` calls `procLink.Close` (`internal/runner/transport/procstdio.go:102`):
end stdin, wait up to 2 s, then kill. Go's client does so after a failed handshake too (`client/conn.go:77`).

Scenario: desktop runs over `docker exec -i … --stdio` or ssh. User types, then quits, or the client sends `Ack`
or `Detach` and closes. Stream flush returns once the bytes are in the pipe. The session closes, the docker or
ssh client gets SIGKILL before it reads the pipe, and the input never reaches the runner. In Go the shim reads
up to the end of input, forwards it and leaves. Every normal quit and reconnect also kills docker or ssh in the
middle of its work instead of letting it end.

Nothing links the crate yet, so no user sees it today. P1025 builds on this seam.

Fix direction: session end runs the link's `close`. For example the driver takes a `Link`, puts the halves back
together when its parts end, and awaits `close`; the handshake hands the link back on failure or closes it.
Test: a child that copies stdin to a file, session written to, flushed and closed; the file holds all bytes.

## Minor

### M1. A failed transport write drops answers that already arrived

`kira-runner-proto/src/mux/session.rs:148-160`, `:271-272`

An error of `send` goes through `shared.fail` and cancels `receive`. What the peer sent before it closed, still
in the socket or pipe, is never read. Go keeps the two apart: a write error ends `sendLoop` and sets `writeErr`,
`recvLoop` reads on until the input ends.

Scenario: runner sends a long last answer and exits. Our first window update or a keepalive gets `EPIPE` while up
to a pipe's worth of the answer is unread. The Rust stream returns "transport failed" after what was received by
then; Go mostly delivers the rest. Go is not perfect here: a `Read` that must send a window update returns that
error beside its data.

Fix direction: on a write error refuse further writes, and let `receive` run to its own end.

### M2. Poison-tolerant `lock` copied again

`kira-runner-journal/src/lib.rs:25`, same body in `kira-config/src/folder.rs:77`, `kira-backend/src/server.rs:73`,
and for one type in `kira-backend/src/fake.rs:111`

The phase adds one more copy of `fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T>`; many other files write the
body inline, `kira-runner-proto/src/mux/state.rs:129` among them. No shared owner, `primitives.md` row or guard
covers it. The journal depends on `kira-base` already, which both layers may use.

Scenario: a change of the poison rule, such as a log line, has to find every copy.

Fix direction: one function in `kira-base`, a `primitives.md` row and a family in `scripts/dedup/families.ts`.

### M3. Replay copies each payload twice

`kira-runner-journal/src/record.rs:103-125`

`decode` reads the body into its own `Vec`, then copies the payload out with `to_vec()`. Go returns a slice of the
one buffer. An attach that replays a session's output allocates and copies every record twice, up to 1 MiB each.
`append` (`record.rs:60`) also allocates for each record number on the append path.

Fix direction: shorten the read `Vec` to the payload (`truncate`, `drain`) instead of a second allocation; a stack
buffer for the number. Cost not measured.

## Checked, no finding

- Journal: record layout, checksum range, torn against corrupt, length limits, truncate and sync on recovery,
  sealed name mismatch, interrupted retention, rotate and trim order, sticky errors, gaps, full-disk pause,
  reader merge and rename race, file modes. Same as Go, apart from the differences the plan names and one more:
  after a failed rollback Rust returns an error where Go retries for ever, which is the better end.
- Protocol: message ids, field names, omitted and null values, frame limits, truncated and oversize frames,
  unknown types, handshake checks, replies and time limit. Same as Go.
- `cbor2` 1.3.2 source against the limits `codec.rs` claims: a list in place of a message is refused, an integer
  key is an unknown key. No further difference that a Kira peer can produce.
- Mux: stream ids, window updates, `FIN` handling, duplicate `SYN`, backlog and buffer limits, keepalive.
- Relay, `Service`, child pipes: half-close, grace, tail, cancel, reaping.
- Duplication: uvarint, process run, retry and clock come from their owners. The multiplexer moved out of the
  trials, no copy stays. `kira-backend/src/relay.rs` shares only the name. `Cancel` is a blocking flag, which
  `CancellationToken` cannot serve.
- Layer rule in `scripts/checks/crates.ts`, ledger rows and architecture docs match the code.
