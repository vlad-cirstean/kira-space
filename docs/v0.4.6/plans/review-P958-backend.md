# P958 review: backend, wire types, guards

Base `a5d4273f5`, tip `6a1ea9614`, 344 files. Handwritten code read in full; of generated output one module
(`scriptruns.rs`). No full build or test run. Measurements on this 4-core box, base binary from the last test run.

Findings: 0 critical, 4 important, 8 minor, 2 nit.

## Important

### I1. Family guard sees nothing of a Rust file with an out-of-line test module

- `scripts/dedup/families.ts:361`, `:383` (`RS_TEST_MOD`, `rustTestsFrom`).
- `#[cfg(test)]` followed by `mod tests;` counts as the start of an inline test module, so scanning stops there.
  `sidecar/mod.rs` has it on line 6 of 614: `extractUnits` returns 0 units (checked by running it).
- Failure: a hand-rolled cache, id generator, debounce or process spawn in that file, or in any later crate with the
  same layout, passes `lint:dup`. The spec covers only `mod tests {`.
- Fix: stop only when the module line opens a brace; skip a `mod x;` line. Add that case to `families.spec.ts`.
  Expect `family.*` counts to move; judge each new hit.

### I2. Latency requirement narrowed in the test

- `crates/kira-backend/tests/sidecar/latency.rs:16` (`BULK_IN_FLIGHT = 1`), `:106-120`.
- Plan test 6: p95 under 2 ms idle and while 200 MB of bulk runs, with the P957 figure (four in flight) as reference.
  Test asserts one in flight. Four in flight miss the limit about 4 times over: p95 7.7 to 8.9 ms here.
- Test also takes the lowest p95 of three rounds, idle and bulk each from its own best round.
- Failure: four large file or diff reads at once (session restore, several panes) delay each small call by a visible
  part of a frame budget, and no check reports it or a later regression.
- Root cause, measured with the `latency` example, four in flight:

  | Variant | p95 | Go CPU per 1 MiB result |
  |---|---|---|
  | tip | 7.7 to 8.9 ms | 13 ms |
  | tip, `GOMAXPROCS=8` | 6.1 to 6.7 ms | - |
  | result encoded once (see I3) | 6.9 to 7.8 ms | 10 ms |

  Rust adds 5.5 ms CPU per result. Cost per result is the cause, spread over both sides; frame codec and chunk
  priority work (`TestPriorityAndChunks` holds). No single fix reaches 2 ms.
- Fix: land I3, measure again. Then owner decides: limit applies to one in flight (say so in plan and doc), or a
  four-in-flight case with its own stated limit. Either way add the four-in-flight case with a ceiling, so a
  regression fails.

### I3. Every result is encoded twice in Go and buffered three times in Rust

- Go `internal/sidecar/server.go:409-418`: `json.Marshal(value)`, then `json.Marshal(resultMessage{Value: v})`, which
  validates and compacts all of `v` again. Bench, 1 MiB of text: 3.4 ms once, 12.4 ms twice.
- Rust `crates/kira-backend/src/message.rs:8-37`: `Control` is internally tagged, so serde buffers the whole message
  before it builds `Json`, and the caller then decodes that into its type. `sidecar/mod.rs:248` does the first two on
  the one reader thread.
- Failure: a 30 MiB result costs Go some 270 ms extra CPU, and holds every other reply and event behind its parse in
  the reader.
- Fix: Go writes the envelope bytes around the first encoding (tried by overlay: Go CPU down 30 percent, p95 down
  about 15 percent). Rust reads the envelope with a borrowed `RawValue` and decodes once, on the caller. Results say
  moving the parse off the reader changed nothing for p95; the double buffering was not tried.

### I4. Shutdown kills the backend after 2 s, teardown can take longer

