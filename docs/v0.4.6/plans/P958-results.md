# P958 results

Rules: `P958.md`, "Gate". Box: Linux, 4 cores, no Docker, no private network.

## Gate

| Line | Result |
|---|---|
| 305 contract files read and classified | met: 494 `type`, 3 `partial`, 881 by prefix, 55 `none` (the committed maximum) |
| 8 golden frames equal | met |
| `kira-backend` boots, 60 services, phone page, both streams | met, `crates/kira-backend/tests/sidecar/` |
| Shared-target table | met: `docs/DEV_ENVIRONMENT.md`, "Run cargo only through `scripts/cargo.sh`" |
| `rust-check`, lint, typecheck, pre-commit, pre-push | met |
| `git grep poc/gpui` | met: only chapter documents |
| Wails app flow tests | met: every flow package; dbflow and dockerflow container cases skip without Docker |
| Review closed | met: 14 findings fixed, "Review fixes" below. Four-in-flight latency stays above 2 ms |

## Grouped run

`rust-check`, `go build ./...` with and without `-tags server`, `lint:all`, `typecheck`, `lint:dup`, `test:go`, then
`ui` project specs (WebKit, 88 passed): ADE shell, board and git exec, capture, quit confirm, git bound, graph plane
and credential relay, mobile access, agent notify settings, connections, tab close, staged close, lazy terminal.

The first run failed and was fixed: four Go lint findings in `genwire`; its direct `os` file calls (guard G8); the
layering test on `appboot` and `bridge/channeltypes`, which compose the bridge. The channel payload check runs in every
flow harness, so `test:go` covered all flow packages with it.

## Latency

Empty call, real sidecar, debug test build with `kira-backend` and `serde_json` optimised, three runs each. "Before" is
the double encode and double decode of results, "after" encodes and decodes once.

| Case | p50 before | p95 before | p50 after | p95 after |
|---|---|---|---|---|
| idle | 0.16 ms | 0.33 to 0.39 ms | 0.14 to 0.17 ms | 0.32 to 0.43 ms |
| one 1 MiB file read in flight | 0.18 to 0.21 ms | 1.14 to 1.24 ms | 0.17 to 0.19 ms | 0.68 to 0.71 ms |
| four in flight | 1.72 to 2.04 ms | 7.14 to 7.19 ms | 0.96 to 1.05 ms | 5.61 to 6.06 ms |

`tests/sidecar/latency.rs` asserts the one-in-flight case against 2 ms and prints the four-in-flight one. Four in flight
misses 2 ms. The limit for that case is the owner's decision: `docs/architecture/known-open-items.md`.

## Deviations from the plan

- `cargo-shear` checks unused dependencies beside cargo's lint (decision 6 said no): the lint misses a dependency that
  another one also pulls in.
- The engine stream takes 64 MiB messages, not 32: the web stream takes that much.
- The dispatcher is built from the services through `internal/boundmethods`, not from a name list.
- Latency and phone page: see above and `docs/architecture/gpui-backend.md`, "Tests".
- Guard allowances: `case` skips `cmd/genwire/names.go`; `frame-prefix` skips `lenframe`, `internal/runner/journal`
  (own records) and `sidecar/frame.go` (frame id). `N26_POC_ALLOW` keeps all five entries: none is stale.
- `testing` is still linked into `kira-backend`, through `internal/kirapaths`, as in the Wails app.

## Not run

- Complete real-container adapter suites (no Docker).
- Full UI suite, mobile, visual, IPC and `e2e-real` projects.
- macOS.
- The phone server's real network detection inside `kira-backend` (covered by `lannet` and flow tests with seams).

## Left open

- Four in flight above 2 ms ("Latency").
- OS-to-shell messages the seam lacks: assigned in `gpui-migration-plan.md`, system integration phase.

## Review fixes

- I1: the Rust family guard scans past an out-of-line test module.
- I2: latency measured again after I3; four in flight still misses 2 ms and is recorded as open.
- I3: a result is encoded once in Go; the reader thread cuts the envelope and the caller parses once.
- I4: shutdown waits 30 s for a clean teardown, 2 s after a broken stream.
- M1: a repeat close during a flush gets the flush's outcome.
- M2: a `null` list inside a map reads as empty; `genwire` refuses any other nested `null`.
- M3: a `window.open` that times out keeps the window.
- M4: `check-conventions` N27 refuses `loopbacklan` outside its two Go files, the Rust tests and docs.
- M5: `rust_targets` maps the sidecar's Go paths to `kira-backend`. No CI job runs Rust: known open item.
- M6: one latency measurement, in-flight count as a parameter; the example is gone.
- M7: `serve_host` keeps nothing after the backend ended.
- M8: the exit watcher polls once a second.
- N1: the `appboot` comment names only the popup size.
- N2: the contract test also caps the stored values with no type: 60, from 55 rows.
