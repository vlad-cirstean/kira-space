# P867 failures

Base commit: `87ad030e8c671659e5c42af71d715036a3841c8c` (branch `p867-b`).
Stage S1 (static scan) and S2 (repeat runs, time-boxed, see "S2 not run") done. S3 (robustness scan) not run yet.

Host: 4 CPUs shared with Streams A and C. S1 ran no heavy command, no machine lock. `load1` 2.34 at S1 start
(other streams active). Disk 12 GB free. `fs.inotify.max_user_instances` 128, 3 in use at S1 time.
No `docker` daemon, so Docker-gated code is read, not run.

Not coverable here: see section "Not coverable here" at the end.

Triage key used below: `risk` = goes to S2 as a targeted repro. `fine` = reason given.
Items marked "hypothesis" are S1 static findings. Triage (Opus) confirms or rejects each with codegraph and fills
`Root cause`, `Fix`, `Files to touch`, `Owner` where marked.

## Items

### P867-01 apps/kira-space/internal/connections/service_test.go
Kind: flake
Repro: `go test -race -count=40 ./apps/kira-space/internal/connections/`; not run (S1)
Symptom: 14 sites sleep 100 to 200 ms "to let Connect reach the blocked Backend.Connect" (lines 256, 293, 329, 374, 381, 388, 425, 433, 464, 467, 502, 665, 674, 691), then race Disconnect, Remove, Shutdown or MarkLost against it.
Root cause: hypothesis: `fakeBackend` exposes `connectCount` but no "entered and blocked" signal, so tests guess with a sleep; under load Connect has not reached the backend and the later assertion (state, connect count) sees another interleaving.
Fix: triage: wait on a backend-entered channel or `connectCount` poll, not a sleep.
Files to touch: candidate `apps/kira-space/internal/connections/service_test.go`
Owner: B
Status: fixed 59fa74be3: 13 sleeps replaced by connect/disconnect entry signals and `testx.WaitBlocked` on the parked Connect; the 200 ms and 300 ms absence windows stay (commented). `go test -race -count=1` ok. Rerun: pending (see Result draft)

### P867-02 apps/kira-space/internal/gitsession/{changerequests,subscriber,registry,walk}_test.go
Kind: flake
Repro: `go test -race -count=40 ./apps/kira-space/internal/gitsession/`; not run (S1)
Symptom: sleeps after a watcher `Fire` or `note` stand in for a debounce or refresh landing: changerequests_test 158, 191, 201, 256, 522; subscriber_test 93, 97 (20 ms, asserts delivered count); registry_test 126 (20 ms "let the short linger elapse", asserts registry state); walk_test 557 (100 ms before a `select`).
Root cause: hypothesis: fixed sleeps shorter than a debounce or linger under load, or longer than a window that must not elapse; no signal on the fake `Watcher`, `ghRunner` or registry.
Fix: triage: expose the event the sleep waits on (runner spawn counter poll with deadline, linger timer injected as fake clock).
Files to touch: candidate `apps/kira-space/internal/gitsession/{changerequests,subscriber,registry,walk}_test.go`
Owner: B
Status: fixed af96d1fda: `FireSettled` pump barrier, `WaitBlocked` on parked fetch, subscriber and walk goroutines; registry 20 ms is an absence window (kept, commented, not a defect). Rerun count 20 whole package: ok (idle)

### P867-03 apps/kira-space/internal/flows/windowflow/{termmove,tabmovemany}_test.go
Kind: flake
Repro: `go test -race -count=40 ./apps/kira-space/internal/flows/windowflow/`; not run (S1)
Symptom: `typeLine` then `time.Sleep(300 ms)` "the echo lands in the held buffer" (termmove 119, 255, 308; tabmovemany 250, 308), and 60 ms after `waitOut` "let the coalescer pass" (termmove 109, 192; tabmovemany 224). The assertion that follows depends on the echo having been held.
Root cause: hypothesis: positive wait on an async echo with a sleep; the hold buffer fills later under load, so the move or release sees an empty buffer.
Fix: triage: wait on the terminal's held-byte count (or the coalescer's flush event) for the typed marker.
Files to touch: candidate `apps/kira-space/internal/flows/windowflow/{termmove,tabmovemany}_test.go`
Owner: B
Status: fixed 7d39b45c1: waits on `Registry.HeldOutput` (new accessor) instead of 60 ms and 300 ms sleeps. Rerun: pending (see Result draft)

### P867-04 apps/kira-space/internal/flows/adeflow/{runner,artifactsopen}_test.go
Kind: flake
Repro: `go test -race -count=40 -run 'Runner|ArtifactsOpen' ./apps/kira-space/internal/flows/adeflow/`; not run (S1)
Symptom: runner_test 150 sleeps 300 ms "the echo lands in the held buffer" before `Terminal.Claim`; artifactsopen_test 129 sleeps 300 ms "push of step 2 and the first confirm settle", 135 sleeps 300 ms "well past the push window", then compares event sets.
Root cause: hypothesis: same family as P867-03; the settle window is a guess of the push coalesce time.
Fix: triage: wait on the held input or the board push event named in the comment.
Files to touch: candidate `apps/kira-space/internal/flows/adeflow/{runner,artifactsopen}_test.go`
Owner: B
Status: fixed 7d39b45c1 for `runner_test` (held-input wait). `artifactsopen_test` 129 and 135 not changed: quiescence settle for in-flight artifact confirm jobs with no idle signal; a signal needs `ade/board.go` `goTracked` (Stream C). S2: 0 failures in 40 idle and 69 loaded. Handed to C (Handover). Rerun: pending

### P867-05 internal/runner/daemon/session_test.go, internal/runner/runnertest/chaos_misc_test.go
Kind: flake
Repro: `go test -race -count=40 ./internal/runner/daemon/ ./internal/runner/runnertest/`; not run (S1)
Symptom: session_test 217 (50 ms after `attachAs("a",2)` before the stale attach), 407 (300 ms "let the flusher and meta settle" before copying the journal dir), 563 (300 ms before a stuck `Create` is asserted), 683 (100 ms "hook queues behind the blocked append"); chaos_misc_test 189 (150 ms "both attach streams are in place").
Root cause: hypothesis: attach, flush and queue states have no observable signal in the test seam; sleep guesses ordering.
Fix: triage: poll the session's attach generation, durable seq or queue length.
Files to touch: candidate `internal/runner/daemon/session_test.go`, `internal/runner/runnertest/chaos_misc_test.go`
Owner: B
Status: fixed 6761da8b2: attach, meta Pid, disk-full hit and hook queue signals; `isDone` for the chaos pair. Daemon count 40: ok. A new sibling race (P867-27) found and fixed in the same package

### P867-06 apps/kira-space/internal/ade/{remoteop,opdedupe,statewriter,rebasecheck}_test.go
Kind: flake
Repro: `go test -race -count=40 ./apps/kira-space/internal/ade/`; not run (S1)
Symptom: remoteop_test 74 (200 ms then `repoMutex.TryLock` must fail), opdedupe_test 44 (50 ms "let the joiner join" before cancelling the leader), statewriter_test 171 (3x coalesce then reads `w.loaded`), rebasecheck_test 158 (120 ms equals a retry backoff).
Root cause: hypothesis: positive waits on goroutine progress; opdedupe 44 cancels the leader before the joiner joined, which flips the asserted outcome.
Fix: triage: join-count or loaded flag poll; backoff through an injectable delay.
Files to touch: candidate the four test files above
Owner: B
Status: fixed a9b7d1f11: steered clock in `rebasecheck` (`now` field, production), `WaitBlocked` on `holdRemoteSlot` and `joinOp`, open counter for `stoppedHost`. Rerun: pending

### P867-07 apps/kira-space/internal/adapterhost/session_test.go, internal/agentmcp/{persist,mcp}_test.go
Kind: flake
Repro: `go test -race -count=40 ./apps/kira-space/internal/adapterhost/ ./internal/agentmcp/`; not run (S1)
Symptom: adapterhost session_test 54, 95 (20 ms after seed `enqueue` "so the writer pulled it"); agentmcp persist_test 181 and mcp_test 493 (100 and 200 ms "release reaches its delete while the write is parked").
Root cause: hypothesis: sleep stands in for "writer goroutine took the frame" and "release reached the lock".
Fix: triage: use the existing `store.entered` style handshake, or poll queue length.
Files to touch: candidate the three test files
Owner: B
Status: fixed a638dd38e: `queuedBytes==0` and `WaitBlocked("sync", unpersist)`, `fakeSpace` call wait. Rerun idle count 40 adapterhost and agentmcp: ok

