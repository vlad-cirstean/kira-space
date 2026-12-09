# P868 measurements (Stream C, measurer)

Base commit: `87ad030e8c671659e5c42af71d715036a3841c8c` (chapter `v0.3.34`, batch plan commit; stream
worktree `v0334-p868` is at base, no production change, so baselines run in place and no detached base
worktree was needed).
Host: Linux 6.18.44, 4 vCPU, 16087 MB, no swap, Docker absent. go1.27.4, git 2.43, Playwright
1.64.1, chromium-1243 headless shell, webkit-2370.
Method: every run under `flock /home/user/kira-space/.claude/worktrees/.heavy-run.lock`, started only when
`load1 < 1.0` was read after taking the lock (script polls `/proc/loadavg`, up to 20 min). `load1` is
printed with each number (read at start of the command; other streams share the box, so it can drift
during a command). Medians [min-max] over repeated runs. New probe code is report-only test code.

### P868-02 ADE board, backend: did `Board()` regress since P622 (§2.16), how does it scale to 200 tasks and 50 repos?
Command (P622 settings, 1 repo, 10 branches over 3 tasks, 5 worktrees, 1 conflicting pair):
`go test ./apps/kira-space/internal/ade -run '^$' -bench BoardWarm -benchtime 50x -count 7` and
`-bench BoardHit -benchtime 100000x -count 7`. Scaled (new `board_scaled_bench_test.go`, 200 tasks with one
branch each, 1 repo or 50 repos, invalidate then `Board()`): `-bench BoardScaled -benchtime 5x -count 5`.
Host: load1 0.96 (Warm, Hit), 0.83 (Scaled), runs 7 / 7 / 5. Query count not available: `boardHarness`
hides its `*sql.DB` (same as §2.16); spawns counted at the `gitclient.Runner` seam.

| case | ms/op median [min-max] | spawns/op |
|---|---|---|
| BoardWarm (P622 case) | 9.57 [9.25-10.81] | 7 |
| BoardHit | 64.4 ns [56.4-71.5] | 0 |
| Scaled 1 repo, 200 tasks | 15.87 [14.64-16.55] | 2 |
| Scaled 50 repos, 200 tasks | 62.30 [55.45-68.51] | 100 |

Baseline vs §2.16 head row (9.1 ms, 7 spawns, Hit 73 ns): unchanged inside noise, no regression. Scaling:
spawns are 2 per repo regardless of task count; 200 tasks add 6 ms over the 3-task case; 50 repos cost
62 ms for a full invalidated rebuild (about 1.2 ms per repo).
Verdict: no lever (full rebuild at the largest case is under the 100 ms user-wait threshold, it runs
behind a coalesced push, and an unchanged board costs 64 ns)
Status: no lever

### P868-05 Git graph and review, Go half: has `TestGraphStreamPerf` / `TestReviewPerf` moved since §2.13 / §2.18?
Command: `KIRA_GIT_PERF=1 go test ./apps/kira-space/internal/flows/gitflow -run '^(TestGraphStreamPerf|TestReviewPerf)$' -count=1 -v`
x5 (graph probe 6 runs including a warm-up one).
Host: load1 0.92 when the lock command started; `/proc/loadavg` read 2.5 at the end (other streams run
single-package `go test -race` outside the lock, allowed by the batch plan), so ms read slightly high.

| probe | median [min-max] ms | recorded |
|---|---|---|
| `graph.stream` 20,000 commits, `firstChunk` | 180.2 [171.4-186.4] | §2.13 218 |
| same, `total` | 182.7 [172.9-186.6] | §2.13 220 |
| `review.files` 3011 files, cold | 27.5 [22.0-33.8] | §2.18 43-45 |
| `review.files` warm | 22.6 [21.0-24.3] | 20-27 |
| `diff-tree -M -C` (control) | 247.4 [226.8-276.6] | 214-342 |
| `diff-tree -M` | 9.3 [8.5-13.4] | 10 |
| `review.markMany` 100 files | 79.2 [71.1-81.0] | 69-79 |
| `review.markMany` 1506 files (`markMany.half`) | 854 [799-1004] | 778-902 |
| `review.files` with 1506 records | 132.0 [112.9-146.3] | 138-149 |
| `review.mark` one file | 4.6 [4.4-5.8] | 7-12 |
| `comment.list` | 4.9 [3.8-11.3] | n/a |
| `fileDiff` huge, range / sinceReview | 11.6 [10.3-16.7] / 1.7 | n/a |
| `file.read` huge | 8.7 [5.1-11.6] | n/a |

