# Performance: budgets, measurement, and results

See the [README](../README.md) for what the app is and how to run it.

Where each budget is measured, whether measurement is automated or manual, and the numbers from real runs.
Re-measure it; don't rewrite it from scratch.

Sections measuring the removed web UI are gone (git history keeps them), so section numbers have gaps. §2.22 keeps
the web UI's last numbers for comparison. Wall-clock figures in §2.7 and §2.8 predate Go 1.26's Green Tea GC
(10-40% less GC overhead): re-run before reading them as current. Allocation figures count bytes handed out and stand.

## 1. Budgets

- **GPUI views.** Limits (frame draw, UI-thread gap, settle time, resident memory) are
  [`apps/kira-space-gpui/bench/limits.json`](../apps/kira-space-gpui/bench/limits.json). `scripts/bench-gpui.sh` runs
  every `kira-bench` subject in a real window under Xvfb and judges the medians against that file.
- **Interaction budgets.** Cell to editor, cached tab switch and cached tree expand, p95 at most 50 ms each:
  `apps/kira-space/tests/perf/gpui/budgets.spec.ts`, run by `scripts/bench-gpui.sh ui` on a release `kira-testhost`.

| Budget | Where | Automated? |
|---|---|---|
| Backend anonymous memory about 31 MB with 4 idle agent sessions, phone access off (§2.17) | `flows/adeflow` `TestRAMProbeAgents` | manual probe |
| Any DB round-trip async and cancellable | every adapter's cancel scenario | yes |
| Packaged RSS under 350 MB total, 5 connections / 10 tabs | §3 | manual (macOS) |
| Packaged cold start at most 1500 ms, median of 3 warm launches | §3 | manual (macOS) |

## 2. Measured results

### 2.7 P11 — the FlatBuffers data-plane measurements

Wire-format change: the same four fixtures through the real FlatBuffers pipeline
(`internal/page.EncodePage` plus `adapterhost/frame.go`), against JSON+base64 at `f1efaab`. Full findings: `docs/HISTORY.md (v1.1 P11)`. Fixtures
are built with the real `internal/page` builder (12 text columns of 24-byte cells; 40 of 64-byte for
the wide case; 1 row in 97 NULL); median of repetitions, allocation in a separate pass. Nothing committed.

**Wire bytes: -24.3% to -24.8%** at every size (e.g. 10,000 × 12: 4,498,980 → 3,373,784 against
3,373,516 raw). **Overhead versus raw buffer bytes:**

| Fixture | Before (JSON+base64) | After (FlatBuffers) |
|---|---|---|
| 100 × 12 | 1.361x | **1.008x** |
| 1,000 × 12 | 1.336x | **1.001x** |
| 10,000 × 12 | 1.334x | **1.00008x** |
| 10,000 × 40 | 1.333x | **1.00001x** |

The fixed per-frame overhead (`"KIF1"` identifier, table wrappers) is a few hundred bytes and
vanishes at real page sizes.

**Go encode was slower after the switch, 1.3x to 2.5x**, with allocation ratio rising from ~1.0x to
**3.95-6.49x** the wire size. Two causes, both fixed in §2.8:

- `flatbuffers.NewBuilder(0)` starts empty and grows by doubling, copying its whole backing array each
  time. This is the dominant allocation cost, and the reason the ratio rose rather than converged.
- The `offsets`/`truncated` `[uint]` vectors (P11 D4) were a `PrependUint32` call per element, about
  400,000 calls at the widest fixture, which is a meaningful share of the encode-time regression.

`"KIF1"` as the file identifier lets `FinishedBytes()` go straight to `Send`. A length-prefixed header
cannot be prepended in place to a back-to-front FlatBuffers build, so it would copy the entire frame
(~27 MB at the widest fixture) on every response. `ChunkByteSize` is unchanged (P11 D9), so L2
accounting is unchanged.

### 2.8 — the Go-side encode regression, fixed

§2.7's regression fixed without touching the wire format (same bytes, §8.3 correctness proof re-run
on 12 fixtures including a new 500-row wide one):

