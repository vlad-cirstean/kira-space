# GPUI backend seam

The GPUI app (`apps/kira-space-gpui`) starts the Go backend as a child process and talks to it over stdin and stdout.
No port, no token. Codecs: `internal/sidecar` (Go), `crates/kira-backend` (Rust), both tested against
`internal/sidecar/testdata/frames.json`. `kira-backend` also holds the server end, for a backend written in Rust.

## Frame format

```
frame   = uvarint(length) lane id payload       length covers lane, id and payload
lane    = 1 byte: low 7 bits lane, 0x80 "more chunks follow"
id      = uvarint
payload = at most 65,536 bytes
```

| Lane | Direction | Id | Payload |
|---|---|---|---|
| 0 control | both | Call id, set by Rust; stream id for `open` and `close` | JSON |
| 1 event | Go to Rust | Sequence number | JSON `{channel, window?, focused?, payload}` |
| 2 host | both | Host call id, set by Go | JSON |
| 3 engine | both | Stream id, set by Rust | Bytes of the engine stream, unchanged |
| 4 git graph | both | Stream id, set by Rust | Bytes of the git graph stream, unchanged |

One stream message of today is one `(lane, id)` message.

## Control messages

Field `t`:

| `t` | From | Fields |
|---|---|---|
| `hello` | both, first frame | `protocol`, `schema` (hash of the generated wire), `app` (version) |
| `call` | Rust | `method` (`Service.Method`), `args` (array) |
| `cancel` | Rust | none; the id names the call |
| `result` | Go; Rust for `closing` | `value` |
| `error` | both | `error`: `code`, `message`, `details`, the `ipcerr.Error` JSON |
| `open`, `close` | Rust; `close` also Go | `stream`: `engine` or `gitgraph` |
| `window` | Rust | `hostcall.WindowState` fields: `event`, `key`, `bounds?`, `accelerator?` |
| `quit` | Rust | none; same path as the menu Quit |

Go writes a result as `{"t":"result","value":`, the value encoded once, then `}`. The Rust reader cuts exactly those
off and the caller decodes the value, so neither side reads a big result twice and the reader never parses one.

A `window` report with event `closing` is answered by `result` under its id, with `value` a `hostcall.CloseAnswer`
(`{"action": "held" | "hide" | "close"}`), after the flush handshake. A `closing` sent during a flush gets that flush's
answer. Other window reports get no answer.

## Host calls

Lane 2 reuses the control shapes. Go sends `call` with `method` and `args`, here one object, not an array. Rust answers
`result` or `error` under the same id. Go sends `cancel` when it stops waiting. Method names and the argument and result
types are `internal/sidecar/hostcall` (`Methods`). A closed connection fails every waiting call.

## Rules

- **Handshake.** Each side sends `hello` first. A different `protocol` (1) or `schema` ends the process with a clear
  error on stderr and in the log. No call runs before it.
- **Order.** Control, event and host frames share one queue, first in first out. So an event sent before a result
  arrives before it. One exception: with events queued, the hub that reads them gives the window a 1 ms turn every
  8 ms (`kira-query/src/hub.rs`), so under a flood a result can be handled before an event still queued.
- **Priority.** Before each frame the writer takes from that queue, then round-robin from the bulk queues: each engine
  or graph stream, and each control payload over 64 KiB. A big result never delays a small call by more than one chunk.
- **Chunks** of one `(lane, id)` stay in order. Chunks of different ids may interleave.
- **Limits.** One message: 64 MiB on engine and the JSON lanes, 32 MiB on git graph, as the web streams take. A larger result becomes an `Internal`
  error for that call; a larger incoming message ends the connection. A reader allocates as bytes arrive, never from a
  declared length. Exception: the result of `HttpService.Send` carries the response body, so its limit covers a body
  of `api.maxResponseMb` at its largest (2048 MiB, 6 bytes each in JSON), on both ends (`sidecar.ResultLimit`,
  `result_limit`). The response view shows only the first 8 MiB of a body.
- **Back-pressure.** Sending on a stream blocks while its queue holds 4 MiB, as a full socket does. Reader threads
  never block on a consumer, so a slow view cannot stall calls.
- **Stdout is reserved.** The sidecar keeps the real stdout for frames and points `os.Stdout` at stderr before any
  other code runs. Logs go to the log file and stderr.