### P867-08 internal/appevent/coalescer_test.go, internal/terminal/coalescer_hold_test.go, internal/scriptruns/scheduler_test.go, internal/shell/window_test.go
Kind: flake
Repro: `go test -race -count=40 ./internal/appevent/ ./internal/terminal/ ./internal/scriptruns/ ./internal/shell/`; not run (S1)
Symptom: coalescer_test 101, 104 (20 and 50 ms order pushes against a blocked flush); coalescer_hold_test 73, 79 (30 and 40 ms order hold, reown and adopt against a pusher); scheduler_test 212, 214 (50 ms after `Reload` before `clock.Advance`, the old cron must not fire); window_test 52, 73 (500 ms for a debounced `SetBounds`).
Root cause: hypothesis: ordering by sleep. scheduler_test 212: `Reload` not yet re-armed when the fake clock advances, so the old instant fires. window_test: positive wait of 500 ms on a debounce whose constant is not tied to the sleep.
Fix: triage: `clock.BlockUntil(1, ...)` after `Reload` (already used at 197); read the debounce constant for window_test.
Files to touch: candidate the four test files
Owner: B
Status: fixed 45c5f0d32 for appevent, scriptruns, shell `window_test`; terminal `coalescer_hold_test` not a defect (assertions are timing-independent), the shell detach 500 ms is an absence window (kept). Rerun idle count 40 appevent, scriptruns, terminal: ok; shell: ok after P867-24

### P867-09 apps/kira-space/internal/adapters/sqlite/sqlite_test.go
Kind: flake
Repro: `go test -race -count=40 -run 'Cancel|Abort|Pool' ./apps/kira-space/internal/adapters/sqlite/`; not run (S1). SQLite needs no Docker, so this package runs here.
Symptom: 941 (200 ms "let the statement actually start stepping"), 993 (200 ms "let op A hold the sole pooled connection"), 1013 (100 ms "let op B reach the blocking db.Conn(ctxB)"), then cancel and assert latency.
Root cause: hypothesis: no signal for "statement stepping" or "second op waiting in pool".
Fix: triage: progress handler counter or pool stats poll.
Files to touch: candidate `apps/kira-space/internal/adapters/sqlite/sqlite_test.go`
Owner: B
Status: fixed 874c9650f: `WaitBlocked` on `VdbeExec` (statement stepping) and `database/sql.(*DB).conn` (op B parked in the pool). Rerun `-run ^TestSqlite$/cancel` count 40 idle: 40/40 (S2 baseline 40/40, no failure to remove)

### P867-10 apps/kira-space/internal/flows/gitflow/matrix_test.go, flows/httpflow/wire_test.go
Kind: flake
Repro: `go test -race -count=40 -run 'Matrix|Stalled|Goroutine|Disconnect' ./apps/kira-space/internal/flows/gitflow/`; `go test -race -count=40 -run Wire ./apps/kira-space/internal/flows/httpflow/`; not run (S1)
Symptom: matrix_test 103 sleeps 150 ms ("No signal says the stream holds its walk yet", commented); 333 samples `runtime.NumGoroutine()` 50 ms after `runtime.GC()` as the leak baseline; httpflow wire_test 209 sleeps 100 ms after the server saw the request before `Ops.Cancel`.
Root cause: hypothesis: 103 and 209 sleep for a state the product does not expose; 333 baseline taken before background goroutines of the previous cycle exit (false leak report under load).
Fix: triage: stream-held signal (graphplane credit) for 103; `goroutinesSettled` for the baseline too.
Files to touch: candidate the two test files; maybe `internal/graphplane` (Owner C, see Handover) if a production signal is needed
Owner: B
Status: fixed f29758f40: `WaitBlocked("", "(*Walk).Stream")` (Stream holds the walk mutex while running) replaces the 150 ms sleep; `stableGoroutines` for the leak baseline; httpflow 100 ms before Cancel removed (Cancel is valid any time after the server saw the request). No production signal needed. Rerun httpflow count 40: ok; gitflow count 20: ok

### P867-11 wall-clock upper bounds in Go tests
Kind: flake
Repro: `go test -race -count=40 ./apps/kira-space/internal/adapterhost/ ./apps/kira-space/internal/adapters/ ./internal/shell/ ./apps/kira-space/internal/preconnect/`, then idle versus 8 busy loops; not run (S1)
Symptom: `elapsed > 20ms` for an unthrottled op (adapterhost/throttle_test 54, 78, 89); `elapsed > 100ms` (adapters/abort_test 39); `elapsed >= 200ms` (shell/quit_test 117); `elapsed >= settleWindow` and `< 1s` for a spawned `true` (preconnect/supervisor_test 83, 248, 317, 481).
Root cause: hypothesis: absolute latency ceilings tighter than a loaded 4-CPU runner meets (a process spawn or a goroutine wake-up exceeds 20 ms under load).
Fix: triage: assert the causal property (no timer armed, ack short-circuits) instead of a duration, or scale by a measured baseline.
Files to touch: candidate `apps/kira-space/internal/adapterhost/throttle_test.go`, `apps/kira-space/internal/adapters/abort_test.go`, `internal/shell/quit_test.go`, `apps/kira-space/internal/preconnect/supervisor_test.go`
Owner: B
Status: fixed 2e3deb9ad: abort test now parks issue until the test releases it, so a return before then proves the property (S2: 1/40 failed idle and loaded; now 40/40 idle). throttle bypass ceilings 20 ms to 3 s (the gate would wait about 10 s), unthrottled elapsed check dropped (registry assertion stays), quit ack test uses a 1 min timeout, preconnect elapsed bounds dropped or widened below the script delay. preconnect count 40: ok

### P867-12 apps/kira-space/internal/dbmcp/http_test.go
Kind: flake
Repro: `go test -count=1 -run TestBindHTTPRefusesFallbackOnPortConflict ./apps/kira-space/internal/dbmcp/` while another process holds 127.0.0.1:8766; not run (S1)
Symptom: line 15 listens on the fixed `DefaultPort` 8766 and calls `t.Skipf` if busy.
Root cause: hypothesis: the dev app, another stream or a parallel `go test ./...` of the same package holds 8766; the test then skips silently, so the refusal path goes unchecked.
Fix: triage: bind the port inside the test via an injectable `Config.Port` seam (exists: `cfg.Port`), assert the refusal for that port; no skip.
Files to touch: candidate `apps/kira-space/internal/dbmcp/http_test.go`
Owner: B
Status: fixed 2e3deb9ad: test occupies an OS-chosen port and passes it as `Config.Port`; no skip (skips baseline lowered)

### P867-13 unbounded retry goroutines in gitflow tests
Kind: leak
Repro: `go test -race -count=20 -run 'BoundWrites|CredentialRoutes' ./apps/kira-space/internal/flows/gitflow/` with goleak probe; not run (S1)
Symptom: `bound_writes_test.go:248` and `credential_routes_test.go:74` (`retryFetch`) loop `for { ... sleep 20ms }` with no deadline or ctx until the op slot frees.
Root cause: hypothesis: if the slot never frees (bug or aborted test) the goroutine outlives the test and holds the app; consumer channel is bounded by `time.After`, the producer is not.
Fix: triage: pass a ctx or deadline; join at cleanup.
Files to touch: candidate the two test files
Owner: B
Status: fixed f29758f40: both retry loops stop at a 2x`wait` deadline. gitflow count 20: ok

### P867-14 internal/adapterhost eventSub drain (production)
Kind: leak
Repro: S3 goleak probe: subscribe to `adapterhost` db events, drop the consumer without closing; not run (S1)
Symptom: `apps/kira-space/internal/adapterhost/host.go:118` `s.ch <- e` blocks on an unbuffered chan in `drain`; the queue before it is an unbounded slice.
Root cause: hypothesis: a consumer that stops reading without `close()` pins the goroutine and grows `queue` without bound (documented "lossless delivery"). Whether a real caller can abandon a sub is open.
Fix: triage: confirm callers with codegraph; add a ctx or a bounded drop policy only if a real path abandons it.
Files to touch: candidate `apps/kira-space/internal/adapterhost/host.go`
Owner: B
Status: not a defect: the only production caller (`oplog.DbSource.consume`) ranges the channel until `close`, and `Stop` unsubscribes, which flushes then closes; no path abandons a sub. Contract stated in the `Subscribe` doc (f29758f40)