1. **`adapterhost/frame.go` sizes the builder from `page.Page.Size()`** (the measured `ByteSize`)
   instead of `NewBuilder(0)`. Alone, this recovers the entire allocation regression.
2. **`internal/page/encode.go`'s `createUint32Vector` bulk-copies** `offsets`/`truncated`. On a
   little-endian host a `[]uint32` already matches the wire layout, so it reinterprets the slice as
   `[]byte` via `unsafe.Slice`, reuses `CreateByteVector`'s single copy, and patches the length prefix
   to the element count. A runtime little-endian check falls back to the per-element loop. Alone, it
   cuts wall-clock time but not allocation.

| Fixture | §2.7 time / alloc-ratio | §2.8 time / alloc-ratio | Time speedup |
|---|---|---|---|
| 100 × 12 | 52.9 µs / 6.49x | 6.5 µs / **1.18x** | 8.1x |
| 1,000 × 12 | 953.1 µs / 5.39x | 49.9 µs / **1.07x** | 19.1x |
| 10,000 × 12 | 5.89 ms / 4.18x | 685 µs / **1.06x** | 8.6x |
| 10,000 × 40 | 63.35 ms / 3.95x | 7.09 ms / **1.06x** | 8.9x |

This clears the JSON+base64 baseline it replaced: **5.2-7.7x faster** wall-clock at every fixture,
with an allocation ratio (1.06-1.18x) near JSON's own (1.00-1.05x). No axis remains where the JSON+base64
codec beats the current one.

### L2 cache note (D19)

L2's 64 MB default budget and its `> budget / 2` no-cache refusal rule (one page larger than half the
budget is never cached, so it cannot evict everything) are unchanged and user-adjustable in Settings →
Cache. Consequence: at page size 10 000 rows on a wide table, one page can exceed 32 MB and is then
never cached, whatever the headroom.

### 2.13 G3/G8 — the git module's transport, re-measured rather than re-derived

Upstream's ≤300 ms first-paint budget was measured over in-process `postMessage`. v1.3 replaced
that with a Unix socket plus FlatBuffers framing (the app now uses frames over stdin and stdout), so `docs/HISTORY.md (v1.3)` carried a standing note
asking for re-measurement, not re-derivation. G3 built the probe (`TestGraphStreamPerf`) and G8
extended it to nine (`TestG8PerfBaseline`), both in `internal/gitsock/` at the time (the
suites now live in `apps/kira-space/internal/flows/gitflow/`, P243; `gitsock` is gone). Both are
**opt-in** — `KIRA_GIT_PERF=1`, skipped in `-short`, skipped without `git` on `PATH` — and **assert
nothing**: each prints one `key=value` line. That's a decision, not an omission: a hard threshold
in a suite that also runs on real macOS hardware would be flaky in exactly the way
"re-measurement, not re-derivation" warns against.

**This container (Linux, Go 1.27, git 2.43):**

| Probe | Result |
|---|---|
| `graph.stream`, 20 000 commits, one connection | `chunks=10 firstChunk=218ms total=220ms meanBytes/chunk=42167` |
| Same, two connections on **one** repository | A `firstChunk=230ms total=232ms`; B `233ms`/`235ms`; wall `235ms` |
| Same, two connections on **two** repositories (8 000 commits) | A `106ms`/`110ms`; B `110ms`/`110ms`; wall `110ms` |
| `commit.detail` x50 | solo mean `6.05ms`, p95 `7.01ms`; two connections mean `0.097ms`, p95 `0.178ms` (cache-warm) |
| Large patch / blob | `commit.fileDiff` 282 B encoded in `97ms`; `file.read` 1.48 MB encoded (1.44 MB raw) in `49ms` |
| Ranged walk, 200 commits — upstream's own ≤300 ms case | `total=9.5ms` |
| Chunk-size distribution, 20 000 commits | min `42156` / mean `42167` / max `42272` / p99 `42156` bytes |
| Watcher fan-out latency, 1 / 2 / 8 connections | all `~203-204ms` — the watcher's own 200 ms debounce, not fan-out cost |
| `inotify` watches, 2 000 loose refs | 4 watches — a Linux proxy only; it does not answer the macOS kqueue fd-cost question, which G9 removed structurally by switching to FSEvents |

