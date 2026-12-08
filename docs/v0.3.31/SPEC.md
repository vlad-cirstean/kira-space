# v0.3.31

Chapter v0.3.31, branch `chapter/v0.3.31`, tag `v0.3.31`. First phase `P838` (highest phase: `P837`,
chapter v0.3.30 close). Starts from `main` at v0.3.30 (`f4a76a6f0`).

Owner request 2026-12-08: codebase-wide quality checks. Add the checks in one phase, run them, then fix
what they find in follow-up phases (split by finding group; rows added after the P838 findings, numbering
stays in table order). Phases run in table order unless the owner batches them.

| # | Phase | Status |
|---|-------|--------|
| P838 Part 1: check suite core, TODO/skip guard, Go dead code, vulnerability audits | Shared lower-only baseline core (moved out of `scripts/dedup/ratchet.ts`), TODO/FIXME and test-skip guard (`lint:skips`), whole-program Go `deadcode` (`lint:dead:go`), Go and JS vulnerability audits (`audit:go` via `govulncheck`, `audit:js` via `bun audit`); each runs on the whole tree with a baseline, wired per plan (network checks in PR CI and on demand). Findings go to `plans/P838-findings.md`. No fixes beyond what a check needs to run. Net about 650 code lines, about 1,100 with JSON baselines. Plan `plans/P838.md`. | Not started |
| P838 Part 2: licence check (Go and JS) | `lint:licenses`: `go-licenses` for Go and a lockfile reader with `spdx-expression-parse` for JS, against the fully-open-source rule, plus a reviewed `direct` list (a new direct dependency forces a review). Owner decision 2026-12-08: for every copyleft or restricted dependency the check flags (MPL-2.0, EPL, GPL, LGPL, OFL, CC-BY: today `go-sql-driver/mysql`, `golang-lru/v2`, `lightningcss`, `elkjs`, the `mariadb` driver, fonts and data), the findings evaluate permissive alternatives (MIT, Apache-2.0, BSD, ISC) of similar capability and popularity: capability gaps, download or star counts, maintenance, migration size and risk, and whether the dependency is build-time only or shipped. Replacement phases follow the findings. About 580 lines. Plan `plans/P838.md` Part 2. | Not started |
| P838 Part 3: dependency boundaries and TS import cycles | `lint:deps` and `lint:cycles` with dependency-cruiser (all 11 `biome.json` import-boundary overrides ported, since some are dead; fixes the one real violation `GrpcRequestView.vue:46`), Go depguard rules in `.golangci.yml`; completes the findings file with ranked fix groups and owner-decision items. About 820 lines. Plan `plans/P838.md` Part 3. | Not started |