- `crates/kira-backend/src/sidecar/mod.rs:34`, `:427-433`, and `:482` on a read error.
- `shutdown` and `Drop` close stdin, wait 2 s, then SIGKILL. Go then runs the whole teardown
  (`apps/kira-space/internal/appwire/appwire.go:800`): a script run gets a 2 s SIGTERM grace (`internal/scriptruns/headless.go:23`,
  waited for in `Service.Close`), the operation log gets up to 2 s, "stop all" up to 10 s, in sequence.
- Failure: GPUI app ends by signal, error or plain drop while a script that ignores SIGTERM runs. Backend dies at 2 s:
  script lives on as an orphan (own session, never SIGKILLed), run row stays "running", session times, last operation
  log rows and clean database close are lost. Wails `OnShutdown` has no such limit.
- The `quit` path is safe: teardown ends before the exit host call.
- Plan names 2 s, copied from `procstdio.go`, whose child owns no children. Fix: grace above the sum of teardown bounds
  (say 15 s) for `shutdown`; keep 2 s only for a broken protocol. Add a test with a script that ignores SIGTERM.

## Minor

### M1. Second close request during a flush closes at once

- `internal/sidecar/hostadapter/windows.go:208-209`.
- `CloseGate.Request` lets a second request through while flushing: right for Wails, where the app's own `Close()`
  makes that second event. The sidecar shell never sends one, so here it is the user.
- Failure: two quick close clicks. Second gets `close`, the window goes before its page flushed; the last window is
  destroyed instead of hidden, and its `closed` report deletes nothing but unregisters it. Same race exists in Wails.
- Fix: in `Windows.closing`, answer a request that arrives during a flush with the outcome of that flush. Test it;
  `windows_test.go` never sends two.

### M2. `null` inside a list or map fails the whole decode

- `apps/kira-space/cmd/genwire/rust.go` (field attributes), `crates/kira-wire/src/lib.rs` (`null_default`).
- `null_default` covers the field only. Seven fields are `BTreeMap<String, Vec<String>>` (`scripts::Schedule.params`,
  `adewire::RequiredService.params`, `scriptruns`). Go `{"a": nil}` writes `{"a":null}`; serde refuses it and the
  full result (every custom script) becomes a decode error. `docs/architecture/gpui-backend.md` promises `null` reads
  as empty.
- No producer found that leaves an inner nil today (`StringList` gives `[""]`), so latent.
- Fix: generate a null-tolerant decoder for nested lists and maps, or make `genwire` refuse them until one exists.

### M3. Timed-out `window.open` leaves a window nobody owns

- `internal/sidecar/hostadapter/windows.go:126-131`, 10 s `callTimeout`.
- Failure: shell is slow on its first window (GPU start) and shows it after 10 s. Go already dropped it: no bounds
  saved, reports ignored, close skips the flush, and last-window logic counts zero windows.
- Fix: on a timeout keep the entry until `opened`, `closed` or an error arrives; or answer a report from an unknown
  key with `window.close`.

### M4. Nothing refuses the `loopbacklan` tag

- `apps/kira-space/cmd/kira-backend/network_loopback.go`. See verdicts. Only the comment says no package sets it.
- Fix: check in `verify:packaging` or `check-conventions`: the string appears only in the two `network*.go` files, the
  Rust test harness and docs.

### M5. Go changes to the protocol skip the Rust client's tests

- `.githooks/pre-push`, last block; `scripts/hook-scope.sh:42` (`rust_targets`).
- A Go-only push touching `internal/sidecar`, `hostadapter` or `cmd/kira-backend` runs `rust-check --generated` only.
  `.github/workflows` has no Rust job, though `hook-scope.sh` says CI runs everything.
- Failure: changed frame limit, close answer or event order in Go passes every automatic check, and breaks the client.
- Fix: map those three paths to `kira-backend` in `rust_targets`. Add a Rust CI job when the chapter goes to `main`.

### M6. Latency example repeats the latency test

- `crates/kira-backend/examples/latency.rs` against `tests/sidecar/latency.rs`: same empty call, percentile and
  bulk-thread loop, about 60 lines.
