# P838 findings

Template from the P838 plan. P838's implementer fills it, Part by Part. "Plan" columns hold the
plan's 2026-12-08 measurement; "Real" holds the implementer's run at the commit named. Fix phases
are planned from this file; rows get added to `SPEC.md` after Part 3.

Base commit of the measurement: `<sha>` (fill per Part).

## Counts per check

| Check | Script | Tool and version | Scope | Plan | Real | Baseline keys |
|---|---|---|---|---|---|---|
| Go vulnerabilities | `audit:go` | govulncheck v1.10.0 | root linux, root darwin-purego, `apps/kira-space/tests/claude` | 1 called OSV (2 keys) | | |
| JS vulnerabilities | `audit:js` | bun audit (bun 1.4.4) | `bun.lock`, all workspaces | 24 advisories, 11 packages | | |
| Licences, Go | `lint:licenses` | go-licenses v2.0.1 | both modules, test deps, linux + darwin | 179 libraries, 2 MPL-2.0, 9 Unknown (1 module) | | |
| Licences, JS | `lint:licenses` | own reader + spdx-expression-parse 4.0.0 | every installed package | 1101 read, 8 review or unknown, 181 lock entries not installed | | |
| Licences, direct review | `lint:licenses` | policy `direct` list | 89 JS + 73 Go direct deps | 162 seeded `baseline` | | |
| Boundaries, TS | `lint:deps` | dependency-cruiser 18.9.0 | frontend src + mobile, packages, site | 1 | | |
| Boundaries, Go | `lint:go` (depguard) | golangci-lint v2.15.0 | root module, non-test | 0 | | n/a |
| Import cycles, TS | `lint:cycles` | dependency-cruiser 18.9.0 | + tests, scripts | 49 distinct, 68 modules | | |
| Dead code, TS | `lint:dead` | knip 6.50.0 | knip workspaces | 0 | | n/a |
| Dead code, Go unused | `lint:go` | golangci `unused` | root module | 0 | | n/a |
| Dead code, Go whole-program | `lint:dead:go` | deadcode (x/tools v0.53.0) `-test` | linux and darwin-purego intersection | 37 (729 without `-test`, info) | | |
| TODO/FIXME | `lint:skips` | own script | tracked code files | 0 (3 allow-listed) | | |
| Test skips, hard-fail forms | `lint:skips` | own script | TS and Go | 0 | | n/a |
| Test skips, runtime TS | `lint:skips` | own script | TS | 18 in 10 files | | |
| Test skips, Go | `lint:skips` | own script | Go | 88 in 61 files | | |

Run times here (cold / warm): fill per script.

## Proof runs

One row per deliberate violation (plan "Test strategy"). Probe never committed.

| Check | Probe | Decisive failing line | Clean rerun |
|---|---|---|---|
| | | | |

## Ranked fix groups

Order: value over cost, low risk first. Size in changed lines, risk low/medium/high. Each group
becomes one fix phase row (or Part) unless the owner merges or drops it.

| Rank | Group | Check | Items | Size | Risk | Notes |
|---|---|---|---|---|---|---|
| 1 | Go toolchain 1.27.3 -> 1.27.4 | audit:go | GO-2026-6859 (net/http, reached from `internal/fileservice.Read`) | | low | `go.mod` go line, `scripts/install-golangci-lint.sh` GOVERSION, install pins, CI cache keys |
| 2 | In-range JS upgrades | audit:js | 14 advisories, 6 packages (`bun audit fix`) | | low | lockfile only; rerun UI suites in PR CI |
| 3 | Cross-view import | lint:deps | `views/grpcrequest/GrpcRequestView.vue` -> `views/httprequest/useSeenSaved.ts` | | low | move to `views/shared/` |
| 4 | Go dead functions | lint:dead:go | 37 | | low | confirm each on macOS (cgo files unanalysed) before deleting |
| 5 | Small TS cycles | lint:cycles | api-core 2, ade 1, studio tree 1 | | low | |
| 6 | App tab/workspace state cycles | lint:cycles | 17 | | medium | `state/tabs`, `workspace`, `coderepos`, `repoTabs`, `tabKinds`, `repo/git/*` |
| 7 | Blocked JS advisories | audit:js | 10 (dompurify via monaco-editor, glob/minimatch via archiver-utils, svgo/nth-check via seti-icons) | | medium | needs owner call (see below) |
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

- govulncheck imported-only and required-only findings per target.
- deadcode without `-test`: 729 functions, by package.
- `bun.lock` entries not installed on Linux: 169 platform binaries, 12 optional or peer packages.
