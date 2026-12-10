# P866 to P868: batch plan (Streams A, B, C)

Base: chapter `chapter/v0.3.34` at the commit that adds this file (parent `c53521582`, P865 result).
Owner 2026-12-09: P866 to P868 run as one batch of three streams. Stream A = P866 (security review and
fixes), Stream B = P867 (flake and robustness), Stream C = P868 (performance). Per-phase plans:
`P866.md`, `P867.md`, `P868.md`. P869 starts only after this batch has landed.

Verdict: the three run in parallel, under the ownership table, the discovery gate and the machine lock
below. No ordering dependency between them (section "Independence"). Where the gate finds two streams
need the same code, that item moves to the post-landing handover pass, which runs sequentially.

## Evidence used

- Trust-boundary code sits in packages no hot path or test-support package shares: `mobileweb.Server`
  has callers only in `internal/mobileweb/` and `internal/bridge/mobile.go` (codegraph blast radius);
  pairing, tokenauth, mcpauth, localauth, mcphttp, secrets, peercred are leaf packages.
- Hot-path read code is concentrated: `useBoard` (`frontend/src/ade/v2/readQueries.ts`) has 22
  callers, `Board` (`ade/v2/wire.ts`) 43, all read-only consumers of one TanStack query; backend
  side is `internal/ade/{board,board_facts,board_deadline,boardcache,gitfacts}.go`. Git graph is
  `internal/{graphplane,gitrpc,gitsession}`, `gitclient/{logsession,catfile}`,
  `views/repo/RepoGraphView.vue`, `packages/git-ui`. Grid is `studio/views/{grid,shared/slick}`.
- Test support is separate code: `internal/flowharness`, `internal/flowtest`, `internal/testx`,
  `internal/runner/runnertest` (the one goleak user), `internal/adapters/testsupport`,
  `packages/workbench/src/testing/**`.
- Overlap points found: `frontend/src/bridge/index.ts` (one wrapper per bound method),
  `packages/theme/src/i18n/en.json` (one catalog), ratchet baselines (`scripts/dedup/baseline.json`,
  `scripts/checks/baselines/*.json`: a `base` line plus metric lines, two lowerings conflict),
  contract JSON, `go.mod`/`bun.lock`, docs shared across concerns. Each is handled below.
- Codegraph index: queries from this worktree are served from the main checkout's index
  (`/home/user/kira-space`, on `chapter/v0.3.28`, six chapters old). Every stream worktree runs
  `sh scripts/codegraph-setup.sh` before its first discovery subagent, so `codegraph_explore` with
  `projectPath=<stream worktree>` reads its own index. A result that still warns "different git
  worktree" means setup did not run: rerun it, never trust that result.
- Machine: 4 CPUs, no Docker daemon, about 14 GB disk free, Playwright browsers in `/opt/pw-browsers`
  (chromium, webkit-2370). Three streams cannot all run heavy suites at once (section "Machine lock").

## Worktrees

Orchestrator creates them after this plan is committed, all off the same chapter head:

```sh
cd /home/user/kira-space/.claude/worktrees/v0334
base=$(git rev-parse chapter/v0.3.34)
git worktree add -b p866-a ../v0334-p866 "$base"
git worktree add -b p867-b ../v0334-p867 "$base"
git worktree add -b p868-c ../v0334-p868 "$base"
```

Per worktree, once: `git log -1 --format=%H` equals `$base` (a fresh worktree here once checked out an
orphan scaffold, `docs/DEV_ENVIRONMENT.md`), then `sh scripts/prepare-worktree.sh`,
`sh scripts/codegraph-setup.sh`, `bun run build:mobile` (needed by `lint:go`). Stream branches are
never pushed (`.githooks/pre-push` refuses them); they land locally.

## Ownership

Rule: a stream edits only files it owns. A defect found in a file another stream owns is written to the
finder's discovery file under "Handover" (file, line, defect, evidence, proposed change), never fixed
across streams. Unlisted paths belong to Stream B (robustness is the broadest campaign).