- Failure: they already differ (four against one in flight, bytes counted differently), so their figures are not
  comparable, and the results file quotes both.
- Fix: one measuring module, in-flight count as parameter, used by both. Or drop the example once I2 adds four.

### M7. `serve_host` after the backend ended keeps the host

- `crates/kira-backend/src/sidecar/mod.rs:401-403`.
- `fail` takes the host out because it may hold the backend. A later `serve_host` stores it again: reference cycle,
  never freed. It also drops the previous host under the state lock; a host with the last reference to the backend
  would deadlock in `Drop`.
- Fix: return early when `gone` is set; swap under the lock, drop after it.

### M8. Exit watcher polls ten times a second for the app's life

- `crates/kira-backend/src/sidecar/mod.rs:488-497`.
- Failure: constant wakeups on battery while idle.
- Fix: blocking wait on the child in that thread, with the kill going by handle; or poll at 1 s, since stdout EOF
  reports the usual exit at once.

## Nit

- N1. `apps/kira-space/internal/appboot/appboot.go:29`: comment names proof window sizes; only popup sizes are there.
- N2. `crates/kira-wire/tests/contract.rs:178`: bare-key `none` rows (`page`, `columns`, `cases`) skip that key in every
  contract file, and the cap counts rows, not skipped values. A future wire value under such a key goes unchecked.
  Cap the values instead; today both are 55.

## Verdicts

- **Latency: test honest about itself, not to the plan's requirement.** Limit, in-flight count and reason are stated in
  test, doc and results. Requirement is still narrowed without a decision. I2, I3.
- **`loopbacklan`: cannot reach a shipped build today.** Default build compiles the empty `!loopbacklan` twin; only
  `tests/sidecar/common.rs` sets the tag; no script, workflow or packaging file names it. If it leaked, the phone
  server would listen on loopback, open to local processes, pairing still required. Low risk, unguarded: M4.
- **Layering exemptions: justified.** `appboot` composes `appwire` and the bridge for two mains; `channeltypes` is a
  table of bridge payload types. Neither is imported by a domain package.
- **`cargo-shear`: accept.** Reason holds (cargo's lint passes a dependency another one also pulls in). MIT, pinned,
  `--locked`, run offline, kept under `.tools/`.
- **Engine stream 64 MiB: accept.** Equals `maxDataFrameBytes` of the Wails stream; 32 would refuse frames the web app
  takes. Tested both ways at 48 MiB.
- **Guard skip entries: accept.** `names.go`, `lenframe`, `runner/journal`, `sidecar/frame.go`, five `N26_POC_ALLOW`
  files: each owns the pattern or fails as stale once clean. The hole is I1, not the entries.
- **Dev `opt-level` overrides: accept.** They only make a debug test measure code near release speed; release profile
  untouched.
- **Wails app: behaviour unchanged by reading.** Compared old and new `main.go`, `internal/shell`, `appwire`: same boot,
  hook, purge, menu, close, quit and shutdown order and options. Two harmless differences: the instance lock is kept
  alive explicitly, and a second instance returns from `main` instead of `os.Exit(0)`. Events that were maps are now
  structs with the same JSON.
- **Check weakenings: none besides I1 and I2.** `exempt.txt` is emptier, duplication baselines are lower, no new test
  skip. New `rs.*` and `allow.rs` metrics start at current counts. Licence allow list grew by open-source licences;
  MPL-2.0 crates are accepted by name.

## Dimensions

1. Architecture and security: I4, M4, M5. Frame lengths are bounded and grow with arriving bytes; panics and arguments
   stay out of logs.
2. Correctness: I1, I4, M1, M2, M3, M7. No lock-order, chunk-order or event-before-result fault found.
3. Performance: I2, I3, M8.
4. Duplication: M6 only. Searched `primitives.md`, `families.ts` and CodeGraph for frame codec, stream queue, window
   lifecycle, bounds saving, host adapters and bound-method walk: each extends its owner. New rows are present.
