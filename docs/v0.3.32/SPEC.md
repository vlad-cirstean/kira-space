# v0.3.32

Chapter v0.3.32, branch `chapter/v0.3.32`, tag `v0.3.32`. First phase `P838` (highest phase: `P837`,
chapter v0.3.30 close). Starts from `main` at v0.3.30 (`f4a76a6f0`).

Owner request 2026-12-08: codebase-wide quality checks. Add the checks in one phase, run them, then fix
what they find in follow-up phases (split by finding group; rows added after the P838 findings, numbering
stays in table order). Phases run in table order unless the owner batches them.

| # | Phase | Status |
|---|-------|--------|
| P838 Part 1: check suite core, TODO/skip guard, Go dead code, vulnerability audits | Shared lower-only baseline core (moved out of `scripts/dedup/ratchet.ts`), TODO/FIXME and test-skip guard (`lint:skips`), whole-program Go `deadcode` (`lint:dead:go`), Go and JS vulnerability audits (`audit:go` via `govulncheck`, `audit:js` via `bun audit`); each runs on the whole tree with a baseline, wired per plan (network checks in PR CI and on demand). Findings go to `plans/P838-findings.md`. No fixes beyond what a check needs to run. Net about 650 code lines, about 1,100 with JSON baselines. Plan `plans/P838.md`. | Done |
| P838 Part 2: licence check (Go and JS) | `lint:licenses`: `go-licenses` for Go and a lockfile reader with `spdx-expression-parse` for JS, against the fully-open-source rule, plus a reviewed `direct` list (a new direct dependency forces a review). Owner decision 2026-12-08: for every copyleft or restricted dependency the check flags (MPL-2.0, EPL, GPL, LGPL, OFL, CC-BY: today `go-sql-driver/mysql`, `golang-lru/v2`, `lightningcss`, `elkjs`, the `mariadb` driver, fonts and data), the findings evaluate permissive alternatives (MIT, Apache-2.0, BSD, ISC) of similar capability and popularity: capability gaps, download or star counts, maintenance, migration size and risk, and whether the dependency is build-time only or shipped. Replacement phases follow the findings. About 580 lines. Plan `plans/P838.md` Part 2. | Done |
| P838 Part 3: dependency boundaries and TS import cycles | `lint:deps` and `lint:cycles` with dependency-cruiser (all 11 `biome.json` import-boundary overrides ported, since some are dead; fixes the one real violation `GrpcRequestView.vue:46`), Go depguard rules in `.golangci.yml`; completes the findings file with ranked fix groups and owner-decision items. About 820 lines. Plan `plans/P838.md` Part 3. | Done |
| P839 | Dependency fixes (P838 findings groups 1-3, 5-7, 9, 12): Go toolchain 1.27.3 to 1.27.4 for GO-2026-6859 (`go.mod` in root and `apps/kira-space/tests/claude`, install scripts, CI pins); in-range JS upgrades (`bun audit fix`, 14 advisories in 6 packages incl. critical `cross-spawn`); audit threshold (PR CI fails on high and critical, reports moderate and low); blocked JS advisories (`dompurify` override for the renderer, nth-check, svgo, glob, minimatch override or baseline with a named reason); replace `hashicorp/golang-lru/v2` (MPL-2.0) with `jellydator/ttlcache/v3` (MIT; 6 files, 16 constructors, `internal/bytelru` as fallback); replace the `mariadb` devDependency (LGPL-2.1) with `mysql2` (MIT) in `packages/db-fixtures/support/mariadb.ts` (real MariaDB run goes to PR CI, Docker is unavailable here); `NOTICES.md` sections for go-sql-driver/mysql, elkjs, OFL-1.1 fonts; fix doc drift `docs/architecture/git.md:127`. Net about 235, risk low to medium. Plan `plans/P839.md`. | Done |
| P840 Part 1: dead Go functions (group 4) | Remove the 37 dead Go functions `lint:dead:go` reports (all of `internal/workerproc`, `internal/layeringtest.Run`, 25 files; baseline to 0). Plan `plans/P840.md` (about 495 changed lines). | Done |
| P840 Part 2: small TS cycles (group 8) | Break the 4 small TS import cycles (api-core `http/dynamic/catalog` and `generators`, `escape`, `substitute`, `transforms`; ade `adeReposUi` and `adeView`; studio `tree` and `schemaColumns`) and lower the cycle baseline. About 225 changed lines. Plan `plans/P840.md`. | Done |
| P841 | Break the 17 app tab/workspace state cycles (group 10): `state/{tabs,workspace,coderepos,repoTabs,terminalTabs,tabKinds}`, `repo/git/*`, `repo/state/repoLinks`, `studio/state/tabKinds`; lower the cycle baseline. Net about 300 across 15 files, risk medium to high; splits into Part rows if the plan exceeds 600 changed lines. UI specs cover it (run once at phase end). Plan `plans/P841.md`. | Done |
| P842 Part 1: runner protocol | handshake, CBOR frame codec, smux link, codec and handshake fuzzing. Owner decisions: section `P842 owner decisions` below. Plan `plans/P842.md` (Part 1). | Done |
| P842 Part 2: runner event journal | CRC32C segments, torn-tail recover, retention, full-disk pause, recover fuzzing. Owner decisions: section `P842 owner decisions` below. Plan `plans/P842.md` (Part 2). | Done |
| P842 Part 3: runner sessions | PTY and pipe agents, attach from seq, replay, attach supersede. Owner decisions: section `P842 owner decisions` below. Plan `plans/P842.md` (Part 3). | Done |
| P842 Part 4: runner daemon | 0600 unix socket with peer-uid check, `--stdio` mode, hook relay, idle exit, `kira-runner` build and bundle. Owner decisions: section `P842 owner decisions` below. Plan `plans/P842.md` (Part 4). | Done |
| P842 Part 5: desktop runner client | reconnect state machine, ack and dedupe, `runner_sessions`, local launcher, side-by-side versions. Owner decisions: section `P842 owner decisions` below. Plan `plans/P842.md` (Part 5). | Done |
| P842 Part 6: runner fault suite | seeded chaos harness, model-based replay test, soak, leak checks. Owner decisions: section `P842 owner decisions` below. Plan `plans/P842.md` (Part 6). | Done |
| P842 Part 7: runner file ops and task folder Store | file ops and watch, runner-backed task folder `Store` with offline cache (Stream A). Owner decisions: section `P842 owner decisions` below. Plan `plans/P842.md` (Part 7). | Done |
| P842 Part 8: runner git and pack streams | git exec and pack streams, desktop bare mirror, gitbridge, seeding (Stream B). Owner decisions: section `P842 owner decisions` below. Plan `plans/P842.md` (Part 8). | Done |
| P842 Part 9: Docker host record and image build | host record and layered `kira-dev` image build (Stream C). Owner decisions: section `P842 owner decisions` below. Plan `plans/P842.md` (Part 9). | Done |
| P842 Part 10: `kira-git` routed ops | routed ops with offline queue and host ops prompt (Stream B, after Part 8). Owner decisions: section `P842 owner decisions` below. Plan `plans/P842.md` (Part 10). | Done |
| P842 Part 11: Docker container lifecycle | container lifecycle, runner copy-in, docker exec transport, real-container suites (Stream C, after Part 9). Owner decisions: section `P842 owner decisions` below. Plan `plans/P842.md` (Part 11). | Done |
| P842 Part 12: agent terminals on the runner | terminal backend seam, tracker reattach, hook relay decode, detach on quit. Owner decisions: section `P842 owner decisions` below. Plan `plans/P842.md` (Part 12). | Done |
| P842 Part 13: MCP proxy through the runner | persisted grants, fail-closed MCP and approvals. Owner decisions: section `P842 owner decisions` below. Plan `plans/P842.md` (Part 13). | Done |
| P842 Part 14: headless runs on the runner | harness spawner seam, run reattach at recover. Owner decisions: section `P842 owner decisions` below. Plan `plans/P842.md` (Part 14). | Done |
| P842 Part 15: host tasks in ADE | task host, launch into host, seed step, host prepare, named refusals. Owner decisions: section `P842 owner decisions` below. Plan `plans/P842.md` (Part 15). | Done |
| P842 Part 16: Hosts UI | bound service, Settings Hosts pane, location badges, title bar host state, flow and UI specs. Owner decisions: section `P842 owner decisions` below. Plan `plans/P842.md` (Part 16). | Done |
| P842 Part 17: launch dialog host picker and offline UI | offline terminal and blocked ops, pane notices, flow and UI specs. Owner decisions: section `P842 owner decisions` below. Plan `plans/P842.md` (Part 17). | Done |
| P844 | Script resume starts the script: resuming a script from anywhere starts it without opening its module (today it only starts after the user goes to that module). Owner request 2026-12-08. Plan `plans/P844.md`. | Done |
| P845 | Window colors and title bar polish: color picker shows the same colors as the actual color; review window tabs use the window color, not the repo color (one window per repo/branch); gap between the Kira icon and title and the traffic-light buttons in the title bar. Owner request 2026-12-08. Plan `plans/P845.md`. | Done |
| P846 | Task list tooltips revamp: layout and copy redone from scratch, readable at a glance. Owner request 2026-12-08. Plan `plans/P846.md`. | Done |
| P847 | `kira-git` over exec: the exec environment misses the shell config git needs (hooks do not run). Owner request 2026-12-08. Plan `plans/P847.md`. | Done |
| P848 | SlickGrid fast-scroll regression: rows vanish and take a while to repaint after the latest SlickGrid upgrade. Owner request 2026-12-08. Plan `plans/P848.md`. | Done |
| P849 | Quit and stop-all control for runner-held processes: closing Kira with live work asks Stop all, Keep running or Cancel; an always-available Stop all (App menu, command palette, per host) ends every agent, run, script and other runner session on local and Docker hosts and closes their idle runners. Owner request 2026-12-08: the runner keeps processes alive across quit, so stopping must be simple and explicit. Plan `plans/P849.md`. | Done |