### Stream A (P866): trust-boundary production code

| Path | Note |
|---|---|
| `apps/kira-space/internal/{mobileweb,mobileterm,mcpauth,localauth,apiaccess,hosts,execrules,execcmd,dbmcp,filehandlers,openedfiles,codeworkspace,updates,gitcred,gitaskpass,githost,editorlaunch,taskfiles,keptvars}/**` (non-test) | phone surface, MCP, exec, file writes, URL and CLI boundaries |
| `apps/kira-space/internal/bridge/{link,browser,mobile,mobilelaunch,mobilenet,mobilewrite,files,openedfiles,codeworkspace,editwrite,filehandlers,hosts,gitcredential,clitools,agentport,approvals,terminal,update,dbmcp,dbmcp_api,dbmcp_exec,dbmcp_scripts,dbmcp_tables,prepared,customscripts,scriptruns,keptvars,variables}.go` | bound calls that take paths, URLs, commands or secrets |
| `apps/kira-space/internal/ade/{paste,hostlink,mergegrant,runnergrants,gitintercept,sandbox,sandbox_tui,detailsmcp,agenttools,dbmcp,remoteop}.go` | agent-facing grants and input |
| `internal/{pairing,tokenauth,mcphttp,mcpcall,agentmcp,agentsandbox,agentport,secrets,credshape,localsock,approvals,docker,appupdate,gitremote,conventiontest}/**` (non-test) | |
| `internal/fileservice/**` except `watch.go` | G8 seam |
| `internal/shell/security.go` | renderer posture |
| `internal/runner/{transport,proto}/**`, `internal/runner/daemon/{peercred*,server,conn,mcpproxy,paths,files,hooks}.go` | runner and host link |
| `internal/harness/{sandbox,hooks,hermetic,settings,mcp}.go`, `internal/harness/claude/mcpinstall/**`, `internal/harness/opencode/sandbox.go` | |
| `apps/kira-space/frontend/mobile/{api,terminal}/**`, `frontend/src/workbench/{MobilePairingDialog,PairingRequestDialog}.vue`, `frontend/src/state/mobileAccess.ts`, `frontend/src/repo/git/hostHandlers.ts` | |
| `packages/workbench/src/terminal/{terminalRenderer,fileLinkProvider,filePaths,linkMenu}.ts`, `packages/workbench/src/terminal/PreparedScriptBar.vue`, `packages/workbench/src/behaviour/clipboard.ts`, `packages/git-ui/src/lib/linkify.ts` | terminal links and paste, linkify |
| `go.mod`, `go.sum`, `package.json` dependency entries, `bun.lock`, `scripts/checks/licensePolicy.json`, `scripts/checks/baselines/{govuln,jsaudit,licenses}.json` | only A changes dependencies |
| `docs/architecture/{security,cli-credentials,mobile,studio-mcp,runner}.md`, `docs/v0.3.34/plans/P866-findings.md` | |

### Stream B (P867): tests, test support, robustness

| Path | Note |
|---|---|
| `apps/kira-space/tests/**` except `tests/perf/**` | every suite, contracts, fixtures |
| every existing `*_test.go` repo-wide, `packages/**/*.spec.ts`, `packages/**/test/**` | see test-file rule |
| `internal/{flowharness,flowtest,testx}/**`, `apps/kira-space/internal/{flowharness,ipcfixture,adapters/testsupport}/**`, `internal/runner/runnertest/**` | test support |
| `packages/workbench/src/testing/**` except the four perf probe helpers | UI harness |
| `apps/kira-space/playwright.config.ts`, `scripts/{test-*.sh,go-test-split.sh,retry.sh,prepare-ui-tests.sh}`, `scripts/checks/baselines/skips.json` | |
| `internal/runner/{daemon,client,journal,kiragit,pack,stopcli}/**` except A's daemon files | runner robustness |
| `internal/{terminal,procgroup,toolexec,harness}/**` except A's harness files | |
| `apps/kira-space/internal/{appwire,sessionrestore,preconnect,agentrunner,adeflow}/**`, `apps/kira-space/internal/ade/**` except A's and C's ade files | lifecycle, restart and resume |
| every other unlisted path (production Go, frontend, mobile screens and state) | default |
| `docs/architecture/testing.md`, `docs/v0.3.34/plans/P867-failures.md` | |

