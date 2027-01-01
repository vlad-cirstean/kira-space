# Testing

Test tiers, fixtures, real-container suites, CI entry points.

## Testing

- Test suites under apps/kira-space/tests/ are unit/, twins/, ui/, mobile/, visual/, screenshots/, plus opt-in perf/ and claude/; ipc/, contract/, fixtures/ and support/ are data and helpers. GPUI specs that drive one crate or the whole app are under apps/kira-space-gpui/specs/. Contract JSON sits flat in contract/.
- playwright.config.ts defines the phone projects (mobile-ios, mobile-insecure) and screenshots; the UI specs run on the in-process GPUI test host through playwright.gpui.config.ts (`bun run test:ui`). Rules: [`gpui-testing.md`](gpui-testing.md).
- The Go suite is covered by bun run test:go.
- Flow tier (P232): apps/kira-space/internal/appwire is the composition root, and internal/flowharness boots it in-process on a temp home with real HTTP and gRPC servers, a real Docker daemon and real PTYs.
- Studio flow Docker tests skip with a message when no Docker daemon is available; KIRA_FLOW_DOCKER=require makes them fail instead.
- Studio flow tests live in internal/flows/{apiflow,httpflow,grpcflow,dockerflow,termflow}.
- The flow gRPC server runs unary methods through its interceptor, so Calls() and required metadata cover unary and streams.
- The terminals store (`kira-core` `terminals/store.rs`) keeps one terminal write in flight per terminal and joins bytes typed meanwhile into the next (`behaviour/ordered.rs`), because concurrent backend calls arrive in any order.
- Space flow tier: apps/kira-space/internal/appwire is the composition root; Build(Options) wires repos, git, terminal, ADE, mobile and bound services; main.go supplies native pieces and tests supply fakes.
- Space flow harness uses real SQLite, git (fixed dates, git fast-import history), the bound git calls and graph plane, PTY, watchers and mobile HTTP; it fakes the claude and gh CLIs (internal/flowtest/fakeagent, scenario JSON), a second code host (flowharness/fakehost, registered with WithGitHost), dialogs, browser, keep-awake, LAN detection and window manager.
- Wire harness (`internal/flowharness/wireapp`): the same home, fakes and names, but the backend is the built program, driven through `internal/sidecar/client`. It imports nothing of the app (`imports_test.go`), so a test through it can run against another backend. It can kill the backend mid-call (`Kill`, `KillDuring`) and start it again (`Revive`, with `--restarted`). Its fakes answer the `test.*` host calls and `App.Test` calls service `Test`; `wireapp/fakehost` and `wireapp/fakehandlers` are the one code host and default-app fake, which the flowharness packages of the same role wrap. `NewRefused` expects a backend that refuses to start. App-free parts it shares with flowharness live in `flowharness/rig`.
- appwire.Options exposes test seams GhLocator and TrackerGrace, set via flowharness.WithoutGh and WithTrackerGrace.
- The fake claude prints no stream init line under --output-format json, accepts an inline --mcp-config, and answers headless calls by --system-prompt through scenario prompts rules.
- Space flow tests live in internal/flows/{gitflow,repoflow,editorflow,adeflow,termflow,appflow,mobileflow,githostflow}; bun run test:flows is the general suite, and test:flows:complete sets KIRA_FLOW_COMPLETE=1 and adds slow permutation coverage.
- Test build (`-tags kiratest`, `internal/testseam`): the sidecar reads the options document `KIRA_TEST_OPTIONS` names (`flowharness/wireapp/testopts`; unset means product defaults) and serves the `Test` service (names and shapes in `testseam`). Stateful fakes stay in the test process and are reached by `test.*` host calls. A bad document ends it with exit 2 before storage opens. `verify-packaging.sh` checks that no packaged program holds it.
- A server build (`-tags server`) and a `kiratest` build locate git through gitclient.NewHostLocator (`internal/appboot/locator_server.go`), not the darwin-only locator.
- Contract fixtures: a scenario runs twice against the same JSON, as a Go flow test via app.Contract and as a UI spec via contract(scenario, key), both reading apps/<app>/tests/contract/<scenario>.json.
- A backend change that moves a contract value fails the Go flow test; a hand edit of the contract JSON fails both halves.
- Contract keys have forms Service.Method[#variant], args:Service.Method, git:<rpc method>[#variant], event:<channel>, and phone keys http:<METHOD> <path>[#variant].
- Contract volatile values are auto-replaced with placeholders (<home>, <tmp>, <work>, <bin>, UUIDs as <id:n>, RFC3339 as <time>), plus flowharness.Mask/Omit/Replace options.
- KIRA_CONTRACT=write rewrites contract files by merging; stale keys must be deleted by hand.
- For args: contract keys, the UI half compares key sets when the UI mints its own ids.
- The graph chunk golden (gitflow.TestFixtures_CaptureGraphChunkFrame) compares by default and writes only under KIRA_CONTRACT=write.
- Biome ignores the contract directories because they hold generated JSON.
- flowharness.New boots appwire.Build in-process with temp HOME/KIRA_SPACE_HOME, TZ=UTC and KIRA_INSECURE_SECRETS=1; Restart rebuilds the app and Quit runs ServiceShutdown.
- Studio flow harness uses real SQLite, HTTP/HTTPS servers with a per-binary test CA (CAFile), gRPC with reflection and testdata/flow.proto, a silent TCP server and the Docker engine; it fakes dialogs (queued answers), keep-awake driver, MCP installer (never touches Claude config) and OS auth.
- Studio Docker flow tests use the single image mirror.gcr.io/library/alpine:3.20; labelled resources are swept in flowharness.Main; DOCKER_HOST resolves before HOME is swapped.
- Shared between Studio and Space: internal/flowtest, with an Events recorder implementing appevent.Emitter and a Complete gate on KIRA_FLOW_COMPLETE.
- bun run test:flows is the general flow suite; test:flows:complete sets KIRA_FLOW_COMPLETE=1 KIRA_FLOW_DOCKER=require.
- The real claude tier (P237, P249) lives in apps/kira-space/tests/claude/, a nested Go module with own go.mod and replace to the repo module, so go test ./..., lint:go, CI and hooks never see them.
- Real claude tests drive the built backend over the sidecar protocol with the real claude CLI (Sonnet via one `claudeModel` constant, temp HOME, 0.30 USD cap per `claude -p`, 0.50 per headless test) and assert what fakes cannot, such as hook injection, untouched user Claude settings, ADE TUI sessions and Studio MCP install.
- Real claude tests are opt-in and token-costing, run via bun run test:claude or test:claude:db; per-area commands are in docs/DEV_ENVIRONMENT.md, section "Real claude tests".
- The agent trial (`TestAgentTrial`, bun run test:claude:trial, gated by KIRA_TRIAL=run) has a real orchestrator work one task through the built backend and writes a per-call report (calls.jsonl, trial.md) joining the session transcripts to the op log and timeline. It probes Kira, asserts nothing about model wording, and stays out of whole-module runs.
- Run container-backed and UI test suites against their own KIRA_SPACE_HOME and Testcontainers-provisioned databases, never the developer's ~/.kira-space or a database used by a running bun run dev, and never disturb that instance.
- Deliberate exception (P25 F10): on macOS the app's Keychain item is shared with the developer's login keychain, so tests saving a connection password touch the same OS encryption key; this is safe because secrets stay in each test's temp KIRA_SPACE_HOME kira.db and no test rotates or clears the key.
- tests/unit/ needs nothing external and finishes in about a second (bun test tests/unit); it uses plain TypeScript modules exercised with fakes rather than a real container or real app process.
- A unit test exists only for genuinely complex or deeply-nested logic (parsers, cursor/pagination boundary arithmetic, cache eviction, crypto, concurrency state machines); CRUD-, wrapper- and constructor-shaped tests were deleted as low-value.
- The Go suite was pruned against the same strict bar as the unit tests in the same pass.
- Go tests wait on a real signal, never a sleep standing in for one: testx.WaitUntil polls a condition, testx.WaitBlocked polls goroutine stacks for a goroutine parked in a state and frame (use it where the code exposes no "waiter joined" signal), and a clock field replaces time.Now where a backoff matters. A sleep survives only as an absence window (asserting nothing happens), with a comment saying so.
- packages/db-fixtures/ is a shared fixture corpus, not a spec suite; all per-engine *.spec.ts files are gone, the last four (clickhouse, mariadb, mysql, sqlite) retired in P58f M10 alongside src/engine/.
- The per-engine specs were kept only while a passing TypeScript spec served as a live oracle to diff the Go port against; that argument expired once src/engine/adapters/ was removed.
- packages/db-fixtures/fixtures/*.sql survive because they are read by apps/kira-space/internal/adapters/testsupport/{postgres,mysqlfamily,sqlite,clickhouse}.go by absolute path.
- The kafka spec could never run under Bun because the old TypeScript driver's compiled binding loaded under no Bun ABI; it moved to apps/kira-space/internal/adapters/kafka/kafka_test.go in P58e M9, ahead of the other specs.

- Per-engine adapter scenario coverage (connect, tree, describe, paging, count, filter, cancel-mid-query asserted server-side, cache, add/delete row, command preview) lives in apps/kira-space/internal/adapters/*/*_test.go, one Go test file per engine, run by bun run test:go.
- scripts/db-compat.sh (bun run test:compat) runs the conformance packages against every supported kind's oldest and newest server image (sixteen kind/min|max pairs) via testsupport.ImageFor's env-var override, running every pair even after an earlier one fails.
- db-compat's only CI entry point is the `db-compat (Linux)` job in .github/workflows/pr.yml, run on every PR (P614): min, then max with `--skip-pinned`, which leaves out a row whose images equal the normal suite's pins (test-matrix runs those). release.yml no longer runs it and there is no standalone workflow_dispatch workflow. One-off runs use bun run test:compat -- --only <kind> --min|--max locally.
- Each adapter's real-container coverage has two suites: a general suite (the *_test.go file) that runs unconditionally under bun run test:go with one assertion per capability a caps.go declares, and a complete suite (authmatrix_test.go per adapter) gated behind KIRA_TEST_MATRIX=1 and run by scripts/test-matrix.sh (bun run test:matrix).
- The complete suite is the full auth/config permutation matrix per adapter (root vs. least-privilege principal, with/without password, with/without database field), with each connecting case's functional consequences attached via testsupport.Scenario/RunMatrix's Then.
- testsupport.RunScenarios runs the same Scenario body outside a matrix table so one scenario backs both test tiers instead of being written twice.
- test-matrix's only CI entry point is the `test-matrix (Linux)` job in pr.yml, run on every PR (P614), with no standalone workflow_dispatch workflow; one-off runs use bun run test:matrix -- --only <kind> locally. `--only` takes a comma list, `--except` the inverse (mutually exclusive, unknown kind exits 2), `--print-packages` lists the packages. Each run pulls only the images its selected kinds start and runs `go test -timeout 8m` per package. The matrix run holds every test of the general run, so CI runs the adapter packages only through the matrix. The same job first runs `go-test-split.sh containers/other` (the other container packages), and `--check` fails unless the `containers/adapters` shard equals the matrix's packages. The required checks are listed in `docs/PACKAGING.md` section 7.
- Test images pin exact patch tags. A floating tag would run different builds per job. Mongo stays on 7.0 because 8.x/9.x exit at startup on runner kernels 6.19-7.0.13 (SERVER-125742).
- The complete suite is built to catch a permission refusal getting the wrong ErrorCode (authorization failure read as E_AUTH wrong password); clickhouse, mongo, redis and kafka are known pinned instances, each with a comment at the assertion.
- tests/ipc/ per adapter holds <adapter>.fixture.ts, which is generated and never hand-written.
- Fixtures are generated by KIRA_IPC_FIXTURES=write go test ./apps/kira-space/internal/ipcfixture/..., which captures real responses from a real container; plain go test runs assert real responses against the committed fixture. Postgres and sqlite generate no fixture of their own.
- The committed fixtures are asserted against real container responses by the ipcfixture tests.
- The fixture generator uses SetEscapeHTML(false) and typed structs, never maps, because Go's encoding/json escapes HTML and sorts map keys by default.
- Non-reproducible fields (timestamps, ephemeral ports, random ids, approximate row-count estimates) freeze to fixed placeholders (frozen.go) after structural validation against the real value, never invented.
- tests/ipc/support/types.ts holds the fixtures' shared types.
- tests/ui/ (bun run test:ui) drives the GPUI app on kira-testhost, with both wire planes mocked and no browser.

- bun run test:visual compares the GPUI app's look with the baselines in tests/visual/__gpui__/.
- The git module's Go tests (internal/git* packages) build real repositories under t.TempDir() against the git on PATH, need no container, and self-skip without git; the 2.38 git floor applies to tests too, so older git skips more.
- gitclient/porcelain is guarded by a committed golden-byte corpus of recorded real git output, because a porcelain parser has several interacting rules.
- The git perf probes TestGraphStreamPerf and TestG8PerfBaseline (internal/flows/gitflow/) run only with KIRA_GIT_PERF=1 and assert nothing, printing one key=value line each, because a hard threshold would be flaky on real macOS hardware; numbers are in docs/PERF.md §2.13.
- internal/mask/parity_test.go and tests/unit/studio/mask-parity.spec.ts both read 66 shared masking fixture pairs under tests/fixtures/studio/mask/.
- Terminal Close hangs up only the shell's process group; jobs the shell does not hang up (dash background jobs, bash/zsh disown, nohup, trap '' HUP) outlive the tab, as in VS Code, tmux and kitty.
- No sweep of the session's process groups exists on Terminal Close, because such a sweep cannot tell a disowned job from a dash job.
- On Linux the terminal session ends once reads waited exitDrain (200 ms) for bytes after the shell exits (or 1 MiB past the exit; time in `onData` does not count, `internal/drainread`), not when the last slave holder closes, so a surviving job neither stalls Close nor keeps a shell-exited tab open.
- Test-skip policy (P838, `lint:skips`): `.only`, `.fixme`, `.todo`, `xit`/`fit` and declaring `test.skip('title', fn)` fail at once; runtime skips (`test.skip(cond)`, Go `t.Skip*`) and TODO/FIXME/XXX/HACK markers are baselined per file and can only go down.