**Three things this says beyond the numbers.** First, **the budget holds with margin**: a
20 000-commit first page lands at 218-235 ms against ≤300 ms, one connection or two, and the ranged
walk the budget was originally written for is 9.5 ms. Second, **`firstChunk ≈ total`** — all ten
chunks leave within about 2 ms of each other, because a whole page (`logsession.DefaultPageSize =
5000`) is read and parsed into the commit store before anything is emitted. First paint is bounded
by `git log` plus parsing, **not** by the socket and not by FlatBuffers, so further transport
optimisation would buy nothing and a page-size change is the lever that would. Third, a page is
~422 KB in 10 chunks of ~42 KB — three orders of magnitude under the 8 MiB frame cap, so frame
sizing isn't a live constraint.

**Not measured on real hardware.** These are container numbers, like every other figure in §2. The
macOS equivalents belong in §3's manual procedures, which have still not been run.

### 2.16 P622 — ADE board: snapshot, git facts cache, deferred marks

Base `c7721e07` (chapter `v0.3.11`, benchmark commit). Host: 4-core Xeon 2.1 GHz container, Linux 6.18,
Go 1.27.3, git on PATH; other streams of the chapter ran on the same host, so absolute ns/op carry
noise (the baseline's first run in the commit body read 49-77 ms under load; the rerun below is
quieter). Benchmarks: `internal/ade/board_bench_test.go`, one repo, 10 branches over 3 tasks, 5
attached worktrees, 1 conflicting pair. Spawns are counted at the `gitclient.Runner` seam. No query
count: `boardHarness` hides its `*sql.DB`.

Commands, each from a detached worktree of the commit, `-count 5`, median of 5 [min-max]:
`go test ./internal/ade -run '^$' -bench BoardWarm -benchtime 50x` (invalidate, then `Board()`) and
`-bench BoardHit -benchtime 100000x` (no invalidation).

| commit | BoardWarm ms/op | BoardWarm spawns/op | BoardHit ns/op | BoardHit spawns/op |
|---|---|---|---|---|
| `c7721e07` baseline | 34.8 [34.1-35.4] | 21 | no snapshot, equals Warm | 21 |
| `54a6f591` snapshot, coalesced pushes | 34.0 [32.7-36.5] | 21 | 68 [66-74] | 0 |
| `dae341e6` P622 stream head (commits 4 to 15) | 9.1 [8.6-9.5] | 7 | 73 [65-92] | 0 |

The snapshot (commit 3) makes an unchanged board free: 0 spawns and about 70 ns instead of 21 spawns
and 35 ms. It does not change an invalidated rebuild. The git facts cache (commit 7: ahead/behind per
tip pair, ancestry slot, `gitsession` entry meta) is expected to cut that rebuild, and the head row
shows 21 to 7 spawns and 3.8x in wall time. The head row also includes the other commits of the
phase (shared board loads, parallel change request resolution); the harness has no remote host, so
they are not isolated here.

Log trim (`AdeLogsRepo.Append`, review round 1): the first P622 cut computed the trim cutoff with
`SUM(length(...)) OVER (ORDER BY seq)` over every chunk of the log, reading the whole 2 MiB tail on every
flush once a log passed `AdeLogTailBytes`. Scratch sqlite, 21k rows of 100 bytes, 20 rows appended then
trimmed, median of 30: window cutoff plus delete 11.5 ms (old per-chunk select-plus-delete loop: 0.07 ms).
The shipped fix reads only the oldest chunks until their bytes reach the excess: 0.57 ms for the whole
append (20 inserts, prefix read, delete). Cost now scales with chunks dropped, not the stored tail.