### P838 Part 1 Result

Commits (base `9ba0e2dbe`): `3cbfed6cf` ratchet core, `f72c188cd` skips, `67411d8fc` dead code,
`7a10ddb41` audits, `3e669c094` hooks and CI, `c0cf9e819` docs and findings, `d8547669f` reuse
`runCmd` (the first `lint:dup` run flagged a duplicate spawn helper in `gotool.ts`).

Net: +873 / -86 lines over the part's files (`git diff --numstat 9ba0e2dbe`, excluding SPEC and
`plans/P838.md`). Split: code and wiring +666 / -68, JSON baselines +153, docs and findings +54 /
-18 (rounded, includes the findings file).

Files: `scripts/checks/{ratchet,ratchet.spec,gotool,skips,skips.spec,deadcode,govuln,jsaudit}.ts`,
`scripts/checks/baselines/{skips,deadgo,govuln,jsaudit}.json`, `scripts/dedup/{ratchet,ratchet.spec,
config}.ts`, `knip.json`, `package.json`, `go.mod`, `go.sum`, `.githooks/pre-push`,
`.github/workflows/pr.yml`, `docs/DEV_ENVIRONMENT.md`, `docs/architecture/{testing,
known-open-items}.md`, `plans/P838-findings.md`.

Checks run, real counts (detail in `plans/P838-findings.md`):

- `lint:dup` unchanged: within baseline (4.6 to 5.9 s), `baseline.json` untouched.
- `lint:skips`: 0 hard-fail, 0 TODO outside 4 allow-listed files, 29 TS runtime skips in 9 files,
  87 Go skips in 61 files (baseline 70 keys), 0.4 s.
- `lint:dead:go`: linux 43, darwin-purego 37, intersection 37 in 25 files (baseline 37 keys);
  nested module 0; 729 without `-test`; about 50 s.
- `audit:go`: 1 called OSV `GO-2026-6859` in root-linux and root-darwin (baseline 2 keys), nested
  0 called; about 66 to 78 s.
- `audit:js`: 24 advisories in 11 packages (baseline 24 keys); 0.2 s.
- `typecheck`, `lint` (pre-commit ran it on every commit), `lint:dead` (knip), `bun test
  scripts/checks scripts/dedup` (31 pass), `go build ./...`: green.
- Proof runs (deliberate violation, then clean rerun) for every check: findings "Proof runs".

Deviations from the plan:

- TS runtime skips measured 29 (plan 18): `heap-ram.spec.ts` holds 21, not 9. Go 87 (plan 88; the
  88th was a commented `t.Skip`).
- `deadcode.ts` and `govuln.ts` run their OS and module passes in sequence, not in parallel: three
  parallel type-checks were OOM-killed in the sandbox.
- `package.json` also carries the `test:unit` entry for `scripts/checks` (group 1) and the
  `lint:all` addition of `lint:dead:go` (group 4), not only the group pathspecs listed.
- `scripts/dedup/config.ts` gained an `env` option on `runCmd` (follow-up commit `d8547669f`) so
  `gotool.ts` reuses it.
- `lint:skips` allow-list also holds its own `skips.ts` and `skips.spec.ts` (marker words in
  patterns and cases).
- `lint:skips` ratchets also `test.skipIf(` and `testInfo.skip(` as runtime skips (none present).
- Not done, belongs to Parts 2 and 3: `lint:all` additions `lint:cycles` and `lint:licenses`,
  their hook and CI steps, `overview.md` and `ui.md` edits.

### P838 Part 2 Result

Commits (base `709dd52e0`): `2b6f544b4` licence check, `a22795fd0` hooks and CI, `f6148b742` and
`cb30886c5` docs and findings, `d1afca57e` rename (the first `lint:dup` run flagged a helper named
`glob` against the `path-glob` family).

Net: +1,110 / -6 lines (`git diff --numstat 709dd52e0`, before this SPEC edit). Code and wiring
about 360, `licensePolicy.json` 529 (formatted, 162 `direct` entries), baseline 17, findings and docs
about 200.

Checks run: `lint:licenses` 7 to 8 s, within baseline (12 keys: 2 Go, 10 JS); 1130 JS packages and
182 Go library lines (root) read; 90 JS and 70 Go direct dependencies seeded `baseline`. `lint:dup`
within baseline, `lint:dead` (knip), `lint`, `typecheck` (pre-commit), `bun run test:unit` (2050
pass). Proof runs: findings "Part 2 proof runs".

Findings: "Licence alternatives" in `plans/P838-findings.md` (per dependency: shipped or build-time,
call sites, permissive candidates, gaps, migration, recommendation). Replace: `golang-lru/v2`
(ttlcache) and `mariadb` (mysql2). Keep: `go-sql-driver/mysql` (spike go-mysql-org only on request),
`lightningcss`, `elkjs`, fonts, codicons, sharp-libvips, `spdx-exceptions`; `NOTICES.md` sections
missing for the shipped MPL, EPL and OFL ones.

Deviations: `lint:licenses` is in the pre-push full-run branch only (any lockfile, `package.json`,
`go.mod` or `go.sum` change already forces the full run through `hook-scope.sh`); no `overview.md`
edit (no check list there). JS reader walks bun's `.bun/` store, so it sees 1130 packages (plan
1101). `khroma` has no `license` field (plan said `MIT*`): `packages` override, MIT file verified.

### P838 Part 3 Result

Commits (base `0fb31edd3`): `631ad49f1` move `useSeenSaved` to `views/shared/request/`, `5ffcbb6f2`
dependency-cruiser boundaries replace Biome import rules, `a167140cd` cycle baseline, `6e3cbd225`
depguard, `9f0616a5e` hooks and CI, `d68b67709` docs and findings.

Net: +604 / -358 lines (`git diff --numstat 0fb31edd3`, before this SPEC edit), net +246 against the
plan's 820. `biome.json` -285, `.dependency-cruiser.json` +266, `deps.ts` +102, baselines +30,
`bun.lock` +95 / -28, docs and findings +65.

Checks: `lint:deps` 4.1 to 4.9 s, 22 rules (17 ported from the 12 Biome overrides, 4 new, plus
`no-circular`), 0 violations after the move, baseline empty. `lint:cycles` 6.0 s, 49 cycles: 28
shadcn-vue barrel cycles exempt by rule (owner item 1, default), 21 baselined. depguard: 2 rules,
0 issues. Proof runs in the findings "Part 3 proof runs" (new boundary import, new cycle, depguard
violation, `--update` refusing a raise). UI specs `api-request-conflict`, `grpc-request-conflict`,
`grpc-request` 27 passed after the move; `lint`, typecheck, `lint:dup`, knip, `lint:go` clean.

Findings complete: 12 ranked fix groups plus the landed move, 7 owner items with defaults chosen
(exempt barrels; Part 2 licence recommendations; accept direct-dependency baseline; override dompurify
and accept dev-only advisories; fail on high and critical in PR CI; keep result-dependent skips; no
macOS CI run, open item). Fix phases follow as new rows.

### P840 Part 1 Result

Commits (base `09e22640d`): `5890c9851` workerproc and `layeringtest.Run`, `acb6562a6` shared helpers,
`ab5432f5a` kira-space functions, `485223546` textloss test, `a16fd0a05` `deadgo.json` to `{}`.

Net: +48 / -518 lines. 36 functions deleted with cascades; `gopsutilCreateTime` moved into
`probe_darwin.go` (row 25). `lint:dead:go` baseline 37 keys to 0.

Checks: `go build ./...`, darwin purego build and `go vet`, root and nested `go vet`: clean. `lint:go` 0
issues. `go test -count=1` on 21 touched packages: all ok. `lint:dead:go` within baseline (104.7 s).
`test:claude:db`: ok (16 passed, 175 s). `test:claude` (auth probe `ok`): 46 passed; failures
`TestAdeReviewStep` (flaky, passed on rerun), `TestAdeReviewLost` (implement step never reaches review
waiting within 3 m), `TestDbMcpBrowseThroughClaude` and `TestRealClaudeSettingsUntouched` (both passed
on rerun). `TestAdeReviewLost` and `TestAdeReviewStep` also fail on base `09e22640d` in a clean
worktree: model nondeterminism, not this phase.

Deviations: `textloss_test.go` called `lost` with the removed `prose` argument (plan said it did not):
dropped the argument and the two prose-only cases. `probe_darwin.go` (`darwin && cgo`) is not
compilable here: verified in macOS CI only. `go test` of `flowharness`, `ipcfixture`, `testsupport`
covered by build and vet.

### P840 Part 2 Result

Commits: `6a6295e89` api-core cycles (`dynamic/loader.ts`, `escapeLiteral.ts`), `837550326`
`openAdeRepos` out of the store, `6f59281e9` `rowKey.ts` leaf and `containerPathFor` into
`completion.ts`, `611f90421` `cycles.json`.

