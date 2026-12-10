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

### P868-03 ADE board, frontend: does one board push re-render every card?
Command: new report-only `apps/kira-space/tests/perf/heap-ade-push.spec.ts` (Chromium, `heap` project):
`bunx playwright test -c apps/kira-space/playwright.perf.config.ts --project=heap heap-ade-push`. World: `adeFixture('board')`
cloned to 20 or 200 tasks, 15 pushes of `ade:task:board:changed` per run, each push changes only
`tasks[0].title` (mock answers the refetch with the new board). In-page timing: `t0` at dispatch, `titleShown` when the
first card's text shows the new title, `settled` two rAF later; a `MutationObserver` on `document.body` counts DOM
mutations; a `longtask` observer. Update counts need Vue's dev runtime: `NODE_ENV=development KIRA_DEBUG_HOOKS=1 bunx
vite build --mode development --minify false` (frontend dir), a stub `__VUE_DEVTOOLS_GLOBAL_HOOK__` counts
`component:updated` by component name; the test bundle was rebuilt (`bun run build:test`) afterwards.
Host: load1 0.64 / 0.67 / 0.64 / 1.63 / 1.58 at the start of the 5 minified runs (the two high ones are the
runs' own start: other streams' unlocked single-package tests); dev-bundle runs 3, load1 0.95-0.96.
Cards mounted: 10 at both 20 and 200 tasks (fixture board; the plan windows its cards), so DOM work does not scale
with the task count; store and computed work does.

| metric (minified bundle, 5 runs, median of per-run medians [min-max]) | 20 tasks | 200 tasks |
|---|---|---|
| dispatch to first card shows new title, ms (includes the mock bound-call round trip) | 25.4 [23.3-26.1] | 34.9 [33.5-35.3] |
| dispatch to two frames settled, ms | 44.5 [44.2-44.7] | 59.4 [57.9-59.8] |
| DOM mutations per push | 8 | 8 |
| long tasks (over 50 ms) | 0 | 0 |

| metric (dev bundle, 3 runs, identical in all 3) | 20 tasks | 200 tasks |
|---|---|---|
| `component:updated` per push | 441 | 392 |
| of which `AdeTaskCard` per push (10 mounted cards) | 11 | 8 |
| `AdeStepBlock` / `Primitive` / `AdeRow` / `AdeBranchRow` / `Badge` per push | 47 / 40 / 28 / 19 / 16 | 47 / 35 / 28 / 16 / 16 |

Answer: yes. One changed title re-renders about every mounted card (8-11 `AdeTaskCard` updates for 10 mounted
cards) and their step and row children, 390-440 component updates, for 8 DOM mutations. Push to paint is 44-60 ms
here (a share of it is the mock round trip), above one frame, growing 15 ms from 20 to 200 tasks.
Not measured: frame cost of a push while scrolling the board (probe measures idle pushes only).
Verdict: lever (component updates per push far above DOM changes; time above one frame, scales with task count)
Status: open for analyst

### P868-04 Bridge round trips: duplicate or N+1 bound calls per user action
Command: new report-only `apps/kira-space/tests/perf/ade-calls.spec.ts` (WebKit, `perf` project) reads the mock
runtime's call log per action and flags equal channel plus equal args more than once; the review window part is
`REVIEWCALLS` in `review-window.spec.ts` (reads `__kiraGitRequests`/`__kiraGitParams` of the git mock), 3000 files,
5 runs, identical in all.
Host: load1 0.97 (ade-calls), 0.92-1.64 (review-window runs).

| action | calls | duplicates (equal args) |
|---|---|---|
| ADE launch to board (plan) shown | 55 bound calls, 1 each except `llmPrompts:preview` x2 and `scriptRuns:list` x2 (args differ) | none |
| task open (`T_alerts`) | 3: `adetask:panelForward`, `scriptRuns:list`, `agentnotify:reportFocus` | none |
| task switch (`T_alerts` to `T_cart`, and back) | 1 each: `agentnotify:reportFocus` | none |
| panel tab "details" | 5: `detailsDiskChanges`, `artifacts`, `handovers`, `proofs`, `dbAuditList` (one each) | none |
| review window open (3000 files) | 10 git requests: `ResetWindow`, `repo.open`, `changeRequest.reviewState`, `review.removed.list`, `review.comment.list` x2, `app.init`, `review.resolveBase`, `refs.list`, `review.files` | `review.comment.list` x2 with equal params |
| review window first file open | 8: `review.fileDiff` x2, `file.read` x2, `review.snapshot`, `review.resolveBase`, `blame.line`, `review.comment.list` | `review.fileDiff` x2 with equal params (path, mode, base) |
| review window 4 more file switches | 28 (7 per switch): `review.fileDiff` 8, `file.read` 8, `review.snapshot` 4, `review.comment.list` 4, `blame.line` 4 | `review.fileDiff` x2 equal params on every switch; `review.comment.list` x4 equal params |

Not measured and why: repo open (Git module window) and Studio tab switch: no mocked world in `tests/perf` for them
and the Studio ones need container-backed connections (no Docker here); `ade-calls.spec.ts` covers the ADE actions
only. Invalidations (`readSignals.ts`, `refetchGate.ts`) are covered by the existing
`ade-v2-board-coalesce.spec.ts` assertions (a burst of five pushes gives two board fetches) and were not re-counted.
Verdict: ADE actions: no lever (no duplicates, 1 to 5 calls). Review window: lever candidate, a duplicated
`review.fileDiff` (the largest call, 3000-file PR) on every file open and a duplicated `review.comment.list`; the
analyst checks whether the mock itself double-requests (two panes) or the app does.
Status: ADE no lever; review window open for analyst

### P868-05 Git graph and review, UI half: review window probe vs §2.18
Command: `bunx playwright test -c apps/kira-space/playwright.perf.config.ts --project=perf review-window` x5 (WebKit,
3000 files of 400 lines, mocked git stream). Host: load1 0.92 / 0.93 / 0.93 / 1.26 / 1.64 at run start.

| metric | median [min-max] ms | §2.18 after |
|---|---|---|
| boot to first row | 1223 [1207-1283] | about 2000 |
| file open (25 opens, first and steady) | 381 [281-1307] | steady 524-816, first 1357-1432 |
| mark one | 167 [137-212] | 201-216 |
| folder mark | 153 [141-164] | 192 |
| filter | 306 [290-319] | 345-380 |
| rows rendered / DOM elements | 37 / 373 | 37 / 492 |

Faster than §2.18 on an idle host (WebKit WPE, same probe), nothing regressed.
`graph-scroll` (git graph, WebKit) was not rerun: see P868-05b below if recorded; else listed under "not measured".
Verdict: no lever (inside or better than the recorded numbers)
Status: no lever (review window UI)

### P868-06 Large trees and lists: ADE file tree and git-ui `FileTree` at 5,000 and 50,000 files
Commands: ADE tree, new `apps/kira-space/tests/perf/tree-lists.spec.ts`: `bunx playwright test -c
apps/kira-space/playwright.perf.config.ts --project=perf tree-lists` x3 (one folder of N entries behind the files
window, expand time = click to first child row, mounted rows, three decaying wheel flicks with `startFrames`/
`stopFrames`). `FileTree`: `KIRA_REVIEW_FLICK=1 KIRA_REVIEW_FILES=<n> ... --project=perf review-window` x3 per size
(the existing probe plus a flick over `review-files-tree`). WebKit WPE software rendering; JS about 1.8x and DOM
about 2.9x slower than Chromium here. Host: load1 0.87 at the start; it read 1.7-3.0 during the later runs (other
streams' unlocked single-package tests); the repeats agree inside the ranges below.

ADE file tree (`AdeFileTree.vue`, 3 runs):

| N | expand ms (click to first child) | settled ms | mounted rows / DOM | flick frames p50 / p95 / max ms, over 50 ms |
|---|---|---|---|---|
| 5,000 | 171 [168-198] | 201 [190-225] | 40 / 292 | 16 / 20-22 / 27-43, 0 |
| 50,000 | 321 [311-333] | 379 [336-393] | 40 / 292 | 16 / 19-22 / 25-37, 0 |

git-ui `FileTree` in the review window (3 runs each; first open is the cold row):

| files | boot to first row ms | first open ms | steady open ms | filter ms | flick p50 / p95 / max ms, frames over 50 ms (6 flicks) |
|---|---|---|---|---|---|
| 5,000 | 1096 [1061-1142] | 812 [787-850] | about 300 [253-410] | 301 [273-310] | 16 / 36-40 / 39-66, 3 |
| 50,000 | 2047 [2037-2053] | 815 [810-852] | about 290 [269-338] | 811 [780-912] | 34-36 / 41-46 / 50-73, 11 |

Mounted rows are constant (virtual window: 40 and 37), so scroll cost does not grow with N in the ADE tree. In
the review tree it does: p50 16 to 35 ms (above a frame) and filter 301 to 811 ms from 5,000 to 50,000 files.
`VirtualList.vue` consumers outside these two trees (`AdeFileSearch`, `DocumentTree`, Studio `BrowseView`,
`ConsoleResultGrid`, docker lists) were not probed; `tests/perf/studio/tree-scroll.spec.ts` (Studio project tree,
5,000 tables) exists and was not rerun.
Verdict: ADE tree scroll: no lever. ADE tree expand 171 ms at 5,000 and 321 ms at 50,000: above the 100 ms user-wait
line, candidate (cost is the listing handling, not rows: rows stay 40). Review `FileTree` at 50,000: filter 811 ms and
scroll p50 35 ms above thresholds, candidate; at 5,000 filter 301 ms is above 100 ms too but inside the §2.18 target
(500 ms).
Status: open for analyst

### P868-01b Startup, frontend half and share of cold start
Command: new report-only `apps/kira-space/tests/perf/heap-startup.spec.ts` (Chromium, `heap` project, test bundle over
the mocked wire, ADE world, HTTP cache warm): `bunx playwright test -c apps/kira-space/playwright.perf.config.ts
--project=heap heap-startup` x3 runs of 9 reloads each (first reload dropped). In-page: navigation timing, first
contentful paint, `MutationObserver` stamps for the first `mode-tab` (shell) and first `ade-card`, `longtask` observer
(buffered) up to the first card, resource timing for the scripts.
Host: load1 0.97 when the lock command started the 3 runs; the loop's own `LOADAVG` lines read 0.97 / 0.97 / 1.05 at
the start of each run (a first attempt interrupted by a VM restart was discarded, its main-thread CDP metric reset
per reload and was dropped from the probe).

| metric, ms from navigation start | run 1 | run 2 | run 3 |
|---|---|---|---|
| DOMContentLoaded (median [min-max], 9 reloads) | 220.8 [202.0-251.3] | 208.1 [199.5-221.3] | 206.8 [200.6-252.3] |
| first contentful paint | 360 [340-420] | 364 [340-376] | 348 [344-400] |
| shell (first `mode-tab`) | 350.6 [331-405] | 349.2 [326-361] | 334.2 [331-380] |
| first `ade-card` | 594.7 [562-650] | 572.6 [543-606] | 564.1 [536-591] |
| long tasks before the first card: total ms (2 tasks) | 297 [288-339] | 289 [272-317] | 282 [262-307] |

Eager scripts: 12, 4,446 KB decoded; `index-*.js` alone is 4,354 KB decoded (1.29 MB gzip) = 98% of eager script bytes,
a single entry chunk that finishes loading at about 80 ms (local file) and then evaluates in the ~290 ms of long
tasks; `runtime.js` 58 KB, the next largest eager script 8 KB (`AdeAgentDialog`, `AdeRunDialog`, `AdeNotesEditor`,
`AdeStageDialog` are eager dialogs of a few KB). `dist/assets` holds 203 JS files, 18 MB; lazy: `monacoEntry` 3.9 MB,
`elk` 1.4 MB, `mermaid-parser.core` 629 KB, `mermaid.core` 625 KB, `parse.worker` 612 KB, `cytoscape.esm` 424 KB,
`generators` 409 KB, `terminalRenderer` 350 KB, `editor.worker` 333 KB. The eager import graph of `main.ts` and
`App.vue` was not traced beyond this chunk-level view (no per-module attribution of the 290 ms; analyst runs a
`Profiler` CPU profile or a `vite build` stats pass if it takes this item).

Share of cold start (Chromium here, mocked wire, no OS window, no real bridge): Go `appwire.Build` plus
`storage.Open` is about 75 ms CPU per boot at 200 tasks (P868-01), the frontend reaches the first board card at 565-595
ms: Go is about 12% of the sum, of which `TaskBoard.Recover` 43 ms (6-7%) is the largest Go init and under the 10%
line on its own. On the frontend side the entry chunk evaluation (long tasks about 290 ms, about half of
the time to first card) is above 10% of startup. The known item "Space repo-graph specs time out on first paint under
heavy load" is boot cost: shell appears at about 350 ms idle, so it is the same entry-chunk work multiplied by load;
`graph-scroll` was not run for it (see P868-05b if present).
WebKit boot was not measured separately (the ui-timing known item records WebKit JS 1.8x, DOM 2.9x slower than
Chromium here).
Verdict: Go init: no lever below the 10% line except `Recover` (see P868-01). Frontend: lever candidate: one 4.35 MB
(1.29 MB gzip) entry chunk, about 290 ms of long tasks before first paint of the board.
Status: open for analyst

### P868-08b Memory, frontend half: `heap-ram` worlds vs §2.15 and §2.17
Command: `KIRA_RAM_WORLD=ade-agents,ade-idle,ade bunx playwright test -c apps/kira-space/playwright.perf.config.ts
--project=heap heap-ram --repeat-each=3` (Chromium, 12 passed, 14.4 min), then the same with `--project=heap-webkit`
(12 passed, 14.3 min); minified test bundle. Worlds: `ade20`, `ade200`, `ade-agents`, `ade-idle`. Pass A only (no heap
snapshots). Host: load1 0.93 (Chromium, lock start) and 0.23 (WebKit, `LOADAVG`); the probe's own load gate printed
`RAMLOAD load1` 0.13-0.94, all below 1.0. Median of 3 (spread in brackets where it matters).

Chromium JS heap MB and DOM nodes (spread is 0.0-0.1 MB at every checkpoint; the few wider ones are noted):

| world | board | task | left | back | back - board | back3 - back |
|---|---|---|---|---|---|---|
| ade20 | 34.8 / 8789 nodes | 34.9 | 17.2 / 990 | 35.6 / 8986 | +0.8 | +0.7 (36.3) |
| ade200 | 31.5 / 7131 | 31.6 | 17.8 / 990 | 32.3 / 7328 | +0.8 | +0.7 (33.0) |
| ade-idle | 36.4 / 9501 | n/a | 17.3 / 990 | 37.3 / 9698 | +0.9 | n/a |
| ade-agents | 37.0 / 9711 | n/a | 44.5 / 12526 | 65.9 / 22038 | +28.9 | n/a |

`ade-idle` back - board +0.9: same as §2.17 (+0.9 [0.0], threshold 2). `ade20` back - task +0.7 (§2.17 +0.8, +3.8
before the fix): same. `ade-agents` `back` grows to 65.9 MB and 22,038 DOM nodes (from `left` 44.5 and 12,526): the panels
restored on return (the probe returns with the agent panes open), not compared against a §2.17 number because
§2.17 only records `back` as a Kira-owned total (below). Other `ade-agents` checkpoints: `final` 44.1, `log3m` 49.8
[49.7-50.8], `stopped4` 47.7 [47.7-48.8].
Chromium renderer PSS MB: `ade20` board 151.5, back 152.0, back3 153.6; `ade-idle` board 152.0, back 148.2;
`ade-agents` board 153.6, `final` 191.1, `back` 208.1.

WebKit WebContent PSS MB (network process about 33 MB on top; `total` = sum of both):

| world | board | back | back - board | back3 | total at back |
|---|---|---|---|---|---|
| ade20 | 440.1 | 478.5 | +38.4 | 486.7 | 511.7 [507.0-519.5] |
| ade200 | 425.6 | 459.5 | +33.9 | 469.3 | 493.0 [491.0-510.7] |
| ade-idle | 444.7 | 503.9 | +59.2 | n/a | 537.4 [523.5-548.6] |
| ade-agents | 449.8 | 646.7 | n/a | n/a | 680.1 [679.7-687.3] |

Against §2.17: WebKit `ade20` back - board +38.4 total-PSS terms vs +70.8 [6.9] recorded (lower; the probe cannot
force a GC on WebKit, §2.17 notes `left` reads at or above `board`); `ade-idle` +59.2 vs +33.4 [9.9] recorded
(higher than the recorded spread; this world was +51.3 before the P693 fix, so it sits between, noise at this size is
10 MB PSS per §2.17); both stay at the known "target 10 MB missed" line (known-open-items). `ade-agents` WebContent
`final` 583.5 vs recorded 572.4 [14.1] (+11, inside the recorded noise). Kira-owned PSS, agents fixture, as §2.17 builds
it: WebContent `final` 583.5 plus Go anon `idle60` minus harness base64 (55.7 - 11.55 = 44.1, P868-08 Go half) = 627.6 MB
vs recorded 619.4 and budget 647: inside the budget, +8 over the record.
Verdict: no lever, no growth beyond noise since §2.17. The WebKit ade-idle +59.2 against +33.4 [9.9] recorded is the one
number moved by more than the recorded spread; WebKit PSS cannot be GC-forced, a rerun on an idle host would
tell if it is real. The analyst may park it with the known WebKit item.
Status: no lever

### P868-07 Watchers: cost of a 10,000-file checkout inside a watched root
Command: new report-only `internal/fswatch/watch_perf_test.go`: `KIRA_WATCH_PERF=1 go test ./internal/fswatch -run
'^TestWatchPerf$' -count=1 -v` x5. Real fsnotify backend (inotify), `Watch` with `MaxDepth: Unlimited`, a consumer
that counts events and feeds a `Debouncer` (200 ms quiet, 2 s max wait, the shape `taskwatch`/`idlewatch` use). Two
scenarios, 100 dirs x 100 files each: `files-into-existing-dirs` (dirs exist before `Watch`, 10,000 file writes) and
`new-tree` (dirs and files created after `Watch`, as a checkout of new directories). CPU is process user+sys from
`Getrusage` across the write and settle window.
Host: load1 0.50 at lock start; per-run `LOADAVG` 0.50 / 0.72 / 0.66 / 0.77 / 0.95.

| scenario | events delivered | rescans | debounced passes | write wall ms | CPU ms |
|---|---|---|---|---|---|
| files-into-existing-dirs | 20,000 in all 5 runs (10,000 Create + 10,000 Write) | 0 | 1 [1-4] | 174 [136-2810] | 330 [269-1532] |
| new-tree | 19,183-20,100 (about 2 per file) | 0 | 2 [1-4] | 2317 [1193-3357] | 2674 [314-3540] |

Events past `fswatch` are not coalesced per path: every file costs 2 events (Create then Write), so a 10,000-file
checkout hands 20,000 events to each consumer; the 200 ms debouncer in front of the consumer turns them into 1-4
passes. The new-tree scenario's wall time and CPU grow run over run (CPU 314 ms in run 1 to 3.5 s in run 5, same code,
same machine), which indicates the cost sits in per-directory watch setup (`watchTree` on each new dir, inotify add)
interacting with host state rather than a fixed price; the data are too noisy to give a median with meaning
(range shown). Board and repo refresh counts per checkout were not measured: this probe stops at the `fswatch` consumer
boundary; `ade/folderwatch.go`, `ade/taskwatch.go`, the gitclient repo watcher and `fileservice/watch.go` were not run
end to end against a 10,000-file checkout (needs a flow-harness test with a real worktree and board counters; the
analyst may order it if this item is taken).
Verdict: lever candidate only for the new-tree path (above 100 ms wall and up to 3.5 s CPU for 10,000 files in 100 new
dirs); the existing-dirs path costs 0.17 s wall / 0.33 s CPU and 1 pass, no lever.
Status: open for analyst (new-tree)

### P868-05b Git graph UI: `graph-scroll`
Command: `bunx playwright test -c apps/kira-space/playwright.perf.config.ts --project=perf graph-scroll` x3 (WebKit,
mocked graph stream, N=10000 commits). Host: load1 0.93 at lock start; the loop's `LOADAVG` read 0.93 / 1.78 / 2.14
at the starts of the 3 runs (other streams' load rose after the lock was taken; runs 2 and 3 are above the 1.0 gate
and are shown for the spread only).

| metric | run 1 | run 2 | run 3 |
|---|---|---|---|
| graph open to first rows, ms | 5075 | 4862 | 4793 |
| flick down 7934 px: p50 / p95 / max ms, frames over 50 ms | 16 / 23 / 34, 0 | 16 / 23 / 37, 0 | 16 / 22 / 29, 0 |
| flick up: p50 / p95 / max | 16 / 17 / 24 | 16 / 17 / 21 | n/a (output cut) |
| hard flick 16,601 px: p50 / p95 / max | 16 / 20 / 30 | 16 / 19 / 29 | n/a |
| RSS peak MB (start 543-567) | 593-602 | 589-604 | 587 |

No earlier `graph-scroll` figure is recorded in `docs/PERF.md` (no `graph-open` or `first rows` text), so there is no
regression comparison; against the Go side (`TestGraphStreamPerf` first chunk 180 ms, P868-05) the UI first rows
at 4.8-5.1 s for 10,000 commits is the number to look at: the wait is the UI side (decode, layout, first paint of the
graph under WPE software rendering), not the Go stream. It is above the 100 ms user-wait line, but the probe's N=10000
and WebKit WPE cost (JS 1.8x, DOM 2.9x slower than Chromium here) make absolute ms unreliable; Chromium was not run.
Scroll frames are at the 16 ms frame with p95 at most 23 ms: no lever for scroll.
Verdict: scroll: no lever. First rows 4.8-5.1 s: lever candidate for the analyst (compare with Chromium before acting;
tied to the known item "Space repo-graph specs time out on first paint under heavy load").
Status: open for analyst (first rows)

## Summary of baselines

| area | verdict | number that decides |
|---|---|---|
| 1 Startup | Go: `TaskBoard.Recover` 43 ms of 66 ms `Build` CPU (65%) but about 6-7% of cold start; frontend: single 4.35 MB entry chunk, about 290 ms long tasks of 565-595 ms to first card | lever (frontend entry chunk), Recover candidate |
| 2 Board backend | no lever | Warm 9.57 ms, Hit 64 ns, 50 repos x 200 tasks 62 ms |
| 3 Board frontend | lever | one push: 390-440 component updates, 8-11 `AdeTaskCard` updates for 10 mounted cards, 44-60 ms to paint |
| 4 Bridge round trips | ADE: no lever; review window: lever candidate | duplicated `review.fileDiff` on every file open, duplicated `review.comment.list` |
| 5 Git graph and review | Go and review UI: no lever (`markMany` 1506 files 0.85 s stays the known open item); graph UI first rows 4.8-5.1 s candidate | |
| 6 Trees and lists | ADE tree scroll: no lever; ADE tree expand 171 ms (5k) / 321 ms (50k) candidate; review `FileTree` at 50k: filter 811 ms, scroll p50 35 ms candidate | |
| 7 Watchers | new-tree path candidate (up to 3.5 s CPU for 10,000 files); existing dirs no lever | |
| 8 Memory | no lever, no growth; WebKit ade-idle +59.2 vs +33.4 recorded flagged | |
| 9 Grid | not measured: closed by §2.19 unless a budget fails; `budgets.spec.ts` was not run in this stage | |

Not measured: Studio tab switch and repo open bridge counts (no mocked world, no Docker), frame cost of a push while
scrolling the board, board and repo refresh counts per checkout in watchers (flow-harness test needed), query counts
per board build (`boardHarness` hides its `*sql.DB`), WebKit boot, `Profiler` CPU attribution of the 290 ms entry
chunk evaluation, `VirtualList.vue` consumers outside the two trees, area 9 grid budgets.

Probes added (report-only, committed): `internal/ade/board_scaled_bench_test.go`,
`internal/flows/adeflow/startup_probe_test.go`, `internal/fswatch/watch_perf_test.go`,
`tests/perf/{ade-calls,heap-ade-push,heap-startup,tree-lists}.spec.ts`, additions to `tests/perf/review-window.spec.ts`
(`REVIEWCALLS`, `REVIEWFLICK`).