`EXPLAIN QUERY PLAN` on `LatestRunsOf` after migration 0100: `SEARCH b USING COVERING INDEX
ade_runs_latest (task_id=? AND step_id=? AND branch_id=? AND purpose=?)`.

### 2.17 P693 — agents module RAM, backend part

Base `b34439d0d`, tip `2e23b2473`. Host: Linux 6.18.44, 4 vCPU, 16087 MB, no swap, go1.27.3. Probe:
`KIRA_RAM_PROBE=1 go test ./apps/kira-space/internal/flows/adeflow -run '^TestRAMProbeAgents$' -count=1 -v` x3 with
`go tool pprof -sample_index=inuse_space -top -base heap-boot heap-idle60`.

The replay ring is allocated only while phone access is on: `mobileterm` inuse at `idle60` went from 4.3 MB to
0 rows, Go `heapInuse` from 29.0 [0.5] to 24.6 [1.2] MB. Consequence: `Broker.Output` returns early while recording
is off, so a phone that attaches sees history from the moment access was turned on, not from process start.

The probe now reads the backend process from outside, so it has no Go heap figure or profile; the `app` class's
anonymous memory stands for it. One run each on the same tree and host: backend 20.9 MB at `boot`, 31.5 MB at
`idle60`; the former in-process probe read 23.1 MB of `heapInuse` at `idle60`. Command:
`KIRA_RAM_PROBE=1 go test ./apps/kira-space/internal/flows/adeflow -run '^TestRAMProbeAgents$' -count=1 -v`.

### 2.21 P871 — ADE candidate branches

Base `4975751be`. Host: 4 vCPU Intel Xeon 2.1 GHz Linux VM, git 2.43.0. The before run started at `load1` 1.69 (above
the 1.0 target); the after run started at `load1` 0.40, under `flock .heavy-run.lock`, nothing else running. Bench:
`apps/kira-space/internal/ade/candidates_bench_test.go`, 20,000 commits, 300 branches, 600 remote refs,
commit-graph; `warm` repeats the call on one engine, `cold` opens a fresh engine per iteration. Report-only.

Command: `go test ./apps/kira-space/internal/ade -run '^$' -bench CandidateBranches -benchtime 20x -count 5`

| Sub-benchmark | Before ms/op | Before spawns/op | After ms/op | After spawns/op |
| --- | --- | --- | --- | --- |
| repos1/warm | 107.9 [106.9-112.8] | 2 | 1.39 [0.67-1.59] | 0 |
| repos1/cold | 237.1 [232.5-242.2] | 13 | 32.96 [32.46-33.43] | 10 |
| repos8/warm | 235.0 [229.7-237.1] | 16 | 8.91 [6.43-10.43] | 0 |
| repos8/cold | 500.7 [493.5-507.6] | 104 | 80.96 [79.59-82.09] | 80 |

Verdict: kept. A repeat open spawns nothing (the lean list is kept until refs change). `repos1/warm` meets the
2 ms target; `repos8/warm` does not (8.9 ms): the remaining cost is in-process, about 1.1 ms per repo over 900 rows, with no
spawn. Not profiled. Cold open pays one lean for-each-ref per repo (no `upstream:track`, which was 85-90% of the
old cost) and the entry-open spawns that every repo needs anyway (10 per repo).

What changed: `repoCandidates` reads `porcelain.BranchListFormat` through `RepoEntry.BranchList` (kept in a value
cache, dropped with the refs snapshot) and finds main in the same list (`MainRefFromList`), instead of
`BranchInventory`, a worktree-list spawn and a refs snapshot per call.

### 2.22 Web UI numbers kept for comparison with `kira-bench` (P968)

Last run of `tests/perf` against the web UI: Linux sandbox, shared with other work, headless WebKit
(heap specs: Chromium), one spec at a time under `scripts/build-gate.sh batch`. Probes assert
nothing; compare orders of magnitude, not single ms. Not run to the end: `heap-ram`, `studio/parse-callers` (fails at
its first case: `http-request-view` never shows), and two `heap-tabs` cases (10 min timeout). The specs named here are
gone with the web UI.