No regression against §2.13 and §2.18. `markMany` 1506 files stays 0.8-1.0 s (target 600 ms was missed in
§2.18 and left open); the only number above the 100 ms user-wait threshold. Its split is known from §2.18
(compression at `BestCompression` 270 ms of 400 ms CPU, git reads, SQLite).
Verdict (Go half): no lever beyond the known `markMany` item (`PutMany` compression); recorded as already
analysed in §2.18, analyst decides whether it is reopened.
Status: open for analyst (markMany only); UI half below

### P868-08 Memory, Go half: does `TestRAMProbeAgents` still match §2.17?
Command: `KIRA_RAM_PROBE=1 KIRA_RAM_OUT=<dir> go test ./apps/kira-space/internal/flows/adeflow -run '^TestRAMProbeAgents$' -count=1 -v`
x3 (81 s each), `go tool pprof -sample_index=inuse_space -top -base heap-boot heap-idle60`.
Host: load1 0.97 / 0.33 / 0.28 at the start of each run (`LOADAVG` lines), runs 3.

| checkpoint | heapInuse MB median [min-max] | goroutines | app anon MB |
|---|---|---|---|
| boot | 11.56 [11.36-11.65] | 44 | 36.8 |
| board200 | 12.27 [12.23-12.36] | 49 | 34.9 |
| sessions4 | 21.78 [18.85-21.90] | 80 | 46.5 |
| idle60 | 24.56 [24.38-24.62] | 80 | 55.7 [55.5-59.8] |
| pushes50 | 26.01 [25.75-26.23] | 80 | 60.9 |
| stopped4 | 25.62 [25.44-25.88] | 55 | 54.3 |

`idle60` heapInuse 24.56 vs §2.17 24.6 [1.2]: same. `mobileterm` rows in the `-base heap-boot heap-idle60`
inuse top: none in all 3 runs (§2.17 target 0.3 MB, met, still 0). `anon` at `idle60` 55.7 vs §2.17 "Go anon
`idle60` 58.6 [2.9]" (that figure includes the probe's own base64 frames): inside noise.
Verdict (Go half): no lever, no growth since §2.17.
Status: no lever (Go half); WebKit/Chromium `heap-ram` below

### P868-01 Startup, Go half: share of `appwire.Build`, per service
Command: new report-only `TestStartupProbe` (`apps/kira-space/internal/flows/adeflow/startup_probe_test.go`):
`KIRA_STARTUP_PROBE=1 go test ./apps/kira-space/internal/flows/adeflow -run '^TestStartupProbe$' -count=1 -v
-cpuprofile startup.cpu -o adeflow.test`, then `go tool pprof -peek 'appwire.Build$'` and `-top -cum
-focus='App..Restart'`. World: flow harness, 5 imported idle repos, 200 tasks (non-archived) on the board,
15 `Restart()` (Quit, `storage.Open`, `appwire.Build`, services) each followed by one `Board()`.
Host: load1 0.09, runs 15.

| metric | median [min-max] |
|---|---|
| `Restart()` wall (includes harness teardown waits) | 225.7 ms [187.0-604.8] |
| first `Board()` after restart | 66.5 ms [52.6-81.6] |

CPU profile of the 15 restarts (5.41 s total samples; 1.02 s under `Restart`, so 68 ms CPU per boot):

| child of `appwire.Build` (0.99 s, 66 ms per boot) | share of Build |
|---|---|
| `wireAdeTask` | 64.7% (0.64 s, 43 ms per boot), of which `TaskBoard.Recover` 0.60 s: `syncLiveStatuses` -> `syncStatusWith` -> `loadTaskCtx` per task (SQLite `BranchesOfTask`, `GetTask`, `LatestRuns` N+1, 200 tasks) |
| `wireAdapters` | 9.1% |
| `wireDbServices` | 8.1% |
| `wireRepoConfig` | 7.1% (jsonschema `compileSchema` 0.16 s in the run, 11 ms per boot) |
| `wireAgentSettings`, `wireTracker` | 3.0% each |
| `scripts.NewLoader`, `Loader.Start`, `scriptruns.Recover`, `KeepAwakeRecompute` | 1-2% each |

`storage.Open` is a further 0.17 s (11 ms per boot, one third of it from `New`). The harness cannot isolate
`Build` wall time without a production change; CPU is the share. `wireAdeTask.Recover` is synchronous inside
`Build` and scales with the task count (N queries per task at boot); at 200 tasks it costs 43 ms CPU per boot.
Frontend half and the share of total cold start: see P868-01b below.
Verdict (Go half): lever candidate for the analyst: `TaskBoard.Recover` / `syncLiveStatuses` at 43 ms is
above 10% of Go init (65%) and grows linearly with tasks, but below the 100 ms user-wait line at 200 tasks;
analyst decides against the frontend share.
Status: open for analyst