### Stream C (P868): hot paths and perf docs

| Path | Note |
|---|---|
| `apps/kira-space/internal/ade/board_bench_test.go`, `apps/kira-space/internal/flows/adeflow/ramprobe_test.go`, `apps/kira-space/internal/flows/gitflow/perf_test.go`, any new `*_bench_test.go` or report-only probe test | perf tooling, exempt from B's test ownership |
| `docs/PERF.md`, `apps/kira-space/tests/perf/**`, `apps/kira-space/playwright.perf.config.ts`, `packages/workbench/src/testing/ui/{perfProbe,heapProbe,heapSnapshot,memProbe}.ts`, `docs/v0.3.34/plans/P868-measurements.md` | |
| `apps/kira-space/internal/ade/{board,board_facts,board_deadline,board_writes,boardcache,facts,gitfacts,history_memo,folderwatch,taskwatch,live,livework}.go` | board build, facts, watchers |
| `apps/kira-space/internal/{graphplane,gitrpc,gitsession,gitsearch,filesearch,storage,page,enginecache}/**`, `apps/kira-space/internal/gitclient/{logsession,catfile}/**` | git graph, queries |
| `internal/fileservice/watch.go`, `internal/fswatch/**`, `internal/bytelru/**` | watchers, caches |
| `apps/kira-space/internal/bridge/{adetask,gitgraph,gitservice_graph,stream,studio_stream,tree,queries,events}.go` | read round trips |
| `apps/kira-space/frontend/src/ade/v2/{board,plan}/**`, `frontend/src/ade/v2/{readQueries,readSignals,refetchGate,queries,reader}.ts`, `frontend/src/ade/v2/files/AdeFileTree*.vue` | board render |
| `apps/kira-space/frontend/src/views/repo/**`, `frontend/src/repo/**` except `repo/git/hostHandlers.ts` | git module UI |
| `apps/kira-space/frontend/src/studio/views/{grid,shared/slick,console,shared/document}/**` | grid |
| `packages/git-ui/src/**` except `lib/linkify.ts`, `packages/workbench/src/components/VirtualList.vue` | trees, lists |
| `apps/kira-space/frontend/src/{main.ts,App.vue}`, `apps/kira-space/frontend/vite.config.ts` | startup, chunking |

### Test-file rule

Stream B owns existing test files, except C's perf tooling rows. A and C put new tests for their own fixes in new test files in their
own packages (Go `<topic>_test.go`, a new spec under `tests/ui/` or `tests/mobile/` named for the fix).
A or C may edit an existing test file only where its own fix changes the asserted behaviour, and only
those assertions. Those files count as shared: on a landing conflict keep both intents (B's
robustness change and the new assertion).

### Shared files (additive hunks)