| Flick scroll spec | fps | frame p50 ms | p95 ms | max ms | peak RSS MB |
|---|---|---|---|---|---|
| `grid-scroll` (10000 rows) | 61-62 | 16 | 17-18 | 22-57 | 609-634 |
| `console-grid-scroll` (10000 x 12, rows visible 380 ms after run) | 60-62 | 16 | 17-25 | 17-42 | 705-723 |
| `documents-flick` (documents) | 52-62 | 16 | 17-37 | 21-65 | 698-758 |
| `docker-scroll` (28 rows mounted) | 54-62 | 16-17 | 17-29 | 17-46 | 532-567 |
| `graph-scroll` (10000 commits, first rows 1199 ms) | 47-55 | 17-21 | 32-41 | 42-76 | 580-600 |
| `tree-scroll` (5000 children, expand 284 ms) | 39-57 | 16-20 | 24-51 | 44-112 | 616-643 |

| Spec | Numbers |
|---|---|
| `grid-axis-scroll` | ms per scroll event, p50 / p95: horizontal 2 / 7, vertical 13 / 23, diagonal 7 / 14; 765 cells mounted |
| `documents-scroll` ladder (5000 docs) | 28.3 fps, frame p50 33 ms, p95 49 ms, max 60 ms |
| `documents-scroll` flick (5000 docs) | 29.6 fps, frame p50 33 ms, p95 45 ms, max 49 ms |
| `http-response` json 2.4 MB | first text 310 ms, shown 968 ms, longest block 199 ms, peak RSS +416.1 MB |
| `http-response` json 5 MB | first text 531 ms, shown 1213 ms, longest block 215 ms, peak RSS +478.1 MB |
| `http-response` json 12 MB | first text 1141 ms, shown 1820 ms, longest block 232 ms, peak RSS +652.3 MB |
| `http-response` text-80col 2.4 MB | first text 131 ms, shown 757 ms, longest block 207 ms, peak RSS +230.4 MB |
| `http-response` text-80col 5 MB | first text 184 ms, shown 801 ms, longest block 210 ms, peak RSS +270.7 MB |
| `http-response` text-80col 12 MB | first text 340 ms, shown 934 ms, longest block 223 ms, peak RSS +346.8 MB |
| `http-response` text-short-lines 2.4 MB | first text 143 ms, shown 810 ms, longest block 211 ms, peak RSS +329.3 MB |
| `http-response` text-short-lines 5 MB | first text 202 ms, shown 829 ms, longest block 210 ms, peak RSS +397.4 MB |
| `http-response` text-short-lines 12 MB | first text 406 ms, shown 1014 ms, longest block 268 ms, peak RSS +435 MB |
| `http-response` text-1line 2.4 MB | first text 147 ms, shown 667 ms, longest block 187 ms, peak RSS +211.1 MB |
| `http-response` text-1line 5 MB | first text 205 ms, shown 753 ms, longest block 197 ms, peak RSS +249.4 MB |
| `http-response` text-1line 12 MB | first text 394 ms, shown 936 ms, longest block 202 ms, peak RSS +271.8 MB |
| `http-response-body` json 2.4 MB | text visible 1227 ms, longest stall 249 ms |
| `tree-lists` ADE files, 5000 | expand 139 ms, settled 172 ms, 40 rows mounted |
| `tree-lists` ADE files, 50000 | expand 244 ms, settled 271 ms, 40 rows mounted |
| `review-window` 3000 files | boot 1124 ms, file open 369-955 ms, mark 160-287 ms |
| `heap-ade-push` 20 tasks | title shown 33.7 ms, settled 52.5 ms, main thread 30.6 ms per push (medians) |
| `heap-ade-push` 200 tasks | title shown 42.2 ms, settled 62.9 ms, main thread 40.6 ms per push (medians) |
| `heap-startup` (9 reloads) | DOMContentLoaded 136.4 ms, first paint 264.0 ms, shell 249.5 ms, first card 434.6 ms, scripts 3114.8 KB |
| `ade-calls` bound calls | boardOpen(plan, from launch) 55, taskOpen T_alerts 5, panelTab activity 3 |
| `heap-tabs` repo-graph, repo-file, diff | heap MB on open: +0.2, +14.3, +0.6; after close +15.5 over baseline |
| `heap-tabs` data-grid, definition, console | heap MB on open: +10.7, +0.4, +3.3; after close +15.8 over baseline |
| `heap-tabs` document | heap MB on open: +10.8; after close +11.0 over baseline |
| `heap-tabs` browse, keyvalue | heap MB on open: +1.1, +8.9; after close +7.3 over baseline |
| `heap-tabs` stream | heap MB on open: +1.6; after close +2.9 over baseline |
| `heap-tabs` grpc-request, http-request | heap MB on open: +0.1, +0.8 |
| `heap-tabs` local-file | heap MB on open: +0.0; after close +0.6 over baseline |