Net: +135 / -161 lines. `lint:cycles` 21 to 17 keys (exactly the 4 planned gone, P841's 17 intact).

Checks: `typecheck`, `lint`, knip, `lint:cycles`, `lint:dup` within baseline. Unit: 261 pass, 0 fail
(`packages/api-core/test` plus 3 studio specs). Playwright `ui`, 10 plan specs: 114 passed (2.7 m).

Deviations: `studio/project/menu.ts` also imported `rowKey` from `state/tree` (plan missed it): moved to
the leaf.

Deviations: Biome held 12 `noRestrictedImports` overrides, not 11. The seam rule also allows
`packages/workbench/src/bridge/` and `repo/git/graphStream.ts` (plan listed neither). The DB-driver
rule covers every package but `db-fixtures` (a probe showed `packages/*/src` skipped `packages/shared`).
The `useSeenSaved` fix landed; no boundary violation remains. Commit order: cycle baseline and depguard
landed before the boundaries commit (its first attempt failed the 100-column comment check).

### P839 Result

Commits (base `2ed02e441`): `f2a016bc5` Go 1.27.4, `18d1f1af5` in-range JS upgrades, `cae3dd0dd`
audit:js threshold, `20aad0af4` dompurify and svgo overrides, `f32b62841` ttlcache, `d20f74c5c`
mysql2, `cc5195f08` notices and docs. Net 165+ / 136- over 26 files, excluding `bun.lock` and `go.sum`.

Baselines (lower only): `govuln.json` 2 to 0; `jsaudit.json` 24 to 10 (C2), then 0 after C3 and C4
(C3 and C4 went in order; the baseline was regenerated once at C3 because C4's lockfile was already
in the tree, so no intermediate 4-key state was committed); `licenses.json` 12 to 11 (C5) to 10 (C6).

Checks: `audit:go` called 0 on root-linux, root-darwin and the nested module; `audit:js` 0 blocking,
4 moderate printed as `report:` lines (2 glob, 2 minimatch); `lint:go` 0 issues; `lint:dead:go` and
`lint:dead` (knip) within baseline; `lint:licenses` within baseline; `typecheck`, `lint`, `lint:all`,
`build` pass; `test:unit` 2050 pass. Go tests `ade`, `gitsession`, `mobileweb`, `flows/mobileflow`,
`flows/adeflow` pass (`adeflow` 286 s; one earlier run timed out under load, lone rerun passed). One
targeted UI run at C4 (`proof-markdown`, `cell-editor`): 16 passed.

C3 (audit threshold) was approved by the owner before it landed: high and critical block, moderate
and low print `report:` lines, an unknown severity label blocks.

Findings:
- `monaco-editor` 0.58.0 imports its own vendored DOMPurify 3.4.17, never the npm package. The root
  `dompurify` override only replaces the unused npm copy; both advisories need `SAFE_FOR_TEMPLATES`,
  which neither Monaco nor the app sets. Recorded in known open items.
- `seti-icons` never loads its `svgo` 1.x; the nested override clears 3 svgo and 1 nth-check
  advisory, `lockfileVersion` 1 to 3. `astro/svgo` stays 4.1.0.
- ttlcache maps every golang-lru call used (strict LRU, same eviction). The idempotency store uses
  `WithDisableTouchOnHit`, so TTL counts from the write; no cleanup goroutine.

Unproven here: the mariadb to mysql2 swap in `packages/db-fixtures/support/mariadb.ts` (seed now
loaded with one `multipleStatements` root connection). No Docker in this sandbox and `e2e-real` runs
in no workflow. Owner to run `bun run test:e2e-real -- mariadb-real` on a Docker host.

Deviations: `site:build` fails here on a missing screenshot asset (`framed/build-start-board.webp`),
unrelated to the dependency changes; `astro check` is clean. Bindings and `frontend/dist` had to be
generated first (`scripts/setup.sh`, `bun run build`). Stale `node_modules/.bun/mariadb@3.5.5` had to
be deleted for `lint:licenses` to see the key drop; a fresh install has no such copy. The plan's Go
test path `./apps/kira-space/internal/fileservice` is `./internal/fileservice`. `go mod tidy` drift
(6 `go.sum` lines for go-cmdtest, renameio, x/tools submodules) was left out.

### P841 Result

R1: `state/workspace.ts` dropped 5 imports (`reviewSession`, `transport`, `repoTabs`, `tabs`, `viewState`) and calls 3 injected effects (`ensureShell`, `closeTabs`, `release`); close order unchanged. R2: `studio/state/tabKinds.ts` dropped 2 imports (`tabClose`, `tree`) and calls 3 injected deps. New `state/wiring.ts` `wireStores()`, first statement of `mountShell`, only stores closures. Both seams throw when unwired.

Net: 8 files plus `cycles.json`, 3 commits. `cycles.json` 21 to 4 keys (exactly the 17 listed removed; diff 1 insertion for `"base"`, 18 deletions). Checks: typecheck 0 errors, `lint`, `lint:cycles`, `lint:dup`, `lint:dead`, `lint:deps` within baseline or clean; `bun test apps/kira-space/tests/unit` 1111 pass in 121 files; `build:test` ok; Playwright `ui`, 17 named specs, 131 passed (3.1 min). Unit spec `http-send-tab-close-leak` now calls `wireStores()`; no other spec needed it.

Deviations: none from the plan. `bun run setup` was needed to generate bindings in the fresh worktree (its `go.sum` change reverted, stream A owns it). A 101-column comment in `repoTabs.ts` was rewrapped to pass `check-conventions`.



### P842 Part 1 Result

New `internal/runner/proto` (6 source files, 3 test files, about 480 lines with tests): `messages.go` (registry, `Head`, `Hello`, `HelloAck`, `HelloReject`, `Error`, `UnknownTypeError`), `frame.go` (`Marshal`, `Unmarshal`, `WriteFrame`, `ReadFrame`, `MaxFrame`), `handshake.go` (`ClientHandshake`, `ServerHandshake`, `ServerInfo`, `RejectError`, `Hello.Supports`), `mux.go` (`MuxConfig`, `NewClientSession`, `NewServerSession`, `OpenControl`, `AcceptControl`). Deps: `xtaci/smux` v1.5.62, `fxamacker/cbor/v2` v2.10.0 (plus transitive pion/transport/v5, puzpuzpuz/xsync/v4, x448/float16, all MIT); `licensePolicy.json` direct entries; no `NOTICES.md` line (MIT attribution needs none). depguard `runner-lean` added (strict allow list; checked with a forbidden import). New `docs/architecture/runner.md`, linked from `ARCHITECTURE.md`.

Checks: `go build ./...`, `go vet`, `bun run lint:go` 0 issues, `go test -race ./internal/runner/...` pass; `lint:licenses`, `lint:deps`, `lint:dead:go`, `audit:go`, `lint:skips` within baseline, none raised. Fuzz 120 s per target: `FuzzFrameDecode` 16.1M execs, `FuzzHandshake` clean, no crashers.

Deviations: decoder also forbids CBOR tags and indefinite lengths (stricter than the plan). Control stream is the first client-opened stream, not literally smux id 1 (smux ids start at 2 and 3). Unrelated `go.sum` drift from `go mod tidy` (go-cmdtest, google/renameio v0.1.0, x/tools) left out. Fuzz ran 2 min per target, not 10; no `testdata/fuzz` corpus checked in (seeds live in `f.Add`). `runner-lean` allow list also names `filelock`, `localsock`, `fsnotify`, `renameio`, `gopsutil`; `runnertest` is excluded.

### P842 Part 2 Result

New `internal/runner/journal` (`fs.go`, `record.go`, `log.go`, `session.go`, 2 test files, `testdata/fuzz` regression corpus). Stdlib plus `backoff/v5` (already direct); no new dependency. Exported: `FS`, `File`, `OS`, `IsDiskFull`; `Kind` (`KindOutput|Line|Hook|Exit|Gap|Meta`), `Record`, `MaxPayload`, `Gap`, `GapReason`, `EncodeGap`, `DecodeGap`; `Log` (`OpenLog`, `Append`, `Sync`, `LastSeq`, `Close`), `LogOptions`, `RecoverReport`, `Trim`; `Session` (`OpenSession`, `Append`, `AppendWait`, `Read`, `LastSeq`, `Sync`, `Close`, `Remove`, `Recovery`), `SessionOptions` (`FS`, `SegmentSize`, `OutputRetain`, `SyncInterval`, `RetryInitial`, `RetryMax`, `OnPause`), `Reader` (`Next`, `Close`). Section in `docs/architecture/runner.md`.

Checks: `go build ./...`, `go vet`, `bun run lint:go` 0 issues, `go test -race ./internal/runner/...` pass; `lint:licenses`, `lint:deps`, `lint:dead:go`, `audit:go`, `lint:skips` within baseline. `FuzzJournalRecover` 120 s clean (17.5k execs, disk bound); first run found an undetected truncation of a sealed segment at a record boundary, fixed by sealing (rename to `<first>-<last>.seg` at rotation), crasher kept in the corpus.

Deviations: retention gap is synthesized on read from a durable `trim` file (`Seq` = newest lost output seq), not a stored record, so seq stays dense and ordered. `AppendWait` retries the blocked record instead of dropping it; `gap{disk}` appears only when the caller's ctx ends first. Retention keeps whole segments totalling at least 8 MiB (8 to 12 MiB). Fuzz ran 2 min, not 10.

### P842 Part 3 Result

New `internal/runner/daemon` (`manager.go`, `session.go`, `spawn.go`, `attach.go`, `sysproc_linux.go`, `sysproc_other.go`, `session_test.go`) and `proto/sessions.go` (messages `Spawn`..`Detached`, ids 16-27, `SpawnSpec`) plus `proto/payload.go` (`LinePayload`, `HookPayload`, `ExitPayload`, `MetaPayload`, `Encode`, `Decode`). No new dependency. Exported: `Config`, `Manager` (`NewManager`, `Spawn`, `Session`, `List`, `Live`, `Remove`, `Close`), `Session` (`ID`, `Done`, `Info`, `Attach`, `Write`, `CloseInput`, `Resize`, `Signal`, `Kill`, `AppendHook`, `Ack`), errors `ErrSuperseded`, `ErrAhead`, `ErrExited`, `ErrSpecConflict`, `ErrRunning`, `ErrBadSession`, `ErrBadSpec`, `ErrNoSession`, `ErrClosed`, `ErrHookTooLarge`. Section in `docs/architecture/runner.md`.

Checks: `go build ./...`, `go vet`, `bun run lint:go` 0 issues, `go test -race ./internal/runner/...` pass (daemon suite 3 runs); `lint:licenses`, `lint:deps`, `lint:dead:go`, `audit:go`, `lint:skips` within baseline. Tests: live-to-replay handoff equals pure replay and resume, supersede race x50, durable-only delivery behind a gated fsync, retention gap with repaint window and events intact, idempotent concurrent spawn, leftover-child kill and `exit{Lost}` on restart, pipe lines and exit, input, resize, ack, remove.

Deviations: no `bytering.Ring` and no ring move; an in-memory record tail (1 MiB) serves live streams and the repaint window with seqs intact, so the ring move stays Part 4's refactor only if it still wants the type. Crash caveat handled by group commit: attach streams send only fsynced records (output waits at most one fsync, 10 ms gap). Pgids live in each `session.json`, not a shared `state.json`; Part 4 may mirror them. Retention repaint widens the journal's `gap.To` instead of sending a second gap, to keep seqs unique.

### P842 Part 4 Result

New in `internal/runner/daemon`: `server.go` (`ServerConfig`, `Start`, `Run`, `Server`, `ErrAlreadyRunning`, `DefaultIdleTimeout`), `conn.go` (stream dispatch), `paths.go` (`SockPath`, file names, short-socket fallback), `logfile.go` (4 MiB rotation, keep 2), `peercred_{linux,darwin,other}.go`, `hooks.go` (relay, `MaxHookRequest`, `HeaderTerminal`, `HeaderHookTimeout`, `OfflineReason`), `stdio.go` (`RunStdio`, `StdioOptions`, `StartProcess`), `server_test.go`; `proto/hooks.go` (`HookReply` 28, `HookEnv` 29, `HookEnvReply` 30, error codes); `Session.recordWith`/`appendHookWith` register a reply slot before a hook record is visible. Entry point `apps/kira-space/cmd/kira-runner` (`daemon`, `--stdio`, `idle`, `version`). Build: Taskfile `build:runner` (darwin-arm64, linux-amd64, linux-arm64, `CGO_ENABLED=0`), copied to `Contents/Resources/runner/` by `create:app:bundle` and `run`. No new dependency. Facts: `docs/architecture/runner.md` "Daemon process".

Checks: `go build ./...`, `go vet`, darwin and linux-arm64 `CGO_ENABLED=0` builds and darwin vet, `bun run lint:go` 0 issues (`runner-lean` holds for `cmd/kira-runner`), `go test -race ./internal/runner/...` pass (daemon suite 5 runs); `lint:licenses`, `lint:deps`, `lint:dead:go` (7 to 6 unreachable), `audit:go`, `lint:skips` within baseline. Tests: peer uid read and enforced, stdio transcript equals socket transcript, hook relay offline (durable, deny at timeout, late reply dropped), decision reply, oversize slimming, idle exit held by client and session. Manual: `--stdio` starts a detached daemon that outlives the shim; long state path moves sockets to `$TMPDIR/kira-run-<hash8>`.

Deviations: no `internal/bytering` move (Part 3 has no ring; nothing wants the type). Listener, stdio and hook relay are one commit (code is mutually dependent). Hook socket path, curl fallback and shim env reads stay with Part 12. No `Shutdown` or forget message; Part 5 adds what it needs. Hook decisions wait the full timeout even with no desktop attached, so a reconnect inside the window still answers. Taskfile cannot run here (no `task`); the build loop was run by hand.

### P842 Part 5 Result

New: `internal/runner/transport` (`Transport`, `Link`, `UnixSocket`); `internal/runner/client` (`conn.go` `Conn`, `Dial`, `AttachStream`; `client.go` `Client`, `State`, `Config`, `SeqStore`, `Handler`; `session.go` `Session`; `launcher.go` `Launcher`, `Version`); `proto/hooks.go` `Forget` 31 and `Forgotten` 32 with the daemon op in `conn.go`; migration `0124_p842_runner_sessions.sql`, `repos.RunnerSessionsRepo`, regenerated `kiraschema` and `testdata/schema.sql`. `daemon.DialDaemon` and `daemon.LockFree` exported from `stdio.go`. No new dependency. Facts: `docs/architecture/runner.md` "Desktop client".

Fixes found on the way: `Manager.Remove` raced the exit meta write of a just-exited session (left a stray `session.json`, "directory not empty"); it now waits for `Session.Done`. PTY `Resize` read the descriptor while `closeRd` closed it (race detector); both now share a lock.

Checks: `go build ./...`, `go vet`, darwin vet of `internal/runner/...`, `go test -race ./internal/runner/... ./apps/kira-space/internal/storage/...` pass, `bun run lint:go` 0 issues, `lint:dup`, `lint:dead:go`, `lint:licenses`, `audit:go`, `lint:skips`, `lint:deps` within baseline. Tests: reconnect after a cut link (seqs dense, exit once), dedupe and store seq never moving back, offline then connected, version mismatch fails, supersede and forget, session controls, launcher install, start via the test binary as `kira-runner`, versions and GC.

Deviations: reconnect backoff is a `Config.Backoff` factory (`cenkalti/backoff/v5` `Retry` owns its timer), not a clock seam; offline is "N failed dials" not a duration. No reorder buffer in the client (Part 6 `msgfault` reorder cases drop late lower seqs; decide there whether that suffices). `Spawn` on `Client` and `Conn` is named `Start` (dup ratchet family `spawn`). `UnixSocket` has no `Name` tag. The launcher takes the bundled binary path (`Source`) from its caller; locating `Contents/Resources/runner/<os>-<arch>` is Part 12 wiring. Local `Transport` ensures the daemon on every dial, so a `kill -9`ed daemon restarts on the next reconnect.

### P842 Part 6 Result

New: `internal/runner/runnertest` (harness: `Seeds`/`Each`, `faultconn`, `msgfault`, `faultfs`, `Ledger`, `Proc`, `Hooks`, `Leaks`, `Main`) and its tests (`chaos_*`, `model_test.go`, `soak_test.go`). Dependency `go.uber.org/goleak` v1.3.0 (MIT, `licensePolicy.json` entry). Protocol: `Debug` 33 and `DebugInfo` 34 (daemon counts, only with `KIRA_RUNNER_DEBUG=1`); `client.Config.Intercept` seam. Facts: `docs/architecture/runner.md` "Fault suite"; commands: `docs/DEV_ENVIRONMENT.md`.

Bugs found: a hook queued behind the exit record landed after it (`fix(runner): refuse a hook that queued behind the exit record`, `Session.ended`). The rest were test races fixed in the suite: full-disk threshold above the bytes a short run writes, a shared rand in the soak plan draw, stale attaches in the model.

Outcomes: `go test -race ./internal/runner/...` 5 consecutive clean runs. `TestRunnerSoak` 10 m with `-race`: 2815 sessions, 15 lost to 2 daemon kills, 10 client restarts, 18 links, 7 faults fired; daemon descriptors 14 to 13, goroutines 18 to 12, no session or agent group left. `FuzzSessionModel` ran 10 m, 6 m and 8 m rounds; every finding was a model-test race (stale attach from a closed client superseding a live view; truth view resuming from a stale seq), fixed in the test with reopen helpers, none in the daemon. Corpus gained `pipe-restart-replay-late-attach`, `pipe-restart-replay-hook-attach`, `pipe-replay-after-spawn`; 200 runs of the corpus under 8-way load pass.

Checks: `go build ./...`, `go vet`, darwin vet of `internal/runner/...`, `bun run lint:go` 0 issues, `lint:licenses`, `lint:deps`, `lint:dead:go`, `audit:go`, `lint:skips`, `lint:dup` within baseline.

Deviations: scenarios live in `runnertest` beside the harness, not `runnerflow`, so the seed replay command works. The client has no reorder buffer, so reorder runs assert order and no repeats, not completeness. Handshake byte-flip offsets that stall until `HandshakeTimeout` are skipped in the flip test. The suite takes about 80 s under `-race` (`-short` runs 6 seeds).

Flake fix: `TestRunnerSoak` failed 1 in 10-80 runs three ways. A slot used a client the soak just closed (`runner client closed`): slots now repeat idempotent `Start`/`Forget` on the replacement. A kill between the exit record and the meta write made the next daemon append a `Lost` exit behind the real one: `reopen` now keeps a journaled exit. An `Attach` from a link that died before its frame was read superseded the live link (`attached by another client`, session never exits): `Attach` carries `Owner` and `Gen`, the daemon refuses an older gen of the same owner (`ErrStale`), and a client closed while dialing no longer attaches. 150 clean 4 s soak runs, 8 clean `go test -race ./internal/runner/...`.

### P842 Part 7 Result

New: `proto/files.go` (ids 35-47), `daemon/files.go`, `daemon/watch.go`, `client/files.go` (`Client.Files(root)`), `apps/kira-space/internal/hosts/hoststore` (`Store`, offline copy, `Follow`), tests `runnertest/files_test.go` and `hoststore/store_test.go`. `store.Info.Stale` and `store.ErrUnavailable` added. `internal/fileservice` added to the `runner-lean` allow list (leaf package, same refuse policy as `Local`). No new dependency. Facts: `docs/architecture/runner.md` "File ops, watch, task folder store".

Bug found by the suite: a chunked write checked `ifVersion` only at its first chunk, so an agent write between first and last chunk was overwritten; the last chunk now rechecks before commit (`fix(runner): recheck a chunked write's version before it commits`).

Checks: `go build ./...`, `go vet`, darwin vet of `internal/runner/...`, `go test -race ./internal/runner/... ./apps/kira-space/internal/{taskfiles,hosts}/...` clean (a first run under parallel load hit the known `hook answered 410` flake in `TestChaosLink` and `TestChaosDuplicate`; both pass alone and in a lone full-package run), new concurrency tests 5 to 8 clean `-race` loops, `lint:go` 0 issues, `lint:dup`, `lint:dead:go`, `lint:skips`, `lint:licenses`, `lint:deps`, `audit:go` within baseline.

Deviations: no `store.Rooted` interface (no caller until Part 15). Requests carry no id: each file op uses its own smux stream. Listing is one frame, cut at 4000 entries (`ErrTooManyFiles`; task callers cap at 500). `Store` wraps `*client.Client`, not `*client.Conn`, to see offline. Watch is `Store.Follow`, `Files.Changes` (dup ratchet family `file-watch`); the offline copy is `offlineCopy` (family `cache`). Wiring `Follow` into `SyncTaskFiles` is Part 15. `kill -9` of the daemon mid-upload leaves a hidden temp file, like the local store after a crash.

### P842 Part 8 Result

New `internal/runner/pack` (`HalfCloser`, `Relay`, `Service`), `proto/git.go` (types 64-70: `GitExec`, `GitResult`, `PackStream`, `PackReady`, `BridgeOpen`, `Serve`, `Served`; code `unavailable`), `daemon/git.go` and `daemon/pack.go` (`streamOp`: one stream per git exec, pack stream or bridge; `deskSlot` keeps the latest desktop link), `client/git.go` (`Conn.GitExec`, `PackStream`, `Bridge`, `Options.OnPeerStream`, `ServePack`, `RunPackBridge`), `kira-runner pack-bridge` (`cmd/kira-runner/kiragit.go`). Desktop `apps/kira-space/internal/hosts/hostgit`: `Mirrors` (bare mirror, `Update`, `ServePeer`, `FetchHost`), `Bridge` and `RunBridgeShim` (`kira gitbridge` in `appwire.RunArgvShim`), `Seeder` (visible `kira-git seed` lines; three pack stream tries, then `git bundle` through `Files`), `Runner` (`gitclient.Runner` over `GitExec`; `gitclient.HostArgv` exported). No new dependency. Section in `docs/architecture/runner.md`.

Checks: `go vet`, `GOOS=darwin go vet ./internal/runner/...`, `golangci-lint` 0 issues, `lint:dup`, `lint:dead:go`, `lint:licenses`, `lint:deps`, `lint:skips`, `audit:go` within baseline. `go test -race` on `internal/runner/...`, `hostgit`, `gitclient`, `appwire` pass; the pack and git tests ran 6 times, `hostgit` 3 times. Tests: GitExec results, refusals and the output cap; fetch both ways and push over pack streams; no-desktop bridge; a stream cut at seeded byte offsets leaves no ref and a repeat finishes with `git fsck --strict` clean; resume after a failed fetch; six concurrent fetches; seed, re-seed, `--depth`, bundle fallback, fetch back through `gitbridge`, `Runner`, bridge refusals.

Deviations: pack protocol v0 only: git's `ext::` transport never asks for v2 (`GIT_PROTOCOL` stays empty with `protocol.version=2`); the runner forwards `GIT_PROTOCOL` when git sends one. `GitExec` and pack streams use one stream each, so a long git does not block the control stream (the plan listed control-stream ops). `Serve` is a request with a `Served` reply, so the desktop role is set before any bridge. `pack` is a new package so runner and desktop share the relay. Fixed on the way: `Session.CloseInput` failed when the child had exited (flaked `TestPipeSessionLinesAndExit`); the `apps/kira-space/tests/claude` module's `go.mod` and `go.sum` lacked the Part 1 dependencies, which broke `lint:dead:go`. The bundle path writes through a `Files` interface the host Store's file ops (Part 7) satisfy at wiring time (Part 15). Under heavy machine load `TestChaosLink/partition` and `TestChaosReorder` once answered a hook 410 (session already exited); both pass alone.

### P842 Part 9 Result

New: `internal/hosts` (record, `Check`, `Store` over `hosts`), `hosts/dockerhost` (`Builder`, `CLI`, embedded `kira-dev`, example and user Dockerfiles), migration `0125_p842_hosts.sql` (`hosts`, `ade_tasks.host_id`). No dependency added, so `licensePolicy.json` is unchanged; `NOTICES.md` has "Docker host images". Real build test: custom debian base plus git/curl script, three layers, uid 1000 user.

Deviations: `Store` lives in `hosts`, not `storage/repos` (stream-local, no dependency on stream A files). `Validate` is `Check` (dup family `form-validate`). Not run here: a full `kira-dev` build (curl exit 60: sandbox proxy CA, fine with the CA added).

### P842 Part 10 Result

New `internal/runner/kiragit` (`Run`: push, pull, fetch, status; argv[0] `kira-git` or `kira-runner kira-git`), `proto` ids 71-75 (`RoutedOp`, `OpStep`, `OpDone`, `OpStatus`, `OpList`), `daemon/ops.go` (queue in `<state>/ops.json`, one ordered worker, `Serve` wakes it), `client.Conn.RoutedOp` and `OpStatus`, `hostgit/ops.go` (`Ops`, `PeerHandler`: fetch from the host into the mirror over a pack stream, push to origin from the mirror, origin fetch then host fetch then `merge --ff-only`), migration `0127_p842_host_git_ops.sql` with `repos.HostGitOpsRepo`, and the `host.ops` prompt fragment (`HostOps`, i18n entry, golden, budget 737).

Checks: see the Part 8 list; all within baseline. `go test -race` on `internal/runner/...`, `hostgit`, `storage/...`, `llmprompts`, `i18n` pass; the routed op and `kira-git` tests ran 5 to 8 times.

Deviations: the queue is `<state>/ops.json`, not `state.json` (a stopping daemon deletes `state.json`; the queue must outlive it). A queued op also covers a link lost mid-op: it returns to the queue and the worker waits for the next `Serve` or op. The mirror step prints the branch tip, not an object count. Frontend: the blocked-op reason is stored (`host_git_ops.state = blocked`, `reason`) but no host task UI exists yet (Part 9 adds hosts, Part 15 host tasks); the Vue surface for blocked ops and its UI spec land with that screen. `Ops` has no caller in the app yet for the same reason; `Sources` and `Creds` (the askpass broker's `WithOp`) are injected by Part 15. `HostOps` has no caller until Part 15 launches host tasks. Shared files for the landing rebase: `proto/messages.go` (5 `register` lines), `proto/git.go` (own block), `daemon/server.go` (`ops` field, `opLoop`, open the queue), `daemon/conn.go` (`ops.poke()` after `desk.set`), `daemon/git.go` (two `streamOp` cases), `runnertest/main.go` and `packhelper.go` (`kira-git` mode), `cmd/kira-runner/main.go`, `storage/migrations/embed.go`, `storage/repos/repos.go`, `storage/testdata/schema.sql` and `kiraschema_gen.go` (regenerate after the rebase: `go test ./apps/kira-space/internal/storage -run "TestKiraSchema|TestSchemaSnapshot" -update`), `registry.go`, `golden_test.go`, `budget.tsv`, `en.json`.

### P842 Part 11 Result

New: `ProcStdio` transport (`internal/runner/transport`, own pipes, 64 KiB stderr cap, close grace 2 s), `runnertest.StdioMain` (test binary acts as `kira-runner --stdio`), `dockerhost.Containers` (named volumes `kira-host-<id>-work` and `-home`, create, tar copy-in of `/opt/kira/runner/<ver>/kira-runner` plus `bin` symlinks, start, check, stop, remove), `dockerhost.Backend`, `hosts.Manager` (states absent to error, build log, recreate refused while a session is live, offline then reconnect from the client state machine), `docker.Manager.APIClient` and `CLIEnv`. Docker credentials stay with the CLI.

Tests: fault suite over `ProcStdio` (cut, truncate, half-close, partition; dense ledger, one exit), manager lifecycle and offline/reconnect with a stand-in backend, general real-container `TestHostSessionOverExec` and `TestBuildCustomImage`, complete suite (`KIRA_FLOW_COMPLETE=1`): image cache, recreate keeps volumes, runner update side by side with a live session, stop then reconnect, alpine user layer, missing git/curl named. All passed here with real Docker (`KIRA_FLOW_DOCKER=require`).

Deviations: alpine scenario installs no packages (sandbox proxy CA blocks `apk`); it asserts uid 1000, a running static runner and the git/curl `CheckError`. Seed and `kira-git push` scenarios belong to stream B. The host user is addressed as `1000:1000`.

### P842 Part 12 Result

New: `terminal.Backend` seam (`ptyBackend` keeps the local PTY; `Registry.SetAgentBackend`, `OpenParams.Backend`, `Service.Reattach` with held output), `hooks.DecodeEvent` and `harness.HookDecoder` and `Hooks.Deliver` (one decode for HTTP and runner relay), env-driven hook shim (`KIRA_AGENT_HOOK_SOCKET`, `KIRA_AGENT_HOOK_TOKEN`, `KIRA_AGENT_CURL`; status line stays on the desktop listener via `KIRA_AGENT_STATUSLINE_*`), `Spawned.Pid`, package `agentrunner` (`Host`, `Compose`, `Backend`, `Reattach`, `Detaches`, `Bundled`), `Tracker.ReattachAll` and `SetDetaches`, `Recover(keep...)`, `appwire.Options.Runner`, `flowharness.WithRunner`.

Behaviour: agent terminals of providers with a hook decoder (Claude) run on the local runner; quit detaches tracked sessions and leaves them running; the next start reattaches from `runner_sessions.last_seq`, replaying hooks once; lost sessions settle as before. No bundled binary or an unreachable runner keeps the agent on a local PTY.

Tests: flows `adeflow.TestAgentSurvivesRestart`, `termflow.TestRunnerAgentTerminalClose`. No UI spec: no frontend change.

Deviations: statusline not relayed (runner serves `/hook` only). A reattached terminal stays held until a window adopts it (claimed in Part 17). `HookReply` decisions, headless runs, hoststore and `hostgit.Ops` wiring stay for Parts 13 to 15.

Fixes: `TestArchivedTaskKeepsData` raced the task status advance (snapshot taken at run done, now waits for status done); `MarkQuit` and `startPTY` restructured to stay inside the `lint:dup` cache and spawn baselines.

### P842 Part 13 Result

New: wire `MCPEnv`/`MCPEnvReply`/`MCPDial`/`MCPReady` (96-99); daemon MCP proxy (two loopback `httputil.ReverseProxy` listeners, ports kept in `mcpports.json`, 503 `Kira desktop offline` without a desktop); `client.ServeMCP`, `Conn/Client.MCPEnv`; migration `0126_p842_runner_grants.sql` with `repos.RunnerGrantsRepo` (`tokenauth.Store`); `agentmcp.Server.Restore`, `Grant.RunnerPort`, `Options.Store/Provider`; `dbmcp.SessionPool.Restore/Port/Store`, `SessionIdentity.RunnerPort`; `agentrunner.Host.MCPPorts`, `Config.MCPAddr`; `ade.RunnerMCP`, `TaskBoard.RestoreRunnerGrants/MCPPort`; `daemon.DecisionDeny`.

Behaviour: an agent terminal on the runner gets proxy endpoints for the agent and DB MCP servers; its tokens persist as salted hashes and are registered again for reattached sessions, so they survive a Kira restart; a grant ends with its session. Decision hooks (`PermissionRequest`) are answered with an immediate deny and a named reason instead of the 60 s timeout.

Tests: `runnertest.TestMCPProxy`, `agentmcp.TestRunnerGrantRestore`, flow `adeflow.TestAgentMCPSurvivesRestart`. No UI spec: no frontend change.

Deviations: `runner_grants` has a `kind` column (`agent`, `db`) and key `(session_id, kind, token_hash)`. No approval path exists for decision hooks (Kira registers no `PermissionRequest` hook), so the desktop always denies. Grants prune to the reattached TUI records plus Part 14 run ids. Left for later parts: headless `finish_step` offline and stuck-with-resume (Part 14), host-written MCP configs (Part 15).

### P842 Part 14 Result

Plain Space step runs of a `Streamer` provider (Claude) run on the runner as `pipe` sessions (id = run id, prompt on stdin, `runner_sessions` row). Seam: `harness.Spawner`, `Reattachable` (`Follow`), `Streamer`, `ErrDetached`; `HeadlessSpec.Spawner`. `ade.RunnerHost` (was `RunnerMCP`) adds `NewRun`, `HeldRuns`, `DropRun`. Quit detaches (grants, row, run stay `running`); stop kills. `ReattachRuns` runs before `RestoreRunnerGrants` and `Recover`: adopted runs and sessions stay running, `<run id>-*` config files stay, `superviseAdopted` follows from `last_seq + 1` and ends through `endAgentRun`. Grants keep set now includes adopted session ids. An adopted run that exits with no `finish_step` becomes `stuck` with `Launch.ResumeID`. `finish_step` while down gets 503 from the proxy. Flows: `TestHeadlessRunSurvivesRestart`, `TestHeadlessRunFinishWhileDown`, `TestHeadlessRunStop`. No UI spec: no frontend change.

Deviations: seam is `Run(ctx, argv, procgroup.Opts)`, not a Process object. Rebase, review rounds, smart steps, sandboxed runs and prompts over 512 KiB stay local. OpenCode stays local. A `finish_step` accepted just before the quit loses its report (run goes stuck-resumable; `known-open-items.md`). Part 15: host-written MCP configs.

### P842 Part 15 Result

Host tasks run in a Docker host end to end. `ade_tasks.host_id` (wire `hostId`, `CreateTaskArgs.HostID`) is fixed at creation; `agentrunner.Fleet` routes terminals and headless runs to the host's runner (`Tracker.SetPlacer`, `Place`, `For`, `Manager.Peer`). `hostplace.Place` is ADE's one door: `Seed` (desktop mirror, host repo, worktree at `<work>/wt/<repo>/<branch>`; step lines go to the setup log, which the seed creates and the next setup keeps), `Store`, `Remote`, `Ship` (hook settings, scripts and MCP config copied to `<work>/.kira/<terminal>/`). Prepare runs in the host as a pipe session (`gitprepare.NewLaunchRunner`). The task folder is `<work>/tasks/<task>` and goes through `hoststore.Store` (one per task and link): `detailsFiles.open` picks Local or host, `filesDir` names the host path, folder checks use `Store.Stat`, and `taskwatch` follows the host folder with `Store.Follow` (`store.Follower`, `store.Change`; same debounce and `SyncTaskFiles` path). `TaskFolder` asserts `store.Rooted` (only `Local`); a host folder gets `notOnHost("Opening the task folder")`. `llmprompts.HostOps` is appended to the headless prompt and the first message of an interactive launch of a host task. Refused with `backend.space.hosts.notOnHost.body`: rebase and preview, review panes, script runs, agent sandbox, ref prepare scripts, orchestrator and review tasks, opening the folder. `hostplace.Config.WorkRoot` and `Runner` (default `/kira/work`, `/opt/kira/bin/kira-runner`), `appwire.RunnerOptions.HostBackend`, `HostWorkRoot`, `HostRunner` and `flowharness.WithHosts` put a second local runner behind the hosts. Flows (`adeflow/hosttask_test.go`): `TestHostTask` (seed, prepare, run in host, host ops prompt, folder and live note, refusals, `finish_step` through the host proxy), `TestHostStopAll` (`Fleet.Held`, `Links`, `Keeps`, `SetStopping`; Stop all of the host counts and ends its run), `TestHostAgent` (interactive agent in the host, same counts). No UI spec: no frontend change; Part 16 and 17 add the screens.

Deviations: `hoststore.Store.Root` is now `HostPath`, so no host store is a `store.Rooted`. Opening a host task's store starts a stopped host (bounded 2 minutes). A host Stop all ends the host's runs through the runner (the board sees an exit, run `failed`), not through the board's user stop (`known-open-items.md`). The host ops text is appended to the prompt or first message, not sent as a system prompt; an interactive launch with no first message or a resume carries none.

### P842 Part 16 Result

`bridge.HostsService` (`List`, `Add`, `Update`, `Remove`, `Build`, `Start`, `Stop`, `Recreate`, `BuildLog`) over `HostRecords` and `HostRuntime` (`hosts.Manager`); `hosts.Manager.OnChange` publishes the whole list on `kira:hosts:changed` (`bridge.PublishHosts`). `HostView` carries state, reason, `runnerVersion` and `recreatePending`. `Remove` refuses while tasks use the host (`Store.TaskCount`), then removes the container, then the record. Errors map to `backend.space.hosts.*.body`. Per-host Stop all now goes through the owners' user stop: `livework.Local.Stop` (`TaskBoard.StopRuns`, `Registry.Close`) via `stopHosted`, runner `StopAll` as backstop; `TestHostStopAll` asserts "stopped by you", known-open item removed. Frontend: `src/hosts/` (`useHostsQuery`, `useHostOf`, `useHostMutations`, `useHostBuildLog`, `HostBadge`, `HostStateDot`, `HostStateIndicator`, `HostEditForm`, `HostBuildLog`), `workbench/settings/HostsPane.vue`, title-bar `status` slot, badge in task header and plan card. Flows (`adeflow/hostsui_test.go`): `TestHostsService`, `TestHostsRemoveRefusals`. UI spec `tests/ui/hosts.spec.ts` (contract `hosts`: `List#absent`, `#connected`, `#stopped`).

Deviations: no "open host terminal" (no backend). Card badge shows only for host tasks; header always shows Local or the host. `Sheet` became `Dialog`, `Select` a `NativeSelect`, `AlertDialog` the confirm store. Badge sits in `AdeTaskCard` and `AdeTaskHeader`, not `AdeRow` (a log row). `hosts.Info` has no stale flag. No Pinia store: hosts are server state only (TanStack Query). Dialogs named `HostEditForm`/`HostBuildLog` to stay inside the dup `dialog` family baseline. `TestHostsService` is the same scenario as the UI spec. Visual baselines: none recorded (no visual spec added). Part 17 uses `useHostsQuery`, `useHostOf`, `HostView.state/reason/runnerVersion/recreatePending`, `CHANNEL.hostsChanged`, `flowharness.WithHosts`, `HostsService`, ipc keys `hostsList..hostsBuildLog`.

### P842 Part 17 Result

Backend: `livework` skips unreachable links and `StopAll` refuses an offline non-local host (`ErrHostOffline`); `hosts.Manager.Ready` (`ErrOffline`) guards `hostplace.Seed` and `Remote`, so launch, seed and Stop never hang on a down link. `HostsService.Ops` lists git op rows (`HostOpLog`). `flowharness.CutHostLink` and `HealHostLink` cut and heal the stand-in host link. Frontend: `HostPicker` (Local plus hosts, disabled hosts name a reason, a stopped host starts on launch), `HostNotice` (banner over an `inert` terminal, pane notice on branch and files panes), `HostOpsList`; i18n under `space.hosts`. Reattach: `TerminalService.Claim` (`Reown` then `Adopt`), `terminalClaim` in `coreControl`, `adoptTerminalSession(..., {claim: true})`, claim on mount in `AdeTuiPane`; flow `TestAgentSurvivesRestart` and UI spec `agent-claim.spec.ts` (contract `agent-claim`). Same scenario twice: flow `TestHostOffline` (backend result) and UI spec `host-offline.spec.ts` over contract `host-offline.json`.

Deviations: a note written while offline succeeds (DB-first; the host folder catches up on the next mirror), so no read-only wrapper. Not run here: macOS, Docker real-container, 4h soak, real-Mac checks of P842. Parts 1 to 17 are Done.

Late fixes: `91da13003` a restarted daemon's stale-group kill now reaches forked members when the leader pid is gone (Pdeathsig kills only the direct child; flaky `TestStopAll/tags`); `6d7631e18` journal appends take their lock first come first served (a hook queued behind a writer stuck on a full disk landed after the exit record, shim got 410).

### P844 Result

Done. Cause: a normal script's PTY started only from the terminal view's mount (useTerminalMount isFirstOpen), so a restored or ADE-started script waited until its Automations tab showed. Fix: the Automations seam's openTerminalTab starts the session in the terminals store (`startLaunchSession`) when the tab has a launch; restore dialogs show a failed start as a row error; RunScriptDialog, runScript and Continue in terminal await it. Dropped RestoreLaunchTTL and its flow test. Tests: termflow TestRunsRestore (backend half, unchanged), UI automations-restore and session-restore updated (start without a tab click, one open per token, failed start row error). Commits: c50111772, 0805da1d8, 0fe00e8dd.

### P845 Result

Plan `plans/P845.md`. Commits `757256745`, `4182ac8c0`, `1617d4097`, `528956858`, `d99976516`.

- Picker swatches (SwatchPicker, menu colour marks) paint the rest band (`bg-hue-<h>-band`, border token frame), the colour tabs and rows wear; no colour is the slash in both. Status pickers unchanged (status shows as ink).
- Review window tab strip takes the task band through a `railColorFor` override; hue derived once in `useReviewContext` for header and tabs. Main window tabs keep the repo colour.
- Title bar inset 78px to 82px (`--kira-titlebar-inset-left`), all windows. Owner asked for only a little extra space, so +4px. The exact value is a judgement, not measured on a Mac (no macOS here).
- Tests: `color-rails` swatch test (swatch band, border, checked state, nav row hue, menu swatch and none slash), `ade-v2-review` task-band tab test, inset asserts in `window-chrome` and `ade-v2-review`; `api-ui-consistency` none mark updated. Targeted UI run green (`selection-colour` approvals checkbox failed once under machine load, green on rerun).
- Visual: re-recorded 20 baselines in ade-repos, ade-task-files, ade-task-tint, colour-band, studio connection-dialog, console, data-view, proof-window, schema-dialog, workbench. Diffs were confined to the title bar strip and the repos page swatches; all other shots unchanged; full `visual` run green.
- Deviation: color-rails swatch test uses the fixture repo and selected-row hover-or-rest band check (the selected nav row wears the hover band).
- Checks: lint, typecheck, lint:dup, lint:cycles, lint:deps, lint:skips at or under baseline.

### P846 Result

Done. Task list tooltips rebuilt on `TooltipDetails` (title, rows, hint): default tooltip no longer lays label and tip side by side; one `AdeProgressTip` with a row per step (`tipRows` replace `barTip`, `workflowTip` and `BranchProgress.tip`); branch tip regrouped (status, Owner, Base, Worktree, Step, Merged into, Deployed to, origin); attention tip with kind, wait and action; sessions, tag, action, orchestrator, parent and automation tips as title plus hint. New `AdeAttachTip` (attach icon and checked-out chip share it). Copy: 55 values rewritten, 15 keys added, 12 removed (dead span tip, `taskStatus.tooltip`, progress tip lines, step kind labels, `branchRow.review.tooltip`, `branchTip.progress.label`). `TooltipDetails` gained `data-slot`, row `parts`, `hintParts`, a `title` slot and `max-w-80`; the default tooltip variant aligns a `kbd` to the title line.

Tests: new UI spec `ade-v2-row-tips.spec.ts` (6 tests); `ade-v2-progress.spec.ts` rewritten for `tipRows` (plus skipped step and branch note cases); literals updated in `ade-v2-pair-check`, `ade-v2-panel`, `ade-v2-review-open`, `ade-v2-review-uncommitted`, `ade-v2-task-row` and `ade-v2-board-parity`. No flow test: presentation only, no IPC change. Visual baselines re-record from CI image: `plan-branch-tip.png`, `plan-branch-plain-tip.png` (`visual/ade-plan-branches.spec.ts`), `ade-branch-tip.png` (`visual/colour-band.spec.ts`).

Checks: biome, typecheck, `lint:rules` (catalog C1-C11 with `--unused`, copy, conventions, ui primitives, ade colours), `lint:dup`, `lint:cycles`, `lint:deps`, `lint:skips`, `lint:dead` within baseline.

Deviations: `baseMarker.startsFromOtherTask` and `startsFromOwner` keep their text (the mockup parity spec binds them); the plan table listed them. C3/C4 reworded `taskAction.runScript` ("Runs the command {command}"), `branchTag.merged` ("Already merged into main") and `progress.tip.todo` ("Not started yet"); the run fact reuses `common.withDetail.label` (`api (Running)`), so `progress.tip.run.label` is not added. Waiting since shows `formatDateTime` after the relative time, not `formatClockTime` (milliseconds). `reviewChoice.working` keeps its `\n`-joined hint part. `ade-step-percent` is hidden below the 512 px card width the board never exceeds, so the spec hovers only the segments (same `AdeProgressTip`). The uncommitted-only review tip no longer names the base, so `ade-v2-review-open` and `ade-v2-review-uncommitted` assert the base chip only for tips with commits. Commits 2 and 3 carry code only; all `en.json` edits land in commit 4.

### P847 Result

Done. Commits (base `b07cc5156`): `d76126448` loginshell user env, `ba5397e35` desktop git env, `29b1bc1f2` runner env, `b981982b2` host profile, docs commit follows.

Cause: git children started from the process environment (`gitclient/runner.go` `os.Environ()`, runner `gitChildEnv`/`packEnv`); a GUI-launched Kira and a `docker exec` daemon lack the login shell `PATH`, so hooks calling node/bun/go failed. Host `/etc/profile` also dropped `/opt/kira/bin`.

Fix: `loginshell.UserEnv` (login `PATH` first, named toolchain variables only, `SHELL`), used by `gitclient` writes (reads use it once resolved), exec CLIs and unclassified commands, runner git, pack services and sessions without Env; `/etc/profile.d/kira.sh` in host images; `env` in the host check. Sandboxed tasks keep hooks off and the exec result now says so. Deviation: `loginshell.ProbeEnv` stays (agentcfg, agentport, opencode still call it); only `execcmd.ProbeEnv` is gone, and `ProbeEnv` now runs through `procgroup`.

Tests: `TestUserEnvMerge`, `TestUserEnvProbe`, `TestGitExecHookLoginPath`, `TestGitExecSandboxedTask`, `TestGitExecUserEnv` pass; UI `ops-git-hook.spec.ts` passes. `TestCompleteLoginPath` compiles; not run (no docker daemon here). Files: `internal/loginshell`, `.golangci.yml`, `execcmd/env.go`, `dbmcp/exec_tools.go`, `gitclient/runner.go`, `ade/gitintercept.go`, `appwire/{appwire,wire,dbmodule}.go`, `flowharness/harness.go`, `internal/runner/daemon/*`, `runnertest`, `dockerhost`, docs.

### P848 Result

Plan `plans/P848.md`. Commits `6e4c61eae` gutter pin, `30c0bd960` layer guard, docs commit after.

- Cause: the slickgrid 6 port (v0.3.29) replaced v5's single sticky gutter canvas with a per-row `position: sticky` gutter cell. Each mounted row and its gutter became compositor layers (Chromium, spike grid: 137 canvas layers at rest after a vertical scroll), so a fast scroll mounted dozens of layers per frame and rows showed blank until the commit landed.
- Fix: gutter `absolute`, pinned by `--kira-gutter-x` from `KiraSlickGrid.pinGutter` (`useDebounceFn` with new `TIMING.gutterUnstick` 150 ms); per-row sticky only during a horizontal-dominant scroll (`kira-gutter-sticky`). Root class `kira-sticky-gutter` renamed `kira-pinned-gutter`. Canvas layers after vertical scroll: 0 (was 137).
- Tests: WebKit `slick-grid.spec.ts` P848 test (viewport covered within 10 frames for 600 and 2000 px steps, sticky phase and rest state of the gutter), `--repeat-each=5` green; whole file 24 passed (P195 flaked once under machine load, green on rerun). Chromium `ui-heap` `slick-grid-layers.spec.ts` (LayerTree guard), 5 repeats green; verified red (137) against the pre-fix build. `console`, `console-large-result`, `cell-editor` 14 passed. `visual` studio dir 28 passed, no baseline changes.
- Deviations: T1 uses the 1000 x 61 spike grid, not `big_rows` (no horizontal overflow, so the sticky gutter never composited there); the spike fixture moved to `tests/ui/studio/support/spikeGrid.ts`, shared by both specs, so no `lint:dup` helper needed. `useDebounceFn` has no `cancel` in this VueUse version: a timer pending at `destroy` finds `_container` nulled. First scroll call also enters the sticky phase (a restored scroll position shows sticky for 150 ms). Delay constant in `TIMING` (check U46).
- Shared files touched: `gridHostShared.ts` (comments), `slickTheme.css`, `playwright.config.ts` (`ui.testIgnore`, `ui-heap.testMatch`), `packages/workbench/src/behaviour/timing.ts` (one key).
- Checks: typecheck:web, typecheck:tests, biome, lint:rules (conventions, UI primitives, class conflicts), lint:dup, lint:cycles, lint:dead within baseline.
- Owner check, not runnable here: real-Mac fast vertical fling on a 10 000-row page, at scrollLeft 0 and scrolled right, shows no blank rows (WKWebView cannot be measured in the sandbox).
### P849 Result

Plan `plans/P849.md`. Commits (base `dc87d9e45`): `74aac4186` runner stop all, `5aed9aa58` space listing and stop all, `dfacb4280` dup-family renames, `e3f7a8f9d` workbench quit choice and prompt, docs commit after.

Quit with live work asks: Stop all (ends every agent, run and script, runner-held work included, closes the daemons; Docker containers keep running), Keep running (detach, as before; shown only when some work can stay), Cancel. A second line says part of the work cannot keep running, only then. Stop all is also in the App menu and the command palette; `WorkService.AskStopAll{host}` is the per-host entry for Part 16. Runner: tags on `Spawn` and `List` (with pid and start), `StopAll`/`StoppedAll` (ids 100, 101), `kira-runner list|stop`. Desktop: `livework` merges runner listings and local work by (kind, owner); the quit gate reads memory only. Stop mode ends runs as interrupted by the quit (resumable), not failed. Crash or force quit unchanged. No remember setting, no checkbox.

- Tests: `runnertest.TestStopAll`; flows `adeflow.TestQuitStopAll`, `TestQuitStopAllRun`, `TestStopAllWork`, `appflow.TestQuitConfirm`; UI `quitConfirm.ts` (7), `stopWork.ts` and `stop-work.spec.ts` (5), `consistency.spec.ts` palette tests updated. Looped `go test -race -count=3 ./internal/runner/...` green on the rerun; the first loop failed `TestChaosLink/partition` once (hook 410 under load), green alone x15 and on rerun.
- Checks: build, vet (linux server, darwin purego), `lint:go`, `lint:dup`, `lint:dead:go`, `lint:cycles`, `lint:skips`, `lint:deps`, `lint` (catalog, copy), typecheck web and tests, biome, knip, Playwright specs above: green.
- Deviations: `runningWork.body` is two keys (`single`, `multiple`), because check-copy U71 rejects a `count` param that is no placeholder. `agents.label` and the none text moved to `common.runningWork.*` (C3 and U182 forbid cross-module reuse and duplicates); their old keys in `space.statusBar` and `git.toolbar` are gone. `joinList` uses a module-level `Intl.ListFormat` (dup family `format`). The palette now always lists Stop all, so the two `consistency.spec.ts` palette tests changed.
- Not run here: a real quit on macOS and Windows, a Docker host.
- Chapter review: rounds R6 (15 findings) and R7 (5 findings) over the chapter diff, all fixed in follow-up commits; no finding survives.

## P842 owner decisions

Kira runner and Docker hosts (owner decisions 2026-12-08: small runner; the runner also holds agent processes on the desktop so Kira can restart and hot-update without stopping agents; a task can run in a local Docker container as a feature; remote SSH servers are out of scope this chapter but the design must fit them). Spike and options: `plans/remote-agent-spike.md` (architecture B). Scope: (1) a small static Go daemon `kira-runner` (Linux amd64/arm64 and macOS) that owns agent processes (interactive PTY and headless pipes), survives Kira restarts, lets Kira reattach, buffers hook events and replays them in order, and runs git and file operations on request; local mode over a `0600` unix socket on the desktop (hot update, desktop agents). (2) Docker host: a task can choose a Docker host, a local container Kira starts from an image with the runner, the agent CLI and git; Kira talks to the runner with `docker exec -i <container> kira-runner --stdio`, the same framed stdio protocol an SSH host would use (`ssh host kira-runner --stdio`), so the primitives are the remote primitives. Images (owner question 2026-12-08, defaults): Kira ships a minimal example Dockerfile (git, a shell, the agent CLI, certificates, non-root user) that users extend with their own dev tools and toolchains with `FROM`; Kira does not build their toolchain. Any image that has git works: Kira copies the runner binary into the container at start (`docker cp`), so the runner is never baked into an image and a runner update never needs an image rebuild. No credentials, tokens or login state in an image or its build args; the agent signs in inside the running container, whose state lives in a named volume so it survives container recreation. Default base image `kira-dev` (owner 2026-12-08): Kira ships its Dockerfile (pinned versions) and builds it locally on first use, no registry to host; it covers the common dev tools: git, a shell, certificates, curl, jq, ripgrep, make and build-essential, Node LTS with npm, bun, Go, Python 3 with pip and uv, plus the agent CLI. The plan fixes the list and the versions and checks every package's licence. Workflow-specific additions stack as layers on top, in this order: `kira-dev`, then the host's setup script, then an optional per-repo setup file committed in the repo (plan decides its path and whether it ships this chapter), each layer cached by hash, so changing one rebuilds only from that layer up. A host may also pick another base image instead of `kira-dev`. Plain image plus setup script is the simplest path and is supported: the host record takes a base image (for example `ubuntu`) and an optional setup script (`apt-get install -y ...`); Kira builds one cached image from them with `docker build` (generated `FROM <image>` plus `RUN <script>`, tagged by hash of both) and rebuilds only when either changes, so the script never reruns per container start. No setup script is stored with credentials. The plan names the volume layout (worktrees, task folder, agent config) and the image-selection field in the host record. Transport sits behind one interface (unix socket, container exec; SSH later); session, replay, routed-op, task-folder and git code is shared and transport-agnostic. Versioned protocol; a newer desktop installs side by side and never replaces a runner running agents; runner bootstrap for containers copies the matching binary in. Fail-closed rules from the spike (MCP, approvals, `finish_step`; no silent proceed for hooks lost while unreachable). Out of scope: SSH transport, `ssh -R` forwards, server bootstrap and upload, SSH agent forwarding, OpenCode, a sandbox beyond permission flags. For SSH the plan keeps only the seams (transport interface, protocol, host record shape) and records what a later chapter adds. Per-task host (default Local): worktree, task folder and agent live in the host, no virtual FS. The task folder goes through the existing `taskfiles/store.Store` interface (Stat, Read, List, WriteAtomic with version check, Remove, Rename) with a runner-backed `Store` beside `Local`; the agent edits the same files directly; Kira sees agent edits through runner file-watch events (polling fallback); offline gives a cached read-only view and refused writes. Plan decides whether the agent may write the folder directly or only through task tools. Credentialed ops: DB and other exec tools run on the desktop through the MCP Kira exposes into the host, so connection secrets never enter the host and the tools fail closed while the desktop is away. Git push, pull and fetch for a host task are Kira-mediated: git's own pack protocol, never patches; the runner exposes `git-upload-pack` and `git-receive-pack` as framed streams, the desktop keeps a bare mirror per host task, `git fetch` moves only missing objects, then the desktop pushes with its own credentials, so no token or key enters the host and Kira never reads one; offline means the push waits and the UI shows it blocked; `git bundle` stays a fallback. Seeding: creating a host task has the desktop push the base branch and its history into a repo in the host (full history, `--depth` per-host option), then the runner creates the worktree; seeding runs as the named, visible `kira-git` step of the first run. Local commits, branches and diffs run in the host with no credentials. Agent login: none; the user signs the agent CLI in inside the host by hand; Kira adds no sign-in step, probe or launch block and never handles the credential. Transparency (no hidden magic): on a host task the agent's prompt states which ops run in the host and which route through the desktop; routed ops are explicit commands on the agent's PATH (`kira-git push`, `kira-git pull`, `kira-git status`, thin aliases the runner installs; plain `git` stays host-local), each printing its steps (mirror fetch, objects sent, remote push result, or `desktop offline, queued`) and exiting non-zero on failure; the same rule holds for DB and exec tools and approvals: named, documented in the prompt, visible output, never silent. UI (defaults): each task shows a location badge (Local, or the Docker host name) next to its status; a host has a state (connected, reconnecting, offline) in the title bar and on every row of that host; while offline the terminal stays readable with buffered output, routed ops show as blocked with the reason, and on reconnect state replays; hosts are added and removed in settings (kind Docker, image, runner version); the launch dialog picks the host (default Local); git and file panes for a host task show a read-only notice until the runner file and git seams land. Tests (owner: stability proven by tests with injected faults): a fault-injection harness in the Go flow suite with seeded, reproducible chaos (faults on the runner link: drop, delay, half-close, truncation, reorder, partition; kill -9 of runner, agent child and desktop client mid-stream; torn and partial writes and full disk on the event journal; slow consumer and backpressure; clock jumps; protocol version mismatch; duplicate and concurrent attach; leak checks for goroutines, descriptors and processes), Go fuzzing of the frame codec, a model-based test of session and replay state against a reference model, a soak run, real-container tests for the Docker host (same real-container harness as the adapters; the sandbox has no Docker, so they run in CI and on a Docker host), plus the repo's split-at-IPC rule for the desktop surface (flow test and UI spec on the same scenario). Build order: runner core over the local socket with the fault suite, then Docker host and the routed git ops, then Kira-side integration and UI. Plan decides the Part split and the library choices (name the licence of any fault-injection library, e.g. toxiproxy). Plan `plans/P842.md`.