| File | A | B | C | Conflict rule |
|---|---|---|---|---|
| `apps/kira-space/frontend/src/bridge/index.ts` | wrappers of A-owned bound methods | wrappers of B-owned methods | wrappers of C-owned methods | edit only your methods' wrappers, no reorder or reformat; keep both |
| `apps/kira-space/frontend/bindings/**` (generated) | regenerate | regenerate | regenerate | take either side, rerun `bash scripts/setup.sh` after landing, commit |
| `packages/theme/src/i18n/en.json` | keys under touched A surfaces | keys under touched B surfaces | keys under touched C surfaces | add or delete own keys only, never move others; keep both |
| `apps/kira-space/tests/contract/*.json` | value moved by an A backend fix | test-side edits | value moved by a C backend fix | take chapter side, rerun the owning flow test with `KIRA_CONTRACT=write`, commit |
| `scripts/dedup/baseline.json`, `scripts/checks/baselines/{deadgo,deps,cycles}.json` | lower-only | lower-only | lower-only | take chapter side, rerun `bun run lint:dup --update` and the matching `--update` after the last landing, commit |
| `apps/kira-space/internal/flows/coverage/exempt.txt` | own lines | own lines | own lines | keep both |
| `docs/architecture/known-open-items.md` | own entries | own entries | own entries (ui-timing, repo-graph load item) | keep both; an entry deleted by one side stays deleted |
| `docs/DEV_ENVIRONMENT.md` | "Secrets" section | "Load, disk and test scope" section | "Perf probes" section | keep both |
| `docs/architecture/{overview,storage,ui-conventions}.md` | lines on A's subjects | lines on B's subjects | lines on C's subjects | keep both |
| `docs/v0.3.34/SPEC.md` | never | never | never | orchestrator writes Status and Result after landing |

Each stream writes its Result draft at the end of its discovery file; the orchestrator copies it into
`SPEC.md` after landing.

## Discovery gate

Each stream runs discovery first and commits it on its branch before any fix:
A `plans/P866-findings.md` (reviewers), B `plans/P867-failures.md` (collector), C
`plans/P868-measurements.md` (measurer). Each item names the files its fix would touch.

When all three are committed, the orchestrator (not a subagent; this is bookkeeping):

1. Collects each file's "Files to touch" lists
   (`git show p86x-?:docs/v0.3.34/plans/<file>`), sorts and intersects them (`comm`).
2. A file listed by one stream only and owned by it: proceed. Listed by one stream only and owned by
   another: grant it to the lister if the owner's list does not name it; record the grant. Listed by
   two or more: the table owner keeps it; the other stream's item becomes a handover item.
3. Commits the result as section "Gate" at the end of this file on `chapter/v0.3.34`
   (`docs: P866-P868 discovery gate`). Streams read it with
   `git show chapter/v0.3.34:docs/v0.3.34/plans/P866-P868-batch.md`.

Fixers start only after the gate. A granted file is locked to its grantee for the batch. A fixer edits a
file not in its gate list only if it owns it by the table and the gate granted it to no one; otherwise
it writes a handover item.

## Machine lock

Runs that load the machine or need it idle take one lock:
`flock /home/user/kira-space/.claude/worktrees/.heavy-run.lock <command>` (path is gitignored under
`.claude/*`). Under the lock: `go test ./...`, `bun run test:flows`, any `-race` or `-count` above 3
over more than one package, any Playwright run over more than 10 spec files, every B load-repro run
(busy loops), every C measurement, `bun run lint:go`, `bun run typecheck`. Outside the lock: single
packages, single specs, lint of staged files, builds. C measures only when `load1` is below 1.0 after
taking the lock (record `load1` with each number). Check `df -h /` before a build; under 6 GB free, clear
regenerable files (`/tmp/go-build*`, `apps/*/test-results`, `/tmp/playwright-transform-cache-*`), never
another stream's worktree.

## Independence

- No stream consumes another's output. A's findings come from the base tree; B's failure list and C's
  baseline numbers come from the base tree too, and neither A nor B edits C's hot-path files, so C's
  before and after numbers stay comparable after A and B land.
- Semantic interactions found and handled:
  - Known load flakes "Space repo-graph specs time out on first paint under heavy load" and "ui-timing
    budgets" (`docs/architecture/known-open-items.md`) are CPU cost of app boot and render, not test
    steps. B owns the specs, C owns boot and render. B records them with owner C, never adds waits; C
    measures boot. B reruns the load recipe on them after landing.
  - A fix that moves an HTTP or bound-call shape (A: error bodies, refusals) changes a contract value
    B's tests read: contract rule above, and the post-landing flow and UI rerun catches it.
  - A fix in a C hot path that B's flaky test covers: B's fix stays in the test file; the post-landing
    targeted rerun covers the pair.
  - Dependencies: only A changes `go.mod`/`bun.lock`; a B or C need for a new library is a handover
    item, so lockfiles never conflict.