- **End.** Stdin EOF, a broken pipe or SIGTERM runs `Quitter.Shutdown` once, then every `ServiceShutdown`, then exit.
  Rust closes stdin, waits up to 30 s (above the teardown's own bounds: a script gets 2 s, stopping all work 10 s),
  then kills its own child by handle. A child that broke the protocol gets 2 s.

Door calls, from one half of the backend to the other, use the same lane under the names `door.<Name>` and
`Door<Group>.<Method>`. The client asks `StartOptions.doors` for them, not the host server.

## Rust backend

`kira-service` is the base: one `tokio` runtime, a router by method name, errors, events, log, clock and the stop.
`kira-assembly` puts one line per service together and `start` returns an `Arc<dyn Backend>` for the app's own
process. A method with no Rust service goes to the Go program (the data services, through `Upstream`) or answers
`E_NOT_PORTED`. Door names are unknown to the app, are never relayed and cannot be registered. The app still
starts the Go backend.

A stop has 30 s. The Go program stops beside the services and is killed up to 1 s ahead of that end. A service whose
`start` did not succeed gets no `stop`; its context is cancelled. A new call or stream during the stop is refused
with `E_CANCELLED`, as is one accepted before it, which the stop cancels. Only a new `TerminalService.Open` answers
`E_CONFLICT`: a save path reads that code as a stale write.

`serve` puts any `Backend` on pipes. One thread reads, one writes, one waits for all calls, and each stream has one
thread per direction, so the reader never waits for a consumer. A stream that holds 128 MiB the backend has not taken
is closed. A cancelled call is still answered once: with what the backend returned, else `E_CANCELLED`. A host call
of `serve` ends with its caller (`HostCancel`), which sends `cancel`. The same queues as the client's order what goes out, with one addition: an event of any size stays in the
first-in queue, so it is not passed by a result sent after it. Every answer first moves the events the backend had
queued (`Pump`, `Call::after`). `kira-headless` is the program around it, for tests only.

## Shell obligations

What the desktop shell must do, beyond answering host calls:

- Serve host calls from the first one (`StartOptions::host`): `shortcut.register` comes before the first
  `window.open`.
- Treat `window.close` as a close request: report `closing`, then follow the answer. `close` destroys the window and
  reports `closed`; `hide` hides it and reports `hidden`; `held` does nothing. An OS close button does the same.
- `window.open` with no bounds cascades from the focused window. A `proof` window takes `proof.WindowWidth` by
  `proof.WindowHeight`. A `popup` is centred and its bounds give only width and height.
- A `window.open` that takes over 10 s is cancelled, but the backend keeps the window: report `opened` when it shows.
- Exit the app only on `app.exit`, which follows `quit`. Quit waits 2 s per window for its flush ack.
- Show no result of a cancelled host call.

## Restart after a crash

`relay::Relay` is the one `Backend` the app holds. When the child ends without `app.exit`, calls in flight fail with
`BackendGone`, new calls fail at once, and nothing is queued or sent again. The relay starts a replacement with
`--restarted` after 0.25, 1 and 4 s. Window reports, OS events and `quit` made meanwhile reach the replacement. Three crashes
within 60 s, three failed starts or one version mismatch end it: the app shows the launch failure view and exits 5.

The relay copies events on a thread of its own, so each result it hands over first empties that queue (`Pump`,
`Call::after`): an event sent before a result is queued before it there too.

A new backend says hello before it serves, then runs the held calls, `quit` and reports in no order
between the three. So the
app sends `quit` or a window close only after `LifecycleService.SetUnsaved` answered for each window with unsaved
edits (`window.rs`).

On `RESTARTED` the app ends every terminal, reads all server state again and reports unsaved counts again. It closes
the windows whose content the dead backend held only in memory:

- capture popup: its item (the new backend drops the popup's row and never asks for it);
- opened-files window: the list of files it may save, and targets not yet read;
- task Files window: its branch row and file session.

A window with unsaved edits stays. The other two kinds are closed only after `window.open` asked for them again
(`REOPENED`), or after 10 s. Proof, ADE review and shared-config review windows stay.

## Generated types

`crates/kira-wire/src/generated` comes from `cmd/genwire` (types, method and channel constants) and
`scripts/generate-wire.sh` (FlatBuffers readers). Never edit by hand. `genwire` covers the Go block, its doors
and the engine streams. `crates/kira-wire/src/core` holds the types of every other service, kept by hand; `lib.rs`
re-exports both under one name per module.

| Go | Rust |
|---|---|
| Package | One module, named after the last path element |
| Struct | `struct`, fields `snake_case` with `serde(rename)`; embedded fields flattened by the generator |
| Anonymous struct field | `struct` named parent plus field: `LayoutPanel` |
| Pointer | `Option<T>`; `omitempty` adds `skip_serializing_if` |
| Slice, map | `Vec<T>`, `BTreeMap<String, T>`; `null` reads as empty |
| `omitempty` on a non-pointer | skipped when empty |
| Missing field | Go zero value through `serde(default)` |
| Named string with constants | Newtype over `Cow<'static, str>` with associated constants; an unknown value survives |
| Named integer | Newtype |
| `int`, `int64`, `uint64` | `i64`, `u64` |
| `time.Time` | `String` (RFC 3339) |
| `any`, raw JSON | `kira_wire::Json` |
| Method `LayoutService.Set` | `LAYOUT_SERVICE_SET: Method<(LayoutSetArgs,), model::Layout>`; no arguments is `NoArgs` |
| Channel `kira:layout:changed` | `LAYOUT_CHANGED: Channel<model::Layout>` in `channels`: `kira:` dropped, `:` and `-` to `_` |
| Host call `dialog.saveFile` | `DIALOG_SAVE_FILE: Method<SaveFileArgs, PathResult>` in `hostcall` |

Unknown fields are ignored by the app. Feature `strict` refuses them, for tests. `SCHEMA_HASH` (Go:
`internal/wireschema`) covers the generated type listing and both `.fbs` files.

## Tests

- The Go client of the protocol is `internal/sidecar/client`; the Go wire harness (`flowharness/wireapp`) drives the
  built backend through it. The harness builds it with `kiratest`, which also resolves git off macOS.
- `crates/kira-backend/tests/sidecar/` runs the real sidecar on a temporary home, started through `env -i`
  with a `PATH` holding only `git` and a shell.
- The test build sets the Go tag `kiratest`: the backend reads the options document `KIRA_TEST_OPTIONS` names and
  serves the `Test` service (`testing.md`). `phone.network: loopback` takes loopback for the trusted LAN, so the
  phone server runs on a machine without a private network. No packaging script sets the tag.
- The latency test asserts an empty call's p95 under 2 ms idle and with one 1 MiB file read in flight. It prints the
  figures with four in flight too, which miss the limit: `known-open-items.md`.