## 3. Manual procedures (macOS, packaged build)

Not yet run: no macOS hardware here. Run these once on macOS 26+ arm64 and record the results here.

`bun run package` (`scripts/package-app.sh`, see `docs/PACKAGING.md`) produces `apps/kira-space/bin/Kira Space.app` and
`Kira Space.dmg`. The bundle holds the GPUI app and the Go backend it starts.

**Packaged cold start** (target: at most 1500 ms median of 3 warm launches):
1. `bun run package`.
2. Launch the `.app` 3 times via Finder or `open`, discarding the first (Gatekeeper's quarantine scan of an
   ad-hoc-signed bundle is not the app's cost). Do not `exec` the binary.
3. In `~/.kira-space/logs/kira-<YYYY-MM-DD>.log`, read `msg="did-finish-load" scope=startup uptimeMs=<N>` for each
   launch and take the median. `<N>` runs from the backend's start to the app's report that a window opened
   (`internal/sidecar/hostadapter/windows.go`). It leaves out the app's own start before it spawns the backend.
4. Record: `<median> ms — <date>, <machine>`.

**Packaged RSS** (target: under 350 MB total, 5 connections / 10 tabs):
1. With the packaged app running, build the scenario by hand: 2x Postgres, MariaDB, MongoDB and Redis connections;
   4 Postgres, 2 MariaDB, 2 MongoDB and 2 Redis tabs, all loaded.
2. Read the memory figure in the status bar (`app-metrics-mem`). On darwin it sums `ri_phys_footprint`
   (`internal/metrics/probe_darwin.go`) over the app's process set, every `metrics.Interval`.
3. Sum `ps -o rss=` over the app and backend processes. RSS counts shared pages once per process and phys_footprint
   counts them once in total, so the two are different instruments. The 350 MB budget was set against an RSS sum.
4. Record both, each labelled: `<RSS total> MB (ps) / <phys_footprint total> MB (status bar) — <date>, <machine>`.

**Darwin CPU probe calibration.** `internal/metrics/probe_darwin_calibration_test.go` needs a real Mac. Record its
result here, with numer/denom. Not yet recorded.

**Window bounds on close.** Bounds writes are debounced 300 ms (`internal/shell/window.go`) and a pending write is
dropped when the window closes, not flushed. Move the window, wait over 300 ms, move it again, quit within 300 ms,
relaunch: the window comes back at the first rectangle.

**Log retention.** `internal/logging`'s `Sweep` deletes `kira-*.log` files older than 30 days by mtime at startup.
Backdate a file in `~/.kira-space/logs/`, relaunch, and confirm it is gone while newer ones remain.

## 4. Cache budgets

Coverage is `internal/bytelru/bytelru_test.go`.

1. **L3 count store** is a byte LRU like L2: a 256 KiB budget at 128 bytes per entry, so 2,048 entries before eviction.
2. **Pages of inactive tabs** are kept, and released on tab close. Evicting them was declined twice: it risks the
   50 ms cached-tab-switch budget for single-digit megabytes.
3. **L2 `hits`/`misses`** reset when the cache is cleared, so the hit rate then reads `—`.
