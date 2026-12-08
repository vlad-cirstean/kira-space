# v0.3.31

Chapter v0.3.31, branch `chapter/v0.3.31`, tag `v0.3.31`. First phase `P838` (highest phase: `P837`,
chapter v0.3.30 close). Starts from `main` at v0.3.30 (`f4a76a6f0`).

Owner request 2026-12-08: codebase-wide quality checks. Add the checks in one phase, run them, then fix
what they find in follow-up phases (split by finding group; rows added after the P838 findings, numbering
stays in table order). Phases run in table order unless the owner batches them.

| # | Phase | Status |
|---|-------|--------|
| P838 Part 1: check suite core, TODO/skip guard, Go dead code, vulnerability audits | Shared lower-only baseline core (moved out of `scripts/dedup/ratchet.ts`), TODO/FIXME and test-skip guard (`lint:skips`), whole-program Go `deadcode` (`lint:dead:go`), Go and JS vulnerability audits (`audit:go` via `govulncheck`, `audit:js` via `bun audit`); each runs on the whole tree with a baseline, wired per plan (network checks in PR CI and on demand). Findings go to `plans/P838-findings.md`. No fixes beyond what a check needs to run. Net about 650 code lines, about 1,100 with JSON baselines. Plan `plans/P838.md`. | Done |
| P838 Part 2: licence check (Go and JS) | `lint:licenses`: `go-licenses` for Go and a lockfile reader with `spdx-expression-parse` for JS, against the fully-open-source rule, plus a reviewed `direct` list (a new direct dependency forces a review). Owner decision 2026-12-08: for every copyleft or restricted dependency the check flags (MPL-2.0, EPL, GPL, LGPL, OFL, CC-BY: today `go-sql-driver/mysql`, `golang-lru/v2`, `lightningcss`, `elkjs`, the `mariadb` driver, fonts and data), the findings evaluate permissive alternatives (MIT, Apache-2.0, BSD, ISC) of similar capability and popularity: capability gaps, download or star counts, maintenance, migration size and risk, and whether the dependency is build-time only or shipped. Replacement phases follow the findings. About 580 lines. Plan `plans/P838.md` Part 2. | Done |
| P838 Part 3: dependency boundaries and TS import cycles | `lint:deps` and `lint:cycles` with dependency-cruiser (all 11 `biome.json` import-boundary overrides ported, since some are dead; fixes the one real violation `GrpcRequestView.vue:46`), Go depguard rules in `.golangci.yml`; completes the findings file with ranked fix groups and owner-decision items. About 820 lines. Plan `plans/P838.md` Part 3. | Done |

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

Deviations: Biome held 12 `noRestrictedImports` overrides, not 11. The seam rule also allows
`packages/workbench/src/bridge/` and `repo/git/graphStream.ts` (plan listed neither). The DB-driver
rule covers every package but `db-fixtures` (a probe showed `packages/*/src` skipped `packages/shared`).
The `useSeenSaved` fix landed; no boundary violation remains. Commit order: cycle baseline and depguard
landed before the boundaries commit (its first attempt failed the 100-column comment check).
| P839 | Dependency security fixes (P838 findings groups 1-3): Go toolchain 1.27.3 to 1.27.4 for GO-2026-6859 (`go.mod` in root and `apps/kira-space/tests/claude`, `install-golang` scripts, CI pins); in-range JS upgrades (`bun audit fix`, 14 advisories in 6 packages incl. critical `cross-spawn`); audit threshold: PR CI fails on high and critical, reports moderate and low (`scripts/checks/jsaudit.ts`). Net about 75, risk low. Plan `plans/P839.md`. | Not started |
| P840 | Remove the 37 dead Go functions `lint:dead:go` reports (group 4; all of `internal/workerproc`, `internal/layeringtest.Run`, 25 files), lower the baseline to 0 keys it can reach. Net about -250, risk low. Plan `plans/P840.md`. | Not started |
| P841 | Replace `hashicorp/golang-lru/v2` (MPL-2.0) with `jellydator/ttlcache/v3` (MIT) (group 5; 6 files, 16 constructors; the plan checks eviction semantics and the in-repo `internal/bytelru` fallback). Net about 70, risk low. Plan `plans/P841.md`. | Not started |
| P842 | Replace the `mariadb` devDependency (LGPL-2.1) with `mysql2` (MIT) in `packages/db-fixtures/support/mariadb.ts` (group 6). Needs a real MariaDB run of the e2e-real spec (Docker unavailable in this sandbox: run in PR CI `go-containers`/e2e jobs, state it in the Result). Net about 20, risk low. Plan `plans/P842.md`. | Not started |
| P843 | `NOTICES.md` sections for go-sql-driver/mysql (MPL-2.0 notice and source offer), elkjs (EPL-2.0 branch), OFL-1.1 fonts; fix doc drift `docs/architecture/git.md:127` (gitprepare imports `loginshell`, `procgroup`, `termtext`) (groups 7 and 12). Docs only, about 60 lines. Plan `plans/P843.md`. | Not started |
| P844 | Break the 4 small TS import cycles (group 8): api-core `http/dynamic/catalog` and `generators`, `escape`, `substitute`, `transforms`; ade `adeReposUi` and `adeView`; studio `project/stat…`; lower the cycle baseline. Net about 60, risk low. Plan `plans/P844.md`. | Not started |
| P845 | Blocked JS advisories (group 9): `dompurify` override for the renderer (1 high via monaco-editor); decide nth-check, svgo, glob, minimatch (dev-only paths via seti-icons and archiver-utils): override or accept in baseline with a named reason. Net about 10, risk medium (renderer sanitiser version). Plan `plans/P845.md`. | Not started |
| P846 | Break the 17 app tab/workspace state cycles (group 10): `state/{tabs,workspace,coderepos,repoTabs,terminalTabs,tabKinds}`, `repo/git/*`, `repo/state/repoLinks`, `studio/state/tabKinds`; lower the cycle baseline. Net about 300 across 15 files, risk medium to high; splits into Part rows if the plan exceeds 600 changed lines. UI specs cover it (run once at phase end). Plan `plans/P846.md`. | Not started |
