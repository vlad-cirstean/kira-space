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
| Review closed | **not met: not run** |

## Grouped run

`rust-check`, `go build ./...` with and without `-tags server`, `lint:all`, `typecheck`, `lint:dup`, `test:go`, then
`ui` project specs (WebKit, 88 passed): ADE shell, board and git exec, capture, quit confirm, git bound, graph plane
and credential relay, mobile access, agent notify settings, connections, tab close, staged close, lazy terminal.

The first run failed and was fixed: four Go lint findings in `genwire`; its direct `os` file calls (guard G8); the
layering test on `appboot` and `bridge/channeltypes`, which compose the bridge. The channel payload check runs in every
flow harness, so `test:go` covered all flow packages with it.

## Latency

Empty call p95, real sidecar, debug test build with `kira-backend` and `serde_json` optimised:

| Case | p95 |
|---|---|
| idle | 0.4 ms |
| one 1 MiB file read in flight, 200 MB moved | 1.3 to 1.6 ms |
| four in flight (release build) | about 6 ms |

The `latency` example, release, idle: p50 0.165 ms, p95 0.317 ms. The test asserts the one-in-flight case. P957 measured
1.07 ms with four replies in flight, each a plain blob; a real result costs the Go side far more to make, and four of
them fill the four cores. Moving result parsing off the reader thread changed nothing. Review decides whether the
limit applies to four.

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

- Review: one Opus reviewer per `P958.md`, then fixes.
- OS-to-shell messages the seam lacks: assigned in `gpui-migration-plan.md`, system integration phase.