### P867-15 Playwright `toPass()` blocks that re-perform an action (17 uses)
Kind: flake
Repro: `bunx playwright test --repeat-each=40 <spec>` idle and with `--workers=8` under 8 busy loops, per spec below; not run (S1)
Symptom: the block re-emits an event, re-clicks or re-hovers until a result shows, hiding the race: ui/consistency.spec 104 (emit `IPC.viewFind` until find widget visible), ui/studio/docker-restore.spec 124 (comment: "The push can land before the panel subscribes under load; re-emit until it shows"), mobile/consistency.spec 31 and mobile/agents.spec 33 (re-emit `kira:agent:event` until item visible), ui/repo-graph-badges 43, repo-graph-columns 30, repo-graph-keep-state 168 (Escape or click until detail panel toggles), ui/repo-review-interaction 143, ui/ade-v2-plan 285 and 342 (re-drag until slot shows), ui/studio/script-order 90 (re-drag), ui/studio/api-ui-consistency 437 and ui/studio/tree 543 (re-hover until tooltip), ui/studio/support/tree 43, workbench `scenarios/automationsLifecycle.ts` 155.
Root cause: hypothesis: no "subscribed or ready" signal (`data-*` state) on the receiving view; the test retries the stimulus until the listener exists. Per DEV_ENVIRONMENT this is a retry answering a load failure.
Fix: triage: add a ready signal to the product view or wait on an existing `data-state`; remove the retry. Pure re-read `toPass` (`repo-graph-widths` 51, `mobile/status` 78) is a poll and stays.
Files to touch: candidate the specs above; product views per triage (frontend, Owner B by default)
Owner: B
Status: fixed b01b75879 for the Wails-event cases (`consistency` find widget, `docker-restore` push): `waitForWailsListener` (the mock serves the runtime bundle with its listener map exposed) replaces re-emit loops; revealed a real race, P867-25. Kept as polls: `repo-graph-widths`, `mobile/status` (pure re-read). Not changed: mobile `consistency`/`agents` (the client subscribes per screen, no signal), the tooltip re-hovers (`tree`, `api-ui-consistency`, `support/tree` scroll), the re-drags (`script-order`, `ade-v2-plan` is Stream C), `repo-graph-*`/`repo-review-interaction` clicks (git-ui, Stream C), `automationsLifecycle`: no readiness signal exists and each needs a product `data-*` state in Stream C or shared views. Left open for a follow-up phase (Handover)

### P867-16 Playwright positive `waitForTimeout` (7 of 55 in specs)
Kind: flake
Repro: `bunx playwright test --repeat-each=40 <spec>` idle and under load; not run (S1)
Symptom: ui/studio/data-view.spec 729 ("Refresh invalidates the count asynchronously; no DOM signal marks it done", 200 ms then click); ui/studio/module-state.spec 109 (`scrollPersist + 200`) and 224 (1000 ms "after the wheel settles"); ui/ade-agent-port.spec 71 and 76 (150 and 80 ms scroll settle inside a 40-iteration loop); ipc/mariadb/mariadb.frontend.spec 19 (50 ms after `scrollTop = 0`, then reads the first gutter cell); ui/ade-v2-board-coalesce.spec 29 (300 ms then exact `before + 2`).
Root cause: hypothesis: waits on a render or debounce with no signal.
Fix: triage: wait on the real condition (`expect.poll`, a `data-*` state, the request log).
Files to touch: candidate the specs above
Owner: B
Status: fixed b01b75879: `data-view` waits on the refresh read, `module-state` wheel settle polls until the first line is stable, `ade-agent-port` reveal polls with frame-synced scroll steps (15 x 8 passes), `mariadb.frontend` 50 ms dropped (caller already polls). Not changed: `module-state` 109 (debounce persist, no observable signal; a flush on leave is a product change in grid code, Stream C) and `ade-v2-board-coalesce` 300 ms (absence window)

### P867-17 Playwright `.last()` and `.nth(k)` right after an add action
Kind: flake
Repro: `bunx playwright test --repeat-each=40 ui/studio/docker-edit.spec.ts ui/studio/http-request-body.spec.ts ui/studio/tab-filter-state.spec.ts ui/studio/grid-commit-roundtrip.spec.ts` idle and under load; not run (S1)
Symptom: 44 action calls through `.nth()` or `.last()` with no `expect` or poll on the list in the three lines before. Concrete: docker-edit.spec 190, 191, 264, 265, 269 (`...env-key').last().fill('B')` straight after an add-row click); http-request-body.spec 85 to 90 (`rows.nth(1)` after adding a form-data row).
Root cause: hypothesis: `.last()` re-resolves at fill time and can still pick the previous row before the new row renders, filling the wrong row.
Fix: triage: `await expect(rows).toHaveCount(n)` before each indexed action.
Files to touch: candidate the four specs, plus the other 11 files in the S1 list (Coverage)
Owner: B
Status: fixed b01b75879: `addKeyedRow` waits for the new row before filling in `docker-edit` (3 sites), `repo-services` asserts the row count before `.last()`. `http-request-body` `.nth(k)` is absolute-index (auto-waits): not a defect. Other `.last()` uses already follow a count assertion

### P867-18 apps/kira-space/tests/ui/approvals-alignment.spec.ts
Kind: flake
Repro: `bunx playwright test --repeat-each=10 --workers=1 ui/approvals-alignment.spec.ts` and `--workers=4`; not run (S1)
Symptom: module-level `approveRights`, `dtX`, `ddX` (lines 408 to 410) are pushed by every `checkItems` call and asserted once at the end of `checkItem` (491: `new Set(approveRights.map(Math.round)).size <= 1`). Two tests share them: line 528 (default viewport) and 642 (1400x900).
Root cause: hypothesis: when both tests run in one worker the set mixes two viewports, so the assertion depends on worker assignment and order.
Fix: triage: make the accumulators local to one `checkItems` call.
Files to touch: candidate `apps/kira-space/tests/ui/approvals-alignment.spec.ts`
Owner: B
Status: fixed b01b75879: accumulators are local to one `checkItems` call. approvals-alignment count 40 at workers 4: 80/80

### P867-19 Bun unit tests: global state not restored
Kind: flake
Repro: `bun run test:unit` ten times; `bun test <file> <other file>` pairs; not run (S1)
Symptom: tests/unit/studio/api-variables-reveal-grace-expiry.spec 21 and api-secret-reveal-expiry-round2.spec 26 replace `globalThis.setTimeout` for the whole await window (any other timer in that window is swallowed, and `captured` keeps the last call); tests/unit/studio/scan.spec 16 installs `requestAnimationFrame` and never restores; both reveal specs assign `control.variablesReveal` (module singleton) with no restore; `testing/unit/window.ts` sets a global `window` stub for every importer (53 files), documented.
Root cause: hypothesis: Bun runs spec files in one process with one module registry (`docs/architecture/testing.md`), so leftovers reach later files.
Fix: triage: save and restore in `afterEach`, capture the one delay by filtering on `ms`.
Files to touch: candidate the three specs; `packages/workbench/src/testing/unit/window.ts` unchanged
Owner: B
Status: fixed a6a6865b5: the reveal specs capture only the minutes-long grace timer and pass others through (the singleton `control` is already restored by `restoreAfterEach`); `scan.spec` restores `requestAnimationFrame`. bun tests: 24 pass

### P867-20 test timeout raised instead of cause found (46 `test.setTimeout`)
Kind: timeout
Repro: `bunx playwright test --project=ui --repeat-each=5 ui/studio/mutations.spec.ts ui/studio/cell-editor.spec.ts` under load; record per-test duration; not run (S1)
Symptom: comments cite CPU starvation: mutations.spec 160 to 162 ("hit the 60s default on a CPU-starved runner", 180 s), cell-editor.spec 225 to 226 ("leaves no headroom for this ~30s scenario", 120 s), slick-grid.spec 733 to 734 (240 s), plus 43 more at 90 to 300 s (full list in Coverage).
Root cause: hypothesis: scenarios of seven or more steps in one test, and app boot cost; either split the test or the cost belongs to Owner C (boot and render).
Fix: triage: per test, split by scenario or hand the boot cost to C; never raise again.
Files to touch: candidate `apps/kira-space/tests/ui/studio/{mutations,cell-editor}.spec.ts`
Owner: B (split), C (boot cost)
Status: not changed: no timeout raised. Splitting 46 long tests and the boot cost need measurement per test under load, with the boot half owned by Stream C; left for a follow-up phase (Handover)

