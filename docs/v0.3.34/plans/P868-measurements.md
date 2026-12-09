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

