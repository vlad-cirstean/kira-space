# P838 findings

Template from the P838 plan. P838's implementer fills it, Part by Part. "Plan" columns hold the
plan's 2026-12-08 measurement; "Real" holds the implementer's run at the commit named. Fix phases
are planned from this file; rows get added to `SPEC.md` after Part 3.

Base commit of the measurement: Part 1 `e9db27f1f` (measured 2026-12-08, checks at `3e669c094`).
Parts 2 and 3: fill when they land.

## Counts per check

| Check | Script | Tool and version | Scope | Plan | Real | Baseline keys |
|---|---|---|---|---|---|---|
| Go vulnerabilities | `audit:go` | govulncheck v1.10.0 | root linux, root darwin-purego, `apps/kira-space/tests/claude` | 1 called OSV (2 keys) | 1 called OSV `GO-2026-6859` (stdlib, fixed go1.27.4): root-linux 1, root-darwin 1, nested 0 | 2 |
| JS vulnerabilities | `audit:js` | bun audit (bun 1.4.4) | `bun.lock`, all workspaces | 24 advisories, 11 packages | 24 advisories, 11 packages (1 critical, 10 high, 10 moderate, 3 low); `--production` 12 in 6 packages | 24 |
| Licences, Go | `lint:licenses` | go-licenses v2.0.1 | both modules, test deps, linux + darwin | 179 libraries, 2 MPL-2.0, 9 Unknown (1 module) | | |
| Licences, JS | `lint:licenses` | own reader + spdx-expression-parse 4.0.0 | every installed package | 1101 read, 8 review or unknown, 181 lock entries not installed | | |
| Licences, direct review | `lint:licenses` | policy `direct` list | 89 JS + 73 Go direct deps | 162 seeded `baseline` | | |
| Boundaries, TS | `lint:deps` | dependency-cruiser 18.9.0 | frontend src + mobile, packages, site | 1 | | |
| Boundaries, Go | `lint:go` (depguard) | golangci-lint v2.15.0 | root module, non-test | 0 | | n/a |
| Import cycles, TS | `lint:cycles` | dependency-cruiser 18.9.0 | + tests, scripts | 49 distinct, 68 modules | | |
| Dead code, TS | `lint:dead` | knip 6.50.0 | knip workspaces | 0 | | n/a |
| Dead code, Go unused | `lint:go` | golangci `unused` | root module | 0 | | n/a |
| Dead code, Go whole-program | `lint:dead:go` | deadcode (x/tools v0.53.0) `-test` | linux and darwin-purego intersection | 37 (729 without `-test`, info) | 37 (linux 43, darwin-purego 37; nested module 0; 729 without `-test`) | 37 |
| TODO/FIXME | `lint:skips` | own script | tracked code files | 0 (3 allow-listed) | 0 (9 matching lines, all in 4 allow-listed files: `docsRules.ts`, `docsRules.spec.ts`, own `skips.ts`, `skips.spec.ts`) | 0 |
| Test skips, hard-fail forms | `lint:skips` | own script | TS and Go | 0 | 0 | n/a |
| Test skips, runtime TS | `lint:skips` | own script | TS | 18 in 10 files | 29 in 9 files (plan under-counted `tests/perf/heap-ram.spec.ts`: 21, not 9, since it also uses `filesTest.skip` and `studioTest.skip`) | 9 (one per file) |
| Test skips, Go | `lint:skips` | own script | Go | 88 in 61 files | 87 in 61 files (plan's 88 included one commented-out `t.Skip` in `mysqlfamily_test.go:278`) | 61 |

Run times here (Part 1; the Go tools reuse the build cache of earlier runs): `lint:skips` 0.4 s, `audit:js` 0.2 s, `lint:dead:go` 49-51 s (3 sequential passes: root linux, root darwin, nested), `audit:go` 66 s (same 3 passes, network). `lint:dup` 4.6-5.9 s, unchanged.

## Proof runs

One row per deliberate violation (plan "Test strategy"). Probe never committed.

| Check | Probe | Decisive failing line | Clean rerun |
|---|---|---|---|
| `lint:skips` | `test.only('zz', ...)` appended to `site/tests/docs.spec.ts` | `lint:skips: site/tests/docs.spec.ts:242: .only focuses a test`, exit 1 | `within baseline` |
| `lint:skips` | `// TODO zz` appended to the same file | `todo:site/tests/docs.spec.ts is 1, baseline 0` | `within baseline` |
| `lint:skips` | `t.Skip("x")` appended to `adapterhost/consolebudget_test.go` | `skip.go:apps/kira-space/internal/adapterhost/consolebudget_test.go is 1, baseline 0` | `within baseline` |
| `lint:skips` | `attached.fit.fit()` and `addon.fit()` lines | stay clean (rows in `skips.spec.ts`; real tree passes) | n/a |
| `lint:dead:go` | exported unreferenced `ZzProbeDead` in `internal/textloss/textloss.go` | `internal/textloss/textloss.go:ZzProbeDead is 1, baseline 0`; `--update` prints `refuse to raise a baseline value` | `within baseline (48.7s)` |
| `audit:js` | delete baseline key `GHSA-2p49-hgcm-8545:svgo` | `GHSA-2p49-hgcm-8545:svgo is 1, baseline 0`, exit 1; `--update` refuses | `within baseline` |
| `audit:go` | delete baseline key `root-darwin:GO-2026-6859:stdlib` | `root-darwin:GO-2026-6859:stdlib is 1, baseline 0` plus summary and `fixed in v1.27.4` | `within baseline (67.5s)` |

## Ranked fix groups

Order: value over cost, low risk first. Size in changed lines, risk low/medium/high. Each group
becomes one fix phase row (or Part) unless the owner merges or drops it.

| Rank | Group | Check | Items | Size | Risk | Notes |
|---|---|---|---|---|---|---|
| 1 | Go toolchain 1.27.3 -> 1.27.4 | audit:go | GO-2026-6859 (net/http, reached from `internal/fileservice.Read`) | about 10 lines: `go.mod` (root and `apps/kira-space/tests/claude`), `install-golangci-lint.sh` GOVERSION, then rebuild golangci-lint | low | `go.mod` go line, `scripts/install-golangci-lint.sh` GOVERSION, install pins, CI cache keys |
| 2 | In-range JS upgrades | audit:js | 14 advisories, 6 packages (`bun audit fix`; 218 ms dry run) | lockfile only, about 40 lines of `bun.lock` | low | lockfile only; rerun UI suites in PR CI |
| 3 | Cross-view import | lint:deps | `views/grpcrequest/GrpcRequestView.vue` -> `views/httprequest/useSeenSaved.ts` | | low | move to `views/shared/` |
| 4 | Go dead functions | lint:dead:go | 37 in 25 files; all of `internal/workerproc` (135 lines, 8 funcs) and `internal/layeringtest.Run` | about 250 lines deleted, measure at fix time | low | confirm each on macOS (cgo files unanalysed) before deleting |
| 5 | Small TS cycles | lint:cycles | api-core 2, ade 1, studio tree 1 | | low | |
| 6 | App tab/workspace state cycles | lint:cycles | 17 | | medium | `state/tabs`, `workspace`, `coderepos`, `repoTabs`, `tabKinds`, `repo/git/*` |
| 7 | Blocked JS advisories | audit:js | 10 (dompurify via monaco-editor, glob/minimatch via archiver-utils, svgo/nth-check via seti-icons) | needs owner call | medium | needs owner call (see below) |
| 8 | Doc drift | n/a | git.md:127 gitprepare "only the standard library" (imports loginshell, procgroup, termtext) | | low | docs only |

Fill size from a real look at each group; reorder if real numbers differ.

## Owner-decision items

1. shadcn-vue barrel cycles (28, 16 components): exempt the generated `components/ui/*/index.ts` <->
   component pattern in `.dependency-cruiser.json`, or move each `*Variants` export to its own file.
2. Copyleft and attribution licences: accept into `licensePolicy.json` `packages` with a note, or
   replace: Go `github.com/go-sql-driver/mysql`, `github.com/hashicorp/golang-lru/v2` (MPL-2.0, shipped
   in the binary); JS `lightningcss` (MPL-2.0, build tool), `elkjs` (EPL-2.0 OR GPL-3.0-or-later, via
   mermaid in the renderer), `mariadb` (LGPL-2.1-or-later, devDependency), fonts (OFL-1.1),
   `@vscode/codicons` (CC-BY-4.0), `khroma` (`MIT*`, guessed). Also: which need a `NOTICES.md`
   section (none of these has one today).
3. Direct-dependency product-tier audit: the 162 `direct` entries seeded `baseline` were never
   reviewed for community-edition or gated features. Audit now, or accept as baseline.
4. Blocked JS advisories: `overrides` in `package.json`, wait for upstream, or accept dev-only ones
   (`glob`, `minimatch`, `svgo`, `nth-check` are build or dev tooling; `dompurify` ships in the
   renderer through monaco-editor).
5. Advisory severity threshold for `audit:js` (today: all severities), and whether `audit:*` in PR CI
   blocks merge or reports only (a new advisory turns a PR red with no code change).
6. Result-dependent Go skips: `too fast to prove queue wait`, `endpoint did not store the public-read
   ACL`, `AddExistingBranch moved the branch`, `declined: reaching real AWS` (2). Keep, convert to
   failures, or delete the tests.
7. macOS coverage: add `audit:go` and `lint:dead:go` to the macOS `checks` job so `darwin && cgo`
   files are analysed (extra macOS runner minutes), or keep the known open item.

## Info (not ratcheted)

- govulncheck, per target (called / imported-only / required-only): root-linux 1/1/1, root-darwin 1/1/1, `apps/kira-space/tests/claude` 0/0/1. All the same OSV `GO-2026-6859`.
- deadcode without `-test` (linux): 729 functions. Top packages: `flowharness` 268, `adapters/testsupport` 135, `ipcfixture` 54, `flowharness/fakehost` 54, `flowharness/fakeaz` 41, `flowtest/fakeprovider` 36, `flowtest` 26, `workerproc` 8.
- `bun audit fix --dry-run`: 14 fixable in 6 packages, 10 blocked by a dependent's range (checked 1106 packages).
- Result-dependent Go skips, runtime TS skip owners: see `skip.ts:*` and `skip.go:*` keys in `scripts/checks/baselines/skips.json`.
- `bun.lock` entries not installed on Linux: 169 platform binaries, 12 optional or peer packages.