- Where the gate finds overlap the item runs after landing, sequentially. So the batch never needs two
  streams editing one function.

## Per-stream verification

Each stream, before it counts as done (implementer runs, orchestrator re-checks with real commands):

- A: `bun run typecheck`, `bun run lint`, `bun run lint:go`, `bun run lint:licenses`, `bun run audit`
  (if the vuln DB host is blocked, record the proxy line and run `lint:licenses` only), `go test`
  on every changed package plus `internal/conventiontest`, the flow packages covering changed bound
  calls or routes (`mobileflow`, `adeflow`, `dbmcpflow` minus its container tests, `appflow`), targeted
  UI and mobile specs only for changed frontend files (`bun run test:ui:changed --dry-run` names
  them), matching real `claude` row if Claude integration code changed.
- B: every fixed flake's repro command rerun with the same N, 0 failures; `go test -race` on every
  changed package; `bun run lint:skips` (baseline only down); `bun run typecheck`, `bun run lint`,
  `bun run lint:go`; targeted UI specs it changed, with `--repeat-each` as in its repro.
- C: every fix re-measured with the same command, before and after in `docs/PERF.md`; budget specs
  touching changed views (`tests/ui/budgets.spec.ts`, `perf.spec.ts` under `--project=ui-timing` on an
  idle host) run once; `bun run typecheck`, `bun run lint`, `bun run lint:go`, `bun run lint:dup`;
  `go test` on changed packages; targeted UI specs of changed views.
- All: pre-commit hook clean on every commit, never `--no-verify`.

## Landing

Per `docs/WORKING_AGREEMENT.md` "Streams", once all three are implemented and verified:

1. In order A, B, C: in the stream worktree `git rebase chapter/v0.3.34`; resolve conflicts only in
   the shared files above by their rule; stop and report on any other conflict (ownership boundary was
   wrong). Then in `v0334`: `git merge --ff-only p866-a` (then `p867-b`, `p868-c`).
2. After the last one: `bash scripts/setup.sh` (bindings), ratchet `--update` runs, contract rewrites
   where conflicts were resolved; commit `chore: P866-P868 landing fixups` if anything changed.
3. Integration check, under the lock: `bun run typecheck`, `bun run lint`, `bun run lint:go`,
   `go test` on every package any stream changed, `bun run test:flows`, union of the three streams'
   targeted UI specs, B's load recipe on the two known load items.
4. Handover pass: one sequential Sonnet fixer per phase with handover items, on `v0334`, in phase
   order, each item tagged with its phase number. Commit per group.
5. Orchestrator writes the three Status and Result entries in `SPEC.md`, commits `docs: P866-P868
   results`.
6. `git worktree remove` the three worktrees, `git branch -d p866-a p867-b p868-c`, push
   `chapter/v0.3.34`.

The chapter-end non-UI full run after P869 covers integration across all phases; UI suites run in PR
CI.

## Gate

Discovery files intersected: `P866-findings.md` (A), `P867-failures.md` (B, S1 and partial S2),
`P868-analysis.md` (C). No file is on two lists. Fixers start.

Assignments:

- A: every finding in `P866-findings.md` except the handovers below. Production under `execcmd/`,
  `agentsandbox/`, `ade/sandbox.go`, `mobileweb/`, `runner/daemon/{hooks,server}.go`,
  `execrules/http.go`, terminal renderer paste, `docs/architecture/security.md`. R2-04 needs a Mac:
  fix by reading, mark "unverified on macOS".