### P867-21 apps/kira-space/tests/ui/studio/slick-grid.spec.ts and console-large-result.spec.ts (ui-timing)
Kind: flake
Repro: `bunx playwright test --project=ui-timing` idle, then `ui` project under load; not run (S1; ui-timing is Stream C's)
Symptom: slick-grid.spec 763 to 773 embeds a retry ("pass on the first clean of up to three" flings, comment: "A CPU-starved run can spike one fling"); 18 fixed `waitForTimeout` in scroll-trace steps; console-large-result.spec 13 fixed waits (500 to 4000 ms) before `expectResponsive` budgets.
Root cause: hypothesis: frame-time and responsiveness budgets measured on a shared CPU; the retry masks it. Budget ownership is C.
Fix: triage: handover to C (budget method); B drops the in-test retry only if C agrees.
Files to touch: candidate the two specs
Owner: C
Status: handed to Stream C (budget method owner); nothing changed here

## S2 repeat runs

Go flags for every row: `CGO_ENABLED=1 go test -race -shuffle=on -count=40 -run <risk tests of the S1 item> <pkg>`, one package per `flock` hold,
`-p 1` not needed (single package). `idle` = no busy loops (other streams may still run; start `load1` in the log); `load` = 8 busy loops,
15 s wait, then the run (`load1` 8 to 33 incl. other streams). Counts are top-level `--- PASS` lines (-v) out of runs.
Only each S1 item's risk tests ran, not whole packages (a whole package at count 40 does not fit a locked hold: `connections` is 80 s per count).

### S2 Go results

| Item | Pkg and tests | idle | load |
|---|---|---|---|
| P867-02 | gitsession (7 risk tests) | 280/280 | 280/280 |
| P867-03 | flows/windowflow `TestTerminalMove`, `TestTabMoveMany` | 40/40 runs pass (`ok`, 620 s) | 93 top-level passes, 0 failed, stopped by the 15 min cap (not 40 runs) |
| P867-04 | flows/adeflow `TestAgentSurvivesRestart`, `TestArtifactsOpen` | 40/40 runs pass (`ok`, 579 s) | 69 top-level passes, 0 failed, stopped by the 15 min cap |
| P867-05 | runner/daemon (4 tests) / runnertest `TestChaosConcurrentAttach` | pass x40 each | 160/160, 40/40 |
| P867-06 | ade (4 tests) | pass x40 (345 s) | 160/160 (765 s) |
| P867-07 | adapterhost (16 tests) / agentmcp (2 tests) | pass x40 each | 640/640, 80/80 |
| P867-08 | appevent / terminal / scriptruns / shell (3 tests) | pass x40 each | 40/40, 40/40, 40/40, 120/120 |
| P867-10 | flows/httpflow `TestTimeoutAndCancel` | pass x40 | 40/40 |
| P867-10 | flows/gitflow `TestConnectionCyclesLeakNothing`, `TestStalledStreamBlocksOnlyItsOwnConnection`, `TestGitServiceBoundWrites` | timed out at 12 min, 0 failed in what ran (`-v` not used, no count) | 28, 29 and 29 passes, 0 failed, stopped by the 15 min cap |
| P867-01 | connections (8 risk tests) | count 10 (not 40): 80/80, 449 s (about 45 s per count; count 40 does not fit a hold) | count 6: 48/48, 486 s |
| P867-09 | adapters/sqlite `TestSqlite/cancel*` (2 subtests, `-run '^TestSqlite$/cancel'`) | 40/40 | 40/40 |
| P867-13 | gitflow `TestCredentialRoutes`, `TestGitServiceBoundWrites` | `TestGitServiceBoundWrites` ran in the gitflow row above; `TestCredentialRoutes` not run (regex miss, S2 gap) | see gitflow row |
| P867-11 | preconnect (4 tests) | pass x40 | 160/160 |
| P867-11 | adapters `TestRunWithAbortRace_CallerCtxCancelledDoesNotReachIssue` | 39/40 (1 failed) | 39/40 (1 failed) |

### S2 Playwright results (load recipe: 8 busy loops, `--workers=8`, `--repeat-each=40`, project `ui` unless noted)

`PLAYWRIGHT_BROWSERS_PATH=/opt/pw-browsers`, reporter `list`, one group per `flock` hold, 15 min cap (G1 25 min). A capped group did not reach 40
repeats; the repeats reached are listed (passes / tests per file). `load1` after the loops was 8 to 21 (other streams add to it). 0 failures in every group.

| Group | Specs | Result |
|---|---|---|
| G1 | consistency, studio/docker-restore, repo-graph-badges, repo-graph-columns, repo-graph-keep-state | 1248 passed, 0 failed; capped at 24 of 40 repeats each (consistency 576, docker-restore 192, badges 72, columns 240, keep-state 168 passes) |
| G2 | repo-review-interaction, ade-v2-plan, studio/script-order, studio/api-ui-consistency, studio/tree | 675 passed, 0 failed; capped at 8 to 9 repeats of 40 |
| G3 | studio/docker-edit, studio/http-request-body, studio/data-view, studio/module-state, ade-agent-port | 420 passed, 0 failed; capped (docker-edit 144, http-request-body 54, module-state 54, ade-agent-port 150, data-view 18 passes) |
| G4 | ade-v2-board-coalesce, ui/module-state | 240/240, 0 failed, all 40 repeats |
| G5 | approvals-alignment (2 tests) | `--workers=4`: 80/80, 0 failed; `--workers=1`: 64/80, 0 failed, capped at 32 repeats |
| GM | mobile-ios `consistency`, `agents` | 240/240, 0 failed, all 40 repeats |
| GI | ipc-frontend `mariadb.frontend` | 40/40, 0 failed |


### S2 idle runs (no busy loops, 4 workers, other streams still running: `load1` 1.7 to 12)

| Input | Result |
|---|---|
| `go test -race -shuffle=on ./internal/runner/...` (fault suite, 32 seeds) | pass, 89 top-level tests, 128 s |
| `KIRA_RUNNER_SOAK=10m go test -race -run '^TestRunnerSoak$' ./internal/runner/runnertest` | pass, 612 s; 2869 sessions, 3 daemon kills, 9 client restarts; daemon fds 17 to 16, goroutines 21 to 15 |
| gitflow `TestCredentialRoutes` (`-count=20`, load) | 20/20, 246 s |
| bun `bun run test:unit` x10 | 10/10 runs, 2050 pass 0 fail each (26 s per run) |
| bun P867-19 trio (`api-variables-reveal-grace-expiry`, `api-secret-reveal-expiry-round2`, `scan`) in both orders x5 | 10/10, 24 pass each |
| mobile-ios `--repeat-each=5` (all specs) | 305 passed, 0 failed |
| mobile-insecure `--repeat-each=5` | 5/5 |
| ipc-frontend `--repeat-each=2` (all `*.frontend.spec.ts` present) | 14/14 |
| ui-clipboard `--repeat-each=5` | 30/30 |
| e2e-real `boot-real`, `multiwindow-real`, `prompts-two-windows-real`, `terminal-real` `--repeat-each=10`, `--workers=2` | 50/50 (10, 20, 10, 10), 370 s |
| ui-heap `--repeat-each=5` | 14/15: new failure P867-22 |
| `ui` project, one full pass, `--workers=4` (2610 tests listed) | 2478 started in the 45 min cap, 2477 passed, 1 failed (`ade-v2-workflow-layout` `an edit lays the graph out again`, P867-23); about 132 tests did not run (alphabetical tail after `ade-v2-review-working`) |
| `go test -race -shuffle=on -count=1 ./...` | capped at 40 min: 35 packages `ok`, 673 top-level passes, 0 failed, the full tree did not finish (the Docker-gated packages were not reached) |
| inotify sampling (`/proc/*/fd`, every 5 s, whole `ui` run and the Go runs) | max 9 instances in use of 128 (3 at idle) |
| known item "Space repo-graph specs time out on first paint under heavy load" | `repo-graph-badges`, `-columns`, `-keep-state` under the load recipe, 24 of 40 repeats each (G1 above): 0 failures; not reproduced, nothing recorded for C |

### New failures found in S2

### P867-22 apps/kira-space/tests/ui/studio/slick-grid-layers.spec.ts (P848 test, ui-heap)
Kind: flake
Repro: `PLAYWRIGHT_BROWSERS_PATH=/opt/pw-browsers bunx playwright test -c apps/kira-space/playwright.config.ts --project=ui-heap --repeat-each=40 --workers=4 tests/ui/studio/slick-grid-layers.spec.ts`; 6/40 failed idle (`P848` test only, `P859` 40/40), 0/40 under load (8 busy loops, `--workers=8`); first seen 1/5 in the ui-heap `--repeat-each=5` run; base same tree (no code changed in this campaign yet)
Symptom: `slick-grid-layers.spec.ts:79` `expect(await probe.canvasLayers()).toBe(0)` Received: 123 (the same value in all failures)
Root cause: hypothesis: line 79 samples the CDP layer count once, right after the vertical fling (`scrollTop += 3000`), a non-retrying read of a transient compositor state; line 70 (same read after the mid scroll) passes. Failure is idle-only (heavy load slows the scroll so layers drop first), which fits a race between the fling and layer release rather than a load-induced timeout. Triage confirms whether the layers are production (grid rows promoted by the fling, Owner C) or a late-sampled test read (`expect.poll` on `canvasLayers() === 0` for B).
Fix: triage: wait on the real signal (poll the layer count to 0) if the test is early; else production grid fix.
Files to touch: candidate `apps/kira-space/tests/ui/studio/slick-grid-layers.spec.ts`; production `apps/kira-space/frontend/src/studio/views/{grid,shared/slick}` if triage finds layers are real
Owner: B (test read) or C (production grid), triage decides
Status: fixed b01b75879 as a late read: the layer count is now polled to 0 for 10 s; the layers are released after the fling, they are not permanent (idle `--project=ui-heap --repeat-each=40 --workers=4`: 80/80, S2 baseline 34/40). No handover to C

### P867-23 apps/kira-space/tests/ui/ade-v2-workflow-layout.spec.ts ("an edit lays the graph out again")
Kind: flake
Repro: `PLAYWRIGHT_BROWSERS_PATH=/opt/pw-browsers bunx playwright test -c apps/kira-space/playwright.config.ts --project=ui --repeat-each=40 --workers=4 tests/ui/ade-v2-workflow-layout.spec.ts`; 1/40 idle (1/320 tests of the spec; also 1 failure in the full `ui` pass), 0/40 under load (`--workers=8`, 8 busy loops); base same tree
Symptom: `ade-v2-workflow-layout.spec.ts:114` `expect(added.y).toBeGreaterThan(last.y)` Expected: > 304 Received: 304
Root cause: hypothesis: line 108 waits for the new node to exist (`toHaveCount(1)`), then lines 112 and 113 read bounding boxes once (`box()`); the layout pass that moves the new node below `release` runs after the node mounts, so the read can see the node at its mount position (same y as `release`). A one-shot read of a position that settles after a layout pass. Triage confirms the layout pass is async (Vue Flow dimension measure plus layout) and picks the signal.
Fix: triage: `expect.poll` on the added node's y above the last node's y (the real layout result), or wait on a layout-done `data-*` state if one exists.
Files to touch: `apps/kira-space/tests/ui/ade-v2-workflow-layout.spec.ts`
Owner: B
Status: fixed b01b75879: polls the settled geometry (below, centred, end below) instead of one read. `--repeat-each=40 --workers=4`: 320/320 (S2: 1/40)

### P867-11 confirmed: apps/kira-space/internal/adapters/abort_test.go (`TestRunWithAbortRace_CallerCtxCancelledDoesNotReachIssue`)
Kind: flake
Repro: `go test -race -shuffle=on -count=40 -run '^TestRunWithAbortRace_CallerCtxCancelledDoesNotReachIssue$' ./apps/kira-space/internal/adapters/`; 1/40 idle, 1/40 under load; each time the first run in the process (run 1 of 40, 113 to 240 ms elapsed, runs 2 to 40 pass at about 200 ms test time). Standalone compiled test binary, `-test.count=1` x10: 10/10 failed at `load1` 27 and again 10/10 at `load1` 7 (other streams running, not a clean idle sample); in a `-test.count=3` run only run 1 fails (140 ms), runs 2 and 3 pass
Symptom: `abort_test.go:40: RunWithAbortRace returned after 113.367132ms, want it to return promptly on ctx.Done()`
Root cause: hypothesis: the `elapsed > 100*time.Millisecond` bound wraps a 20 ms cancel plus first-use cost of `-race` goroutine/timer setup in a cold process; the bound is a wall-clock guess, so `-count=1` (the normal CI run) hits the cold path every time under any load. Triage confirms with an idle `-count=1` loop.
Fix: triage: assert the return came before the 200 ms issue timer (the real contract: returns on `ctx.Done()` before issue finishes), not a fixed 100 ms.
Files to touch: `apps/kira-space/internal/adapters/abort_test.go`
Owner: B
Status: confirmed and fixed 2e3deb9ad (see P867-11 above): issue is parked until the test releases it, no wall-clock bound; count 40 idle: 40/40

### S2 not run (time-boxed) and S2 gaps

Not run, nothing known about them:
- `go test -race -shuffle=on -count=3 ./...` (one `-count=1` pass started, capped at 40 min, 35 packages done); `go test -race -count=5` over `flows/...` package by package; `KIRA_FLOW_COMPLETE=1` complete flows.
- Playwright `ui` second full pass, and the 132 tests after the first pass's cap; `ipc-frontend` second pass counted as `--repeat-each=2` (done); `ui-heap` and `ui-clipboard` `--repeat-each=5` done; `visual`, `ui-timing` (C).
- Whole-package `-count=40` for the S1 Go list: only each item's risk tests ran, except gitsession, connections (count 10 and 6), gitflow (capped), windowflow, adeflow (capped under load). Packages not run: `flows/dbmcpflow`, `flows/dockerflow` (Docker).
- Playwright S1 `risk` specs not in groups above: `studio/data-view` ran 18 passes only (2 repeats; capped by the 15 min G3 hold), `studio/docker-edit` 144, `studio/http-request-body` 54, `studio/module-state` 54 passes (G3 capped); `ade-v2-plan` 9, `repo-review-interaction` 9, `api-ui-consistency` 8, `script-order` 8, `tree` 8 repeats of 40 (G2 capped). A rerun with a longer hold or per-spec groups completes them.
- Idle repeats of G1 to G5 (only the load recipe ran) and of the gitsession/runner packages beyond the idle Go rows.
- The base-commit comparison: no production or test code changed, so the base is the same tree; P867-11, P867-22 and P867-23 are therefore old (they exist at the batch base `87ad030e8`).

## Handover

- To Stream A: `internal/docker/endpoint.go:194` builds `&http.Client{Transport: &http.Transport{TLSClientConfig: cfg}}` for TLS docker hosts with no dial or TLS-handshake timeout. Calls carry a ctx, so a caller with no deadline hangs on a dead remote host. Low risk; evidence is code only. Proposed: `DialContext` with a `net.Dialer{Timeout}` and `TLSHandshakeTimeout`.
- To Stream C: items P867-21 and the boot-cost half of P867-20. Also `packages/workbench/src/testing/ui/{perfProbe,heapProbe,memProbe}.ts` hold 25 `waitForTimeout` settle waits; they are measurement settles, `fine`, C-owned, no finding.
- To Stream C: P867-10 may need a production "stream holds its walk" signal in `internal/graphplane`; B first tries a test-only fix.

## Coverage (S1)

Go test files, scan root `apps internal packages`, `*_test.go` only (tests under `apps/kira-space/tests/claude` count; not run, opt-in).

| Pattern | Hits (files) | risk | Notes |
|---|---|---|---|
| `time.Sleep(` as a wait | 323 (153) | 62 | 88 inside bounded poll loops, 100 absence or by-design windows, 19 cancel-after-start, 11 simulated work, 43 Docker or real-`claude` gated (read only). Risks in P867-01 to 10. Per-hit list in appendix A |
| `time.After(` in `select` | 231 (118) | 0 | 214 selects, each with another exit; 0 time.After-only; 17 deadline channels in poll loops; 1 bare `<-time.After(5s)` in a fake server goroutine (fine, bounded by listener close) |
| polling loops without deadline | 91 `for {` loops | 2 | 18 look unbounded: 14 are reader loops, CAS loops, quiet-timer loops or `onClient` replay (fine); 2 retry goroutines are P867-13; 10 sleep-in-`for` candidates are fakes or CAS (fine) |
| `context.Background()` to blocking call | 1529 (231); 234 on a blocking verb | 0 | in-process fakes or local git; a hang ends at the package timeout (default 10 m), not a flake |
| `t.Parallel()` beside shared state | 465 (63 files, 11 packages) | 0 | package-var writes (`stateIdle`, `serverStreamFn`, two regexps) sit in serial tests, which finish before parallel ones resume; `os.Setenv` only in two `TestMain`; no `os.Chdir`; temp paths all `t.TempDir()`; `/tmp/...` literals are inert strings |
| fixed ports | 101 (40) | 1 | 3 real fixed listeners: `dbmcp/http_test.go:15` (P867-12), `mobileflow/phone_test.go:35` (`freePort` probe in 20000 to 30000 with retry, fine), `dbmcpflow/mcp_test.go:593` (re-bind of the harness port, fine); rest are string literals or closed ports `:1`, `:9` |
| goroutines started, never joined | 369 `go` in 288 funcs | 1 | 18 funcs with no visible join: 12 async helpers returning a channel, rest bounded by conn close; real: P867-13 |
| `t.Cleanup` order | 386 (202); 57 funcs with 2 or more | 0 | LIFO assumptions are commented (redis, postgres, mysqlfamily, `runner/daemon/session_test.go:312`) |
| map iteration in assertions | 148 ranges over map vars | 0 | 24 order-looking (append or concat, no later sort): all feed set comparisons, counts or seed data; `grpc_test.go:145` and `grpcflow/helpers_test.go:185` seed vars in map order, contracts sort by id (fine) |
| `time.Now` vs fixed values | 322 (125); 36 `elapsed`/`Since` bounds | 9 | no date-literal comparisons; 9 tight upper bounds in P867-11; rest are generous (2 to 5 s) |
| inotify per parallel test | 20 (7) | 0 | 6 files inject a fake `Watcher`; real watchers only in flows, one package at a time; limit 128, 3 in use. Recheck in S2 under `-p` full run |

Playwright and workbench testing (`apps/kira-space/tests/{ui,mobile,ipc,visual,e2e-real}`, `packages/workbench/src/testing`):

| Pattern | Hits (files) | risk | Notes |
|---|---|---|---|
| `waitForTimeout` | 111 (43) | 7 (P867-16) | 25 perf-probe settles (C), 31 slick-grid and console-large timing (P867-21, C), 55 in specs: 7 risk, 48 fine (about 34 bounded absence windows with a comment or an adjacent count, `list-keyboard` 905 and 908 wait out a timer, drag and capture helpers documented). Per-hit list in appendix B |
| `setTimeout` sleeps | 64 (40) | 0 | 46 `test.setTimeout` (P867-20); 7 real sleep promises (`slick-grid` 453 pacing, `perf` 81, `slick-grid-layers` 152, e2e-real build lock and server poll with deadline, unit `sleep` helper): fine; rest SQL `pg_sleep` strings |
| per-call `timeout:` above default | 318 (96); 235 above 5 s, 83 at or below | 0 | 147 at 15 s, 65 at 10 s; 60 s only in `console-large-result` and `proof-image`, 75 s in `prompts-two-windows-real:39`. Each is an explicit wait for boot, Monaco or a stream; none is paired with a retry. Boot cost goes to C if S2 shows it |
| non-retrying `expect(await ...)` | 419 total; 21 of the textContent, count, attribute family | 0 | sampled the 22 positive mock-log reads (`gitStreamRequests`, `gitStreamParams`, `count(page, ...)`): each follows a visible UI result of the same request (fine) |
| `.first()` / `.nth()` / `.last()` | 776 / 348 / 53 | 1 (P867-17) | 114 actions via `nth` or `last`; 44 with no list expectation nearby, in 20 files; risks in docker-edit, http-request-body, tab-filter-state, grid-commit-roundtrip, plus 16 singles |
| `Date.now` / `new Date()` in fixtures | 110 (56) | 0 | countdown fixtures are masked in visual specs or clock-paused; relative ages (-330 s, -3.5 h) far from a rounding boundary |
| `describe.serial`, shared module state | 0 serial; 44 module-level `let` or collections | 1 (P867-18) | per-worker; only `approvals-alignment` 408 to 410 is asserted across tests |
| routes after navigation | 9 `route` (8 files), 16 `goto` | 0 | mobile `app()` fixture navigates on demand, so `route` before it is first; `proof-markdown:137` and `grpc-request:303` register after load by design (intercept later requests) |
| missing `await` | 5 action lines, 0 web-first `expect` | 0 | all 5 sit inside `page.evaluate` DOM code |
| `toPass()` retries | 17 | 15 (P867-15) | 2 are pure re-reads |
| `test.skip` and `fixme` | 6 | 0 | Docker or browser gates (e2e-real Docker 5, `native-copy` Chromium only) |

Bun unit tests: `test.useFakeTimers` 0, `spyOn` 6 (all restored), `mock.module` 1 (`wailsRuntime.ts`, documented), global assignments 15 (P867-19 risks 4, rest restored or `vm` sandbox).

Production waits (non-test Go, excluding test-support packages):

| Pattern | Hits | risk | Notes |
|---|---|---|---|
| `time.Sleep` | 3 | 0 | `ade/runs.go:1439` outcome write retry (3 tries, `outcomeWriteGap`), `preconnect/supervisor.go:524` group poll (`groupPoll`, ends on ESRCH), `cmd/g1measure` tool |
| `select {}` | 0 | 0 | |
| unbounded channel send | 190 regex hits, 12 real sends | 1 (P867-14) | result channels are `make(chan T, 1)` with one sender; `adapterhost/host.go:118` is the open one |
| exec without ctx | 7 `exec.Command` | 0 | `preconnect/supervisor.go:297` (user script, group-killed by `Stop`), `editorlaunch` (detached by design), `appupdate/install.go:263` (selects on ctx and exit), `keepawake/caffeinate.go:54` (reaped), `layeringtest` (dev tool), `gitclient/discovery.go:53` `xcode-select -p` macOS only (no timeout, low) |
| HTTP, gRPC, dial without bound | 7 clients, 7 dials | 0 | every call carries a request ctx; dials use `net.Dialer{Timeout}` except `docker/endpoint.go:194` (Handover to A) |

S1 stage-S2 inputs recommended (targeted repros, in order of expected yield):

1. Go packages from P867-01 to 11: `go test -race -count=40` per package idle, then under the 8-busy-loop recipe: `connections`, `gitsession`, `flows/windowflow`, `flows/adeflow` (`Runner`, `ArtifactsOpen`), `runner/daemon`, `runner/runnertest`, `ade`, `adapterhost`, `agentmcp`, `appevent`, `terminal`, `scriptruns`, `shell`, `adapters/sqlite`, `flows/gitflow`, `flows/httpflow`, `preconnect`, `adapters`.
2. Playwright `--repeat-each=40` under load: `consistency`, `studio/docker-restore`, `mobile/consistency`, `mobile/agents`, `repo-graph-badges`, `repo-graph-columns`, `repo-graph-keep-state`, `repo-review-interaction`, `ade-v2-plan`, `studio/script-order`, `studio/api-ui-consistency`, `studio/tree`, `studio/docker-edit`, `studio/http-request-body`, `studio/data-view`, `studio/module-state`, `ade-agent-port`, `ade-v2-board-coalesce`, `approvals-alignment` (`--workers=1` and `4`), `ipc/mariadb` frontend.
3. `bun test <spec> <spec>` pairs for P867-19, then `bun run test:unit` x10.
4. S2 full Go run with `-p` default: sample `/proc/*/fd` inotify count during it.

## Not coverable here

- Docker: `flows/dockerflow` (43 sleep hits read only), `flows/dbmcpflow` container parts, `adapters/{redis,mongo,kafka,clickhouse,mysqlfamily,postgres,s3,sqs}` conformance suites, `ipcfixture/mariadb`, `hosts/dockerhost`, Studio `e2e-real` container specs, `test:matrix`, `test:compat`. Their fixed sleeps 200 to 1500 ms "let the statement reach the server" before a cancel (redis 892, mysqlfamily 1159, clickhouse 731, mongo 1119, kafka 793) are the same family as P867-09 and are read from code only.
- Real `claude` tests (`apps/kira-space/tests/claude/**`): 24 fixed sleeps paced by the TUI; out of campaign.
- macOS only code (`enforce_darwin_test.go`, `xcode-select`, fsevents): not run.
- Visual pixel tier beyond one pass, `ui-timing` budgets: Stream C.

## Appendix A: Go `time.Sleep` per hit

Format `<line><class>`: P bounded poll loop (fine), N absence window or by-design time (fine), C delay before cancel, result same either side (fine), W simulated work inside a fake (fine), D Docker or real `claude` gated (not run), R risk (P867-01 to 10).

- `apps/kira-space/tests/claude/details_spike_stubs_test.go`: 300D
- `apps/kira-space/tests/claude/helpers_test.go`: 381D 407D
- `apps/kira-space/tests/claude/ade_test.go`: 244D 321D
- `apps/kira-space/tests/claude/review_test.go`: 139D
- `apps/kira-space/tests/claude/settings_test.go`: 73D 77D 106D
- `apps/kira-space/tests/claude/resume_test.go`: 289D 311D
- `apps/kira-space/tests/claude/hooks_test.go`: 31D 50D 232D
- `apps/kira-space/internal/dbmcp/explain_approval_test.go`: 56N
- `apps/kira-space/internal/dbmcp/run_query_approval_test.go`: 154N
- `apps/kira-space/internal/localauth/localauth_test.go`: 162W
- `apps/kira-space/internal/grpcclient/testserver_test.go`: 127P 193P
- `apps/kira-space/internal/grpcclient/call_test.go`: 154C
- `apps/kira-space/internal/gitaskpass/broker_test.go`: 249C 280C
- `apps/kira-space/internal/mobileterm/serve_test.go`: 87P
- `apps/kira-space/internal/graphplane/plane_test.go`: 148P
- `apps/kira-space/internal/tree/service_test.go`: 127N
- `apps/kira-space/internal/gitsession/walk_test.go`: 557R
- `apps/kira-space/internal/gitsession/incremental_test.go`: 471P
- `apps/kira-space/internal/gitsession/concurrency_test.go`: 177P
- `apps/kira-space/internal/gitsession/changerequests_test.go`: 158R 169P 179P 191R 201R 256R 522R
- `apps/kira-space/internal/gitsession/registry_test.go`: 126R
- `apps/kira-space/internal/gitsession/conn_test.go`: 440C
- `apps/kira-space/internal/gitsession/subscriber_test.go`: 93R 97R
- `apps/kira-space/internal/gitrpc/settings_test.go`: 150P 391N
- `apps/kira-space/internal/ipcfixture/mariadb_test.go`: 152D
- `apps/kira-space/internal/flows/httpflow/helpers_test.go`: 79P 144P
- `apps/kira-space/internal/flows/httpflow/wire_test.go`: 209R
- `apps/kira-space/internal/flows/adeflow/hostlink_test.go`: 159P
- `apps/kira-space/internal/flows/adeflow/review_working_review_test.go`: 159P
- `apps/kira-space/internal/flows/adeflow/reviewconvert_test.go`: 61P
- `apps/kira-space/internal/flows/adeflow/runner_test.go`: 135N 150R
- `apps/kira-space/internal/flows/adeflow/handover_conflict_test.go`: 25N
- `apps/kira-space/internal/flows/adeflow/taskfiles_test.go`: 405P 458N
- `apps/kira-space/internal/flows/adeflow/review_rereview_test.go`: 123P
- `apps/kira-space/internal/flows/adeflow/adhoc_test.go`: 60N
- `apps/kira-space/internal/flows/adeflow/artifactsopen_test.go`: 129R 135R
- `apps/kira-space/internal/flows/adeflow/detailsrules_test.go`: 86N
- `apps/kira-space/internal/flows/adeflow/resume_test.go`: 217N 225N
- `apps/kira-space/internal/flows/adeflow/sessionrestore_test.go`: 201P 310N
- `apps/kira-space/internal/flows/adeflow/ramprobe_test.go`: 330N 343N 358N
- `apps/kira-space/internal/flows/adeflow/detailsautoupdate_test.go`: 73W 100P 103P 130N 163N 167N
- `apps/kira-space/internal/flows/adeflow/detailswatch_test.go`: 209N
- `apps/kira-space/internal/flows/adeflow/workflowfiles_test.go`: 59N 116N
- `apps/kira-space/internal/flows/dockerflow/restore_test.go`: 267D 442D
- `apps/kira-space/internal/flows/dockerflow/streams_test.go`: 41D 51D 54D 96D 255D
- `apps/kira-space/internal/flows/dockerflow/helpers_test.go`: 147D
- `apps/kira-space/internal/flows/dbflow/preconnect_test.go`: 223P 240P
- `apps/kira-space/internal/flows/dbflow/s3_transfer_test.go`: 91P
- `apps/kira-space/internal/flows/dbflow/console_large_test.go`: 88P
- `apps/kira-space/internal/flows/notifyflow/notify_test.go`: 118N 145N 162R 174N 262N 414N 426N 440N 541N 559N
- `apps/kira-space/internal/flows/usageflow/usage_test.go`: 93N
- `apps/kira-space/internal/flows/promptflow/prompts_test.go`: 138P
- `apps/kira-space/internal/flows/gitflow/matrix_test.go`: 103R 258N 282N 333R
- `apps/kira-space/internal/flows/gitflow/bound_writes_test.go`: 254N
- `apps/kira-space/internal/flows/gitflow/credential_routes_test.go`: 81N
- `apps/kira-space/internal/flows/appflow/window_test.go`: 124N
- `apps/kira-space/internal/flows/apiflow/helpers_test.go`: 79P
- `apps/kira-space/internal/flows/apiflow/configfiles_test.go`: 35P
- `apps/kira-space/internal/flows/grpcflow/helpers_test.go`: 108P 119P
- `apps/kira-space/internal/flows/dbmcpflow/browse_test.go`: 294N
- `apps/kira-space/internal/flows/dbmcpflow/expensive_test.go`: 150P
- `apps/kira-space/internal/flows/dbmcpflow/review_test.go`: 363N
- `apps/kira-space/internal/flows/dbmcpflow/ids_test.go`: 42P
- `apps/kira-space/internal/flows/dbmcpflow/exemption_test.go`: 236N
- `apps/kira-space/internal/flows/dbmcpflow/focus_test.go`: 91N
- `apps/kira-space/internal/flows/windowflow/studiowindows_test.go`: 206N
- `apps/kira-space/internal/flows/windowflow/termmove_test.go`: 50P 109R 119R 175P 192R 214P 241P 255R 308R
- `apps/kira-space/internal/flows/windowflow/tabmovemany_test.go`: 224R 250R 308R 342P
- `apps/kira-space/internal/flows/termflow/smart_rules_test.go`: 513N
- `apps/kira-space/internal/flows/termflow/restore_test.go`: 256N 267N
- `apps/kira-space/internal/flows/termflow/terminal_test.go`: 213N
- `apps/kira-space/internal/flows/reviewflow/removed_test.go`: 159P
- `apps/kira-space/internal/flows/configsyncflow/repos_watch_test.go`: 50P
- `apps/kira-space/internal/flows/githostflow/sync_test.go`: 87P 320P
- `apps/kira-space/internal/flows/repoflow/helpers_test.go`: 60P
- `apps/kira-space/internal/flows/proofflow/stale_test.go`: 55N 92P 98P 144N
- `apps/kira-space/internal/gitclient/runner_test.go`: 202C 253C 262N 312C
- `apps/kira-space/internal/gitclient/repo_test.go`: 39W 69W 104W 141P 216W 221N
- `apps/kira-space/internal/gitclient/logsession/session_test.go`: 153N 242N 377C
- `apps/kira-space/internal/gitclient/catfile/catfile_test.go`: 652C
- `apps/kira-space/internal/mobileweb/integration_test.go`: 61P 202P
- `apps/kira-space/internal/mobileweb/idempotency_test.go`: 87N
- `apps/kira-space/internal/connections/service_test.go`: 256R 293R 329R 374R 381R 388R 425R 433R 464R 467R 502R 599N 613N 665R 674R 691R
- `apps/kira-space/internal/ade/board_deadline_test.go`: 48P 146N 188P
- `apps/kira-space/internal/ade/folders_test.go`: 150P
- `apps/kira-space/internal/ade/workflows_test.go`: 29P
- `apps/kira-space/internal/ade/board_bench_test.go`: 75N
- `apps/kira-space/internal/ade/runengine_wave4_test.go`: 107N 159N 190N
- `apps/kira-space/internal/ade/tracker_test.go`: 617N
- `apps/kira-space/internal/ade/opdedupe_test.go`: 44R
- `apps/kira-space/internal/ade/runengine_test.go`: 105N 533N
- `apps/kira-space/internal/ade/board_refresh_test.go`: 45N
- `apps/kira-space/internal/ade/rebasecheck_test.go`: 151P 158R 168P
- `apps/kira-space/internal/ade/remoteop_test.go`: 74R
- `apps/kira-space/internal/ade/statewriter_test.go`: 39P 57N 121N 171R
- `apps/kira-space/internal/adapterhost/throttle_test.go`: 126P 202P 257N
- `apps/kira-space/internal/adapterhost/session_test.go`: 54R 95R
- `apps/kira-space/internal/adapterhost/statement_timeout_test.go`: 84W 102W 107C 119W
- `apps/kira-space/internal/adapterhost/host_test.go`: 219N
- `apps/kira-space/internal/preconnect/supervisor_test.go`: 156N 174N
- `apps/kira-space/internal/keptvars/store_test.go`: 284N
- `apps/kira-space/internal/gitprepare/runner_test.go`: 99C
- `apps/kira-space/internal/gitprepare/runner_internal_test.go`: 47C 59N 111P 122N
- `apps/kira-space/internal/mcpauth/token_test.go`: 157N
- `apps/kira-space/internal/gitcred/relay_test.go`: 33P
- `apps/kira-space/internal/githost/github/runner_test.go`: 108N
- `apps/kira-space/internal/httpclient/client_test.go`: 259C 280C
- `apps/kira-space/internal/configsync/refresh_test.go`: 38P
- `apps/kira-space/internal/bridge/mobilenet_test.go`: 173P
- `apps/kira-space/internal/adapters/redis/redis_test.go`: 863D 868D 892D
- `apps/kira-space/internal/adapters/redis/connset_wiring_test.go`: 30D
- `apps/kira-space/internal/adapters/sqs/sqs_test.go`: 508D 588D
- `apps/kira-space/internal/adapters/postgres/postgres_test.go`: 495D
- `apps/kira-space/internal/adapters/postgres/connset_wiring_test.go`: 33D
- `apps/kira-space/internal/adapters/connguard_test.go`: 29C
- `apps/kira-space/internal/adapters/sqlite/sqlite_test.go`: 939P 941R 991P 993R 1013R
- `apps/kira-space/internal/adapters/mysqlfamily/mysqlfamily_test.go`: 1157D 1159D 1203D
- `apps/kira-space/internal/adapters/mysqlfamily/connset_wiring_test.go`: 32D
- `apps/kira-space/internal/adapters/abort_test.go`: 18C
- `apps/kira-space/internal/adapters/connset_test.go`: 92W
- `apps/kira-space/internal/adapters/kafka/kafka_test.go`: 752D 793D
- `apps/kira-space/internal/adapters/mongo/mongo_test.go`: 1023D 1065D 1119D
- `apps/kira-space/internal/adapters/clickhouse/clickhouse_test.go`: 729D 731D 773D
- `internal/terminal/session_linux_test.go`: 54N
- `internal/terminal/coalescer_hold_test.go`: 69N 73R 79R 84C
- `internal/terminal/session_test.go`: 59P 215N 248N 263N
- `internal/runner/proto/mux_test.go`: 58N
- `internal/runner/daemon/server_test.go`: 447N
- `internal/runner/daemon/stale_test.go`: 28P
- `internal/runner/daemon/session_test.go`: 217R 273P 315N 325P 407R 563R 603P 605P 679P 683R
- `internal/runner/runnertest/soak_test.go`: 272N 294P
- `internal/runner/runnertest/scenario_test.go`: 56N
- `internal/runner/runnertest/chaos_misc_test.go`: 77P 91N 183N 189R
- `internal/runner/runnertest/model_test.go`: 96P 174P
- `internal/runner/runnertest/chaos_journal_test.go`: 167N
- `internal/runner/runnertest/chaos_process_test.go`: 44P 159N
- `internal/runner/client/client_test.go`: 118P
- `internal/harness/claude/hooks/server_test.go`: 88P
- `internal/harness/claude/usermcp_test.go`: 76C
- `internal/harness/eventqueue_test.go`: 84N 99N 108N
- `internal/appevent/coalescer_test.go`: 62P 101R 104R
- `internal/scriptruns/scheduler_test.go`: 127P 197N 212R 214R 242N 311P 372P
- `internal/appupdate/checker_test.go`: 36W
- `internal/docker/stats_test.go`: 136N 178P
- `internal/docker/engine_test.go`: 51N 133P 229N
- `internal/agentmcp/persist_test.go`: 181R
- `internal/agentmcp/mcp_test.go`: 493R
- `internal/shell/quit_test.go`: 107P 174P 195P 228P
- `internal/shell/window_test.go`: 52R 73R
- `internal/agentsandbox/watcher_test.go`: 47N 59P 81P
- `internal/bytelru/bytelru_test.go`: 121N
- `internal/toolexec/exec_test.go`: 43P 82C 93P 117N
- `internal/fswatch/debounce_test.go`: 55N

## Appendix B: Playwright `waitForTimeout` per hit (specs, 55)

Risk (P867-16): data-view 729, module-state 109 and 224, ade-agent-port 71 and 76, ipc/mariadb.frontend 19, ade-v2-board-coalesce 29.
Fine, bounded absence window (asserts nothing happened): session-restore 238, ade-v2-details-autoupdate 115, 155, 170, automations-mcp 181, ui-leftovers 631, ade-v2-launch 170, ade-v2-workflows 85, single-select-toggles 74, repo-workspace 364 and 457, ade-v2-review 510, repo-order 113, repo-file-edit 200, ade-v2-board-coalesce 44, terminal-links 57 and 64, tree 196, grid-commit-in-flight 137, mcp-prepare 119, sql-schema 306, proof-stale 76 and 129, autocomplete 534, 623 and 684, tab-window-move 86, 105 and 215, tab-switch-retention 50, 90 and 98, ade-v2-artifacts-open 75, ade-v2-session-status 96, repo-graph-change-request-index 151, mobile/terminal 100, approvals-alignment 398 and 624, budgets 492.
Fine, waits out a timer only longer (never early): list-keyboard 905 and 908.
Fine, helper pacing, documented or no assertion after: proof-window 325, mobile/writes 75, drag.ts 27 and 40, capture.ts 199, automationsLifecycle 150, freezeProbe 93 (inside a deadline loop).

### P867-24 apps/kira-space/internal/shell/quit_test.go (`TestSecondShouldQuitReturnsTrue`)
Kind: flake
Repro: `go test -race -shuffle=on -count=40 ./apps/kira-space/internal/shell/`; 1/40 (found by the P867-08 rerun)
Root cause: the `done` flag is stored after the teardown channel closes, so a read right after the first `ShouldQuit` can see false.
Fix: `testx.WaitUntil(t, time.Second, q.ShouldQuit)`.
Owner: B
Status: fixed 280d8971c; shell count 40: ok

### P867-25 packages/docker-ui/src/queries.ts (production race, found by `consistency` + `docker-restore` x40)
Kind: product race (6 of 1274 failed: "a pushed pending state shows the banner")
Root cause: a restoreState/status fetch response (or its refetch) lands after a Wails push and overwrites the pushed value.
Fix: `pushedAt` map, `pushData` and `fetchUnlessPushed` in `queries.ts`, used by the status and restore queryFns and by `useDockerLiveSync`; the push spec seeds mock state to match. Note: `ui` runs the built bundle, rebuild with `bun run build:test` after frontend changes.
Owner: B
Status: fixed 8d78b2bf4 and 27ea5d41f; docker-restore x40 at workers 4: 320/320

### P867-26 apps/kira-space/internal/hosts/manager.go (production data race)
Kind: DATA RACE, found by `go test -race` on adeflow `TestHostAgentSurvivesRestart`
Root cause: exported field `OnChange` written by `appwire` Build while runner client goroutines read it.
Fix: field unexported; `SetOnChange` under `m.mu`; `update` copies it inside the lock; `appwire/hosts.go` and the manager test use the setter.
Owner: B
Status: fixed 95f018766

### P867-27 internal/runner/daemon/session_test.go (`TestPipeSessionLinesAndExit`)
Kind: flake (empty stdout `got:`)
Root cause: the Stdin write goroutine could lose to `CloseInput`.
Fix: `spec.Stdin` and `spec.CloseStdin` instead of `s.CloseInput()`.
Owner: B
Status: fixed e95f114c7; daemon count 40: ok

### Handover (Stream B to C and follow-up)
- C: `adeflow/artifactsopen_test.go` 129 and 135 quiescence settle needs an idle signal in `ade/board.go` (`goTracked`); P867-20 boot cost and test split; P867-21; Playwright toPass re-hovers and re-drags in git-ui, repo-graph and ade-v2 plan areas; `module-state` 109 persist flush.
- A: `internal/docker/endpoint.go:194` has no dial or TLS timeout.
- Follow-up phase: mobile `waitForQuestion` toPass blocks (per-screen subscription seam), tooltip re-hover blocks.

### Result draft (Stream B)
Fixed in code: P867-01..13, 15 (partly), 16 (mostly), 17, 18, 19, 22..27; R2-06, R2-09, R1-02 client. Not a defect: P867-14, terminal `coalescer_hold`, registry linger, http-request-body `nth`. Handed over: P867-20, 21, artifactsopen. Reruns (idle, `-race -shuffle=on`, one package per lock hold): abort 40/40, sqlite cancel x40, preconnect x40, httpflow x40, gitflow x20, adapterhost+agentmcp x40, appevent/scriptruns/terminal x40, gitsession x20, daemon x40, shell x40; Playwright `--repeat-each=40 --workers=4`: slick-grid-layers 80/80, workflow-layout 320/320, approvals 80/80, data-view+module-state 160/160, agent-port+repo-services+docker-edit 720/720, docker-restore 320/320. Timed out (default or 44m `-timeout`, not failures): runnertest count 20 (about 130 s per count), connections, windowflow, adeflow, ade at high counts. Pending when written: reruns of ade, hosts, connections, windowflow, adeflow, runnertest at reduced counts, and the final gap runs (`-count=3 ./...`, flows count 5, second `ui` pass); see the final report for the outcome.

## Handover: integration pass results

Done:
- `adeflow` artifactsopen test: both sleeps replaced by `testx.WaitUntil(..., AdeBoard.Idle)`.
  `TaskBoard.Idle` is true when the `busy` counter (every `track`ed goroutine, incl. the push timer
  flush) is 0, no push timer is pending and no push is queued.
- `toPass` re-hover and re-click blocks removed: repo-graph columns/badges/keep-state (single action
  then `toHaveCount`), tree tooltip, monaco hover, repo-review scroll, ade-v2-plan drag aim (wait for
  `data-dragging`, aim, wait until the target box stops moving, aim again).
- Module-state persist wait: product fix, not a test fix. `SlickGridHost` flushed nothing when the
  tab switched inside the 300 ms scroll debounce; `onBeforeUnmount` now flushes a due patch. The
  `waitForTimeout(scrollPersist + 200)` is gone.
- Load runs (8 busy loops): repo-graph x3 specs 400/400; tree, api-ui-consistency,
  repo-review-interaction 0 failures at repeat 5; ade-v2-plan drag tests 75/75 at repeat 15;
  module-state 24/24 at repeat 8.

Open (recorded, not half-done):
- P867-20, the 46 raised `test.setTimeout` calls (ui/studio ~37, e2e-real 3, perf 20+). Causes by
  group: seeded 10k to 1M row grids and clipboard round-trips (slick-grid, grid-*, mask-copy,
  native-copy, proof-*), multi-window or multi-tab setups (proof-window, tab-filter-state, leaks),
  and perf probes whose measured run is itself minutes (perf/*, heap-ram, documents-scroll). Idle
  per-test durations were not re-measured this pass (full ui/studio idle run is hours under the
  machine lock), so no timeout was lowered and none was raised. Follow-up: a json-reporter idle run
  per spec, then split any test over 60 s into a fixture-seeded `beforeAll` and the asserted step.
- P867-21: slick-grid.spec "first clean of up to three" fling retry and 18 fixed waits, and
  console-large-result 13 fixed waits. Each wait paces a rAF-driven fling or a virtualized render
  with no DOM or IPC signal to await; replacing them needs a grid "render settled" test hook in
  product code (design decision). Left as is.
- Sortable (fallback mode) `toPass` nudges: `script-order.spec.ts:90`, `automationsLifecycle.ts:155`.
  Sortable exposes no DOM signal that a drag registered. Left as is.
- Mobile `waitForQuestion` `toPass` blocks (consistency, agents, status): follow-up phase.
- P867-15/16 remainder: only the items above; nothing else open from them.
- `dbmcpflow` `TestExecTool/selectTail` (not touched by this chapter): the 2 s `selectTimeout` in
  `internal/execcmd/selectq.go` over 300k lines trips under `-race` while the full suite runs
  (1 failure in one 136 min full run; 5/5 pass alone). Needs a test seam on the timeout (design
  decision), so open.