- B: tests and robustness in `P867-failures.md` (P867-01 to P867-23, P867-11 confirmed), plus A's
  handovers: R2-06 (`loginshell`, `harness/{claude,opencode}/interactive.go`), R2-09
  (`harness/claude/sandbox.go`), R1-02 client part (`PlanTaskCard.vue`, `useTaskActions.ts`, new spec).
  B's `adapterhost/host.go` (P867-14) is B alone.
- C: A1, A3, A4, A7, A8, A10 of `P868-analysis.md`. C also takes A7 fix 3 (`AdeWorkflowBlock.vue`,
  `AdeStepBlock.vue`): no B edit touches them. C edits `fileTreeModel.ts`, `tabViews.ts`, `modes.ts`,
  `TextTooltip.vue`, `TooltipIconButton.vue`, `gitreview/{snapshot,store}.go`: no other stream lists
  them, so C owns them for this batch.
- P867-22 (grid layers): B triages first. If the layers are real, handover to C in B's file.
- P867-20 and P867-21: B owns the split in P867-20, C owns P867-21 specs as listed.
- App.vue: C only changes import style of A-owned `MobilePairingDialog.vue`. A must not edit App.vue.

Order of work inside each stream: fix, commit per group, then rerun the stream's own repro with the
identical command. B reruns each flaky item at the same N and must reach 0 of N, then the S2 gaps
(`-count=3 ./...`, `flows/...` count 5, second `ui` pass and its tail) once, under the lock, near the
end. No retry, quarantine or longer wait.

Shared files (`en.json`, bindings, contract JSON, baselines, `go.mod`, `bun.lock`): regenerate after
landing, never hand-merge.

## Integration

Tree: `chapter/v0.3.34` after the three streams plus this pass (base `87ad030e8`). Lock held per
command; Go ran `-tags server`.

Fixed in the pass (commit subjects carry the phase tag):
- P866: `agentsandbox` policy/profile split (gocognit), `enforce.go` port parse (family.url),
  `mobileweb.refusedBody` (family.error-map), `buildFileTree` unexported (knip); R2-07 per-terminal
  hook token; R2-05 `core.fsmonitor=false`; docker TLS timeouts.
- P867: test helpers for wide-table, plan-card, repo-terminal, padded-board, captured-timeout
  (`ts.test` dup baseline 15773 to 15512, lowered); `TaskBoard.Idle`; grid scroll persist flush;
  toPass and fixed-wait removals (see `P867-failures.md` Handover).

Checks on the final tree:
- typecheck, lint, lint:go, lint:dup, lint:dead (knip), lint:dead:go, lint:skips, lint:cycles,
  lint:deps, lint:licenses: pass, no baseline raised.
- `bun run test:unit`: 2050 pass, 0 fail.
- Playwright `ui` changed specs (22 files, 168 tests): pass. Mobile suite (64): pass after
  `build:mobile`. Perf, ipc and e2e-real changed specs not run (PR CI).
- Step 3, `-race -shuffle=on`, one package per lock hold:
  - `internal/hosts` x20: ok, 0 failures.
  - `adeflow -run 'AgentSurvivesRestart|ArtifactsOpen|Runner|HostAgent'`: x20 hit the 590 s alarm
    (timeout, not a failure); x10 ok, 0 failures. Whole `adeflow` package x1: ok (2480 s).
  - `windowflow -run 'TerminalMove|TabMoveMany'` x20: ok.
  - `internal/ade`: x2 ok (1054 s). x20 infeasible: one race pass is about 540 s.
  - `internal/runner/runnertest` x8: ok (1061 s).
  - `internal/connections` x8: ok.
  - `go test -race -shuffle=on -count=1 -p 1 ./...`: 158 packages ok; `adeflow` hit the 1700 s
    package alarm (rerun alone with 3600 s: ok); `dbmcpflow` `TestExecTool/selectTail` failed once
    on its 2 s select timeout under load (5/5 pass alone; open, see `P867-failures.md`).
- Open: P867-20/21, Sortable nudges, mobile `waitForQuestion` (all in `P867-failures.md`); the
  `dbmcpflow` seam above.
