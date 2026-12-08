# P838 findings

Template from the P838 plan. P838's implementer fills it, Part by Part. "Plan" columns hold the
plan's 2026-12-08 measurement; "Real" holds the implementer's run at the commit named. Fix phases
are planned from this file; rows get added to `SPEC.md` after Part 3.

Base commit of the measurement: Part 1 `e9db27f1f` (measured 2026-12-08, checks at `3e669c094`).
Part 2 (licences): measured 2026-12-08, check at `2b6f544b4`. Part 3 (boundaries, cycles): measured 2026-12-08, checks at `5ffcbb6f2`.

## Counts per check

| Check | Script | Tool and version | Scope | Plan | Real | Baseline keys |
|---|---|---|---|---|---|---|
| Go vulnerabilities | `audit:go` | govulncheck v1.10.0 | root linux, root darwin-purego, `apps/kira-space/tests/claude` | 1 called OSV (2 keys) | 1 called OSV `GO-2026-6859` (stdlib, fixed go1.27.4): root-linux 1, root-darwin 1, nested 0 | 2 |
| JS vulnerabilities | `audit:js` | bun audit (bun 1.4.4) | `bun.lock`, all workspaces | 24 advisories, 11 packages | 24 advisories, 11 packages (1 critical, 10 high, 10 moderate, 3 low); `--production` 12 in 6 packages | 24 |
| Licences, Go | `lint:licenses` | go-licenses v2.0.1 | both modules, test deps, linux + darwin | 179 libraries, 2 MPL-2.0, 9 Unknown (1 module) | root 182 library lines (linux 179, darwin-purego adds 3), nested module 155; 2 MPL-2.0 per module, 9 Unknown (`segmentio/asm`, MIT-0, overridden in `packages` with the LICENSE text verified) | 2 (`go-sql-driver/mysql`, `golang-lru/v2`) |
| Licences, JS | `lint:licenses` | own reader + spdx-expression-parse 4.0.0 | every installed package | 1101 read, 8 review or unknown, 181 lock entries not installed | 1130 read (reader sees bun's `.bun/` store), 159 lock entries not installed; 10 review-class packages after override (`khroma`: no `license` field, MIT file verified, overridden) | 10 |
| Licences, direct review | `lint:licenses` | policy `direct` list | 89 JS + 73 Go direct deps | 162 seeded `baseline` | 90 JS + 70 distinct Go modules (73 counting the nested module's 4 requires twice), all seeded `baseline`; `spdx-expression-parse` reviewed 2026-12-08 | 0 |
| Boundaries, TS | `lint:deps` | dependency-cruiser 18.9.0 | frontend src + mobile, packages, site | 1 | 1 (`GrpcRequestView.vue` -> `httprequest/useSeenSaved.ts`), fixed by moving the helper to `views/shared/request/`; 0 left. 22 rules (17 ported from the 12 Biome overrides, 4 new: DB driver, Node core, binding seams, unresolvable; plus `no-circular`) | 0 |
| Boundaries, Go | `lint:go` (depguard) | golangci-lint v2.15.0 | root module, non-test | 0 | 0 (2 rules: `db-drivers`, `gitprepare-no-app`; `!$test` on both) | n/a |
| Import cycles, TS | `lint:cycles` | dependency-cruiser 18.9.0 | + tests, scripts | 49 distinct, 68 modules | 49 distinct: 28 shadcn barrel cycles exempt by rule, 21 baselined (17 tab/workspace state, 2 api-core, 1 ade, 1 studio tree) | 21 |
| Dead code, TS | `lint:dead` | knip 6.50.0 | knip workspaces | 0 | | n/a |
| Dead code, Go unused | `lint:go` | golangci `unused` | root module | 0 | | n/a |
| Dead code, Go whole-program | `lint:dead:go` | deadcode (x/tools v0.53.0) `-test` | linux and darwin-purego intersection | 37 (729 without `-test`, info) | 37 (linux 43, darwin-purego 37; nested module 0; 729 without `-test`) | 37 |
| TODO/FIXME | `lint:skips` | own script | tracked code files | 0 (3 allow-listed) | 0 (9 matching lines, all in 4 allow-listed files: `docsRules.ts`, `docsRules.spec.ts`, own `skips.ts`, `skips.spec.ts`) | 0 |
| Test skips, hard-fail forms | `lint:skips` | own script | TS and Go | 0 | 0 | n/a |
| Test skips, runtime TS | `lint:skips` | own script | TS | 18 in 10 files | 29 in 9 files (plan under-counted `tests/perf/heap-ram.spec.ts`: 21, not 9, since it also uses `filesTest.skip` and `studioTest.skip`) | 9 (one per file) |
| Test skips, Go | `lint:skips` | own script | Go | 88 in 61 files | 87 in 61 files (plan's 88 included one commented-out `t.Skip` in `mysqlfamily_test.go:278`) | 61 |

Run times here (Part 1; the Go tools reuse the build cache of earlier runs): `lint:skips` 0.4 s, `audit:js` 0.2 s, `lint:dead:go` 49-51 s (3 sequential passes: root linux, root darwin, nested), `audit:go` 66 s (same 3 passes, network). `lint:dup` 4.6-5.9 s, unchanged.

Part 3 runtime: `lint:deps` 4.1 to 4.9 s warm (web, mobile, site cruises; in `lint:rules`, so pre-commit pays it on TS, Vue, Go or CSS staged), `lint:cycles` 6.0 s (adds the tests and scripts tsconfig). Plan's 5.5 s estimate holds. depguard adds no measurable time to `lint:go` (23 s warm, 0 issues). Plan deviations: Biome had 12 `noRestrictedImports` overrides, not 11 (two of them, `views/**` and the `httprequest|grpcrequest` pair, replaced each other's options: the dead ones); `bindings-through-seams` also allows `packages/workbench/src/bridge/` and `repo/git/graphStream.ts` (both import `/wails/runtime.js` as seams, the plan listed neither); `renderer-no-db-driver` covers every package but `db-fixtures` (plan said `packages/*/src`, which skipped `packages/shared`, found by the proof probe).

Part 2 runtime: `lint:licenses` 6.8 to 8.1 s warm (Go list and `go-licenses report` per module and OS pass, JS reader under 1 s). Baseline 12 keys: the 2 Go modules above plus 10 JS: `@fontsource-variable/inter`, `@fontsource/jetbrains-mono`, `@img/sharp-libvips-linux-x64`, `@vscode/codicons`, `elkjs`, `lightningcss`, `lightningcss-linux-x64-gnu`, `lightningcss-linux-x64-musl`, `mariadb`, `spdx-exceptions`. Differences from the plan's cross-check: three platform packages the reader sees that `license-checker` did not (`sharp-libvips` LGPL-3.0-or-later, 2 `lightningcss-*` binaries), and `spdx-exceptions` (CC-BY-3.0), which the new `spdx-expression-parse@4.0.0` pulls in (`spdx-expression-parse@5.0.0` has the same dependency). `dompurify` (MPL-2.0 OR Apache-2.0) passes via `OR`.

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

Part 2 proof runs (licences), probes never committed:

| Probe | Decisive failing line | Clean rerun |
|---|---|---|
| `node_modules/zz-probe/package.json` with `"license": "BUSL-1.1"` | `lint:licenses: js:zz-probe@1.0.0:deny is 1, baseline 0`, `licence "BUSL-1.1"`, exit 1; `--update` prints `refuse to raise a baseline value` | `within baseline (6.8s)` |
| same probe, no `license` field | `js:zz-probe@1.0.0:unknown is 1, baseline 0`, `licence "(none)"` | same |
| same probe, `MIT AND GPL-3.0-only` / `MIT OR GPL-3.0-only` | `AND`: `...:review is 1, baseline 0`; `OR`: passes | same |
| `zz-new-dep` added to root `package.json` devDependencies | `js:zz-new-dep@*:direct-unreviewed is 1, baseline 0` | same after revert |
| delete `direct.go` entry `github.com/AfterShip/clickhouse-sql-parser` | `go:github.com/AfterShip/clickhouse-sql-parser@*:direct-unreviewed is 1, baseline 0` | same after restore |

Part 3 proof runs (probes never committed, removed before the clean rerun):

| Check | Probe | Decisive failing line | Clean rerun |
|---|---|---|---|
| `lint:deps` | `views/grpcrequest/zzprobe.ts` importing `../httprequest/HttpRequestView.vue` and `../../../workbench/host` | `views-kind-isolation:...grpcrequest/zzprobe.ts->...httprequest/HttpRequestView.vue is 1, baseline 0`; `views-no-app-workbench:...->...src/workbench/host.ts is 1, baseline 0` | `within baseline (4.1s)` |
| `lint:deps` | `studio/api/zzprobe.ts` importing `@/studio/project/state/tree` (alias form) | `api-no-project:...studio/api/zzprobe.ts->...studio/project/state/tree.ts is 1, baseline 0` | same |
| `lint:deps` | `studio/views/grid/zzprobe.ts` importing `@bindings/adetaskservice` at runtime | `bindings-through-seams:...grid/zzprobe.ts->...bindings/.../bridge/adetaskservice.ts is 1, baseline 0` | same |
| `lint:deps` | `packages/shared/zzprobe.ts` importing `pg` | `renderer-no-db-driver:packages/shared/zzprobe.ts->node_modules/.bun/pg@8.23.1/... is 1, baseline 0` (first run missed it: rule scope fixed from `packages/*/src` to every package but `db-fixtures`) | same |
| `lint:deps --update` | same probes present | `lint:deps: refuse to raise a baseline value`, exit 1 | n/a |
| `lint:cycles` | `views/grid/zza.ts` and `zzb.ts` importing each other | `lint:cycles: ...grid/zza.ts>...grid/zzb.ts is 1, baseline 0` | `within baseline (6.0s)` |
| `lint:go` depguard | `internal/textloss/zzprobe.go` importing `github.com/jackc/pgx/v5` | `import 'github.com/jackc/pgx/v5' is not allowed from list 'db-drivers'` (depguard), 1 issue | `0 issues.` |
| Biome rules were dead | `views/grpcrequest/zzprobe.ts` importing `../httprequest/x` passed `biome lint` before the overrides were removed (plan measurement); `GrpcRequestView.vue:46` shipped unflagged | n/a | n/a |

Specs after the `useSeenSaved` move: `api-request-conflict`, `grpc-request-conflict`, `grpc-request` (UI project), 27 passed; typecheck (web, mobile, tests, unit), `lint`, `lint:dup`, `lint:dead` (knip), `lint:go` clean.

## Ranked fix groups

Order: value over cost, low risk first. Size in changed lines, risk low/medium/high. Each group
becomes one fix phase row (or Part) unless the owner merges or drops it.

| Rank | Group | Check | Items | Size | Risk | Bug risk | Notes |
|---|---|---|---|---|---|---|---|
| 1 | Go toolchain 1.27.3 -> 1.27.4 | audit:go | GO-2026-6859 (net/http, reached from `internal/fileservice.Read`) | about 10 lines: `go.mod` (root and `apps/kira-space/tests/claude`), `install-golangci-lint.sh` GOVERSION, then rebuild golangci-lint | low | a real, reachable stdlib advisory | `go.mod` go line, `scripts/install-golangci-lint.sh` GOVERSION, install pins, CI cache keys |
| 2 | In-range JS upgrades | audit:js | 14 advisories, 6 packages (`bun audit fix`; 200 ms dry run); includes critical `cross-spawn`, high `@grpc/grpc-js`, `brace-expansion`, `source-map-js` | lockfile only, about 40 lines of `bun.lock` | low | dev and build tooling mostly; `@grpc/grpc-js` is test-side | rerun UI suites in PR CI |
| 3 | Audit severity threshold | audit:js | implement the default decision: fail on high and critical, report moderate and low | about 25 lines in `scripts/checks/jsaudit.ts`, `govuln.ts` n/a | low | none | after group 2 lands; 24 -> 11 high or critical, 4 of them blocked |
| 4 | Go dead functions | lint:dead:go | 37 in 25 files; all of `internal/workerproc` (135 lines, 8 funcs) and `internal/layeringtest.Run` | about 250 lines deleted, measure at fix time | low | none if deadcode is right; confirm each on macOS (cgo files unanalysed) before deleting | |
| 5 | Replace `hashicorp/golang-lru/v2` | licenses | MPL-2.0 in the binary, 6 files, 16 constructors | about 70 lines | low | eviction order only if TinyLFU is chosen; `jellydator/ttlcache/v3` is strict | Part 2 recommendation |
| 6 | Replace `mariadb` with `mysql2` | licenses | LGPL devDependency, 1 file (`packages/db-fixtures/support/mariadb.ts`) | about 20 lines | low | needs a Docker run of the MariaDB e2e-real spec, not available in the sandbox | Part 2 recommendation |
| 7 | `NOTICES.md` sections | licenses | go-sql-driver/mysql (MPL-2.0 notice and source offer), elkjs (EPL-2.0), OFL-1.1 fonts (site) | about 60 lines, docs only | low | none | none has a section today |
| 8 | Small TS cycles | lint:cycles | api-core 2 (`http/dynamic/catalog <-> generators`, `escape -> substitute -> transforms -> escape`), ade 1 (`adeReposUi <-> adeView`), studio tree 1 (`project/state/tree <-> state/schemaColumns`) | about 60 lines, 4 to 8 files | low | catalog edge may be the sanctioned lazy `import()` (ui.md:282); check first | |
| 9 | Blocked JS advisories | audit:js | 10: dompurify (1 high, via monaco-editor, ships in the renderer), nth-check (high) and svgo (2 high) via seti-icons, glob and minimatch (4 moderate) via archiver-utils | `overrides` in `package.json` for dompurify about 3 lines; rest dev-only | medium | an override can break monaco's sanitiser use; run the editor UI specs | default: override dompurify, accept the dev-only rest in the baseline |
| 10 | App tab/workspace state cycles | lint:cycles | 17 in `state/{tabs,workspace,coderepos,repoTabs,terminalTabs,tabKinds}`, `repo/git/*`, `repo/state/repoLinks`, `studio/state/tabKinds`, `studio/api/state/{tabClose,collections}`, `studio/project/state/tree`, `studio/state/viewCommands` | about 300 lines across 15 files | medium to high | high: startup and tab-close ordering rely on the init order; needs a design pass (an event or registry seam) and a full UI run | split by cluster |
| 11 | Direct-dependency product-tier audit | licenses | 160 `direct` entries seeded `baseline` | docs and `licensePolicy.json` only, about 160 lines | low | none | default: accept the baseline now |
| 12 | Doc drift | n/a | git.md:127 gitprepare "only the standard library" (imports `loginshell`, `procgroup`, `termtext`) | 2 lines | low | none | docs only |
| done | Cross-view import | lint:deps | `views/grpcrequest/GrpcRequestView.vue` -> `views/httprequest/useSeenSaved.ts` | moved to `views/shared/request/useSeenSaved.ts`, 3 files, 3 lines | low | none (byte-identical body, relative import depth only) | landed in Part 3 (`631ad49f1`) |

Not groups, ratcheted as is: 87 Go skips in 61 files and 29 TS runtime skips in 9 files (baseline keys in `skips.json`), 28 shadcn-vue barrel cycles (exempt by rule).

Sizes are from a real look at each group (counts above); reorder if the owner's answers differ.

## Licence alternatives (Part 2, owner decision 2026-12-08)

Every dependency the check flags as review-class (MPL-2.0, EPL, LGPL, OFL, CC-BY). Nothing replaced
here; replacement phases follow. Facts marked V were checked in this session (repo grep, `bun.lock`,
module cache, `dist/`, npm registry and download API for 2026-11-30..12-06, Go proxy `@latest` and
the module zip's LICENSE file); U is from a web page capture, memory or inference. GitHub API access
was refused in this session, so star counts come from page captures (U) and download counts from the
npm API (V). All candidate licences below were read from the module or package LICENSE or registry
field unless marked U. No candidate carries a paid or gated tier.

Common finding: none of the 12 baselined packages has a `NOTICES.md` section today (V: grep
`go-sql-driver`, `golang-lru`, `lightningcss`, `elkjs`, `fontsource`, `sharp`, `MPL` in
`NOTICES.md`: no hit; `@vscode/codicons` is credited through the `monaco-editor` section, V lines
77-80). MPL-2.0 and EPL-2.0 files need notice and source-availability text when shipped; OFL-1.1 and
CC-BY-4.0 need their text or attribution.

### Go, shipped in the binary

**`github.com/go-sql-driver/mysql` v1.11.0, MPL-2.0 (file-level copyleft), shipped.**
- Use (V): 16 files import it: 7 production (`adapters/mysql/client.go`, `adapters/mariadb/client.go`,
  `adapters/mysqlfamily/{adapter,client,console,errors,profile}.go`, 1,316 lines in the mysqlfamily
  five), 3 `adapters/testsupport`, 6 tests. API used: `mysql.Config` (8 refs; fields Addr, Net, User,
  Passwd, DBName, Timeout, TLSConfig, ParseTime, MultiStatements, InterpolateParams, DialFunc,
  ConnectionAttributes, ClientFoundRows, AllowNativePasswords), `*mysql.MySQLError` (4, error-code
  mapping), `RegisterTLSConfig` (2), `NewConnector` (2), `NewConfig` (1).
- Popularity (U): about 15.3k stars (Star History, June 2026); v1.11.0 published 2026-11-27 (V, Go proxy).
- Alternatives:
  1. `github.com/go-mysql-org/go-mysql` v1.17.0, MIT (V, LICENSE file; page also lists BSD-3-Clause for
     part of the tree, U), about 5.0k stars (U), published 2026-12-01 (V). Has a `database/sql`
     `driver` package with DSN, a structured `Connector` and custom TLS (U, page and `driver.go`
     symbols read in the zip, V for existence).
  2. `github.com/ziutek/mymysql`: last version 2015-01-09 (V). Unmaintained; reject.
- Gaps: no `mysql.Config`-style struct (DSN or `Connector` only); equivalents for
  InterpolateParams, MultiStatements, DialFunc, ConnectionAttributes, ClientFoundRows and the
  error-code type not verified (U); would need a spike.
- Migration: 7 production files plus 9 test and support files; risk high (every adapter conformance
  capability, console statement execution, error mapping, TLS modes, MariaDB and MySQL real-container
  suites).
- Recommendation: keep. MPL-2.0 is file-level, the module is unmodified and linked, obligation is
  notice plus source offer (add a `NOTICES.md` section). Spike go-mysql-org only if the owner wants
  MPL gone; do not schedule a replacement without that spike.

**`github.com/hashicorp/golang-lru/v2` v2.0.7, MPL-2.0, shipped.**
- Use (V): 6 files (`gitsession/cache.go`, `mobileweb/idempotency.go`, `ade/{taskwf,board,gitfacts,
  rebasecheck}.go`), 16 `lru.New` or `expirable.NewLRU` constructors. API: `Get` 14, `Add` 9, `Len`
  1, `Purge` 2, `Remove` 1, one `expirable.NewLRU` (TTL) in `mobileweb`. The repo already has its
  own `internal/bytelru` (byte-budget LRU, 3 users: `gitsession`, `grpcclient`, `enginecache`).
- Popularity (U): about 5.1k stars; v2.0.7 published 2023-09-21 (V): no release for 3 years.
- Alternatives:
  1. `github.com/jellydator/ttlcache/v3` v3.4.1, MIT (V), about 1.3k stars (U), published 2026-06-22
     (V); generics, capacity bound and per-item or global TTL (U).
  2. `github.com/maypok86/otter/v2` v2.4.0, Apache-2.0 (V), about 2.7k stars (U), published
     2026-10-19 (V); size and time based eviction, W-TinyLFU not strict LRU (U).
  3. `github.com/elastic/go-freelru` v0.16.0, Apache-2.0 (V), about 272 stars (U), published
     2024-11-20 (V); exact LRU, synced and sharded variants (U).
- Gaps: eviction order. golang-lru is strict LRU; otter is TinyLFU (hit ratio only, no correctness
  impact for these memo caches, U). ttlcache and freelru need no policy change.
- Migration: small and mechanical, about 6 files and 70 changed lines; risk low (caches memoise git
  facts and idempotency keys; behaviour covered by existing flow and unit tests).
- Recommendation: replace, with `jellydator/ttlcache/v3` (one library covers the plain and the
  expirable caches); fall back to extending `internal/bytelru` with an item-count mode if ttlcache
  lacks a needed call.

### JS, build-time only (not in the shipped app or site output)

**`lightningcss` 1.33.0 (+ `-linux-x64-gnu`, `-linux-x64-musl` binaries), MPL-2.0, build-time.**
- Use (V): no direct import in the repo. Pulled by `@tailwindcss/node` 4.3.5 (pinned exactly
  `1.33.0`) and `vite` 8.4.1 (`^1.33.0`) in `bun.lock`. Compiles and minifies CSS during builds;
  the binary is not in `dist/`.
- Popularity (V): 273M downloads per week; last release 2026-07-20.
- Alternative: Vite can minify CSS with `esbuild` (MIT, 464M per week, V registry); Tailwind v4's
  compiler needs lightningcss (`@tailwindcss/node` hard dependency, V), so it cannot be dropped
  while Tailwind v4 stays (project rule: Tailwind).
- Gaps and migration: leaving lightningcss means leaving Tailwind v4; not viable.
- Recommendation: no alternative; keep. MPL-2.0 covers lightningcss's own files only, not the CSS it
  outputs. No `NOTICES.md` entry needed (not distributed).

**`@img/sharp-libvips-linux-x64` 1.3.5, LGPL-3.0-or-later, build-time.**
- Use (V): prebuilt libvips for `sharp` 0.35.6 (Apache-2.0). `sharp` is imported in
  `site/scripts/share-image.ts` and `site/scripts/check-icons.ts` (2 files) and is a `site`
  dependency for Astro's image service. Output is images; the LGPL library is never linked into a
  shipped artifact.
- Popularity (V): sharp 179M per week, updated 2026-11-28.
- Alternatives: `jimp` 2.3.0 MIT (4.6M per week, V; pure JS, updated 2026-12-04); `@napi-rs/image`
  1.16.1 MIT (0.94M per week, V). Lossless WebP encode and Astro image-service compatibility not
  verified (U).
- Migration: 2 scripts plus Astro image config; risk medium (Astro's default image service is sharp,
  U).
- Recommendation: keep (build-time only, no distribution). Revisit only if the owner forbids any
  LGPL file on disk in CI.

**`mariadb` 3.5.5, LGPL-2.1-or-later, devDependency (tests).**
- Use (V): one file, `packages/db-fixtures/support/mariadb.ts`: `createConnection` and `importFile`
  (2 calls), consumed by `tests/e2e-real/support/mariadb.ts`.
- Popularity (V): 2.0M per week, last release 2026-11-05.
- Alternatives: `mysql2` 3.26.1, MIT (V), 27.6M per week, updated 2026-12-06 (V); speaks the MariaDB
  protocol (U for 11.4). `Bun.SQL` (built into bun, no dependency; MySQL support U).
- Gaps: `importFile` has no mysql2 equivalent; replace with `readFile` plus a `multipleStatements`
  query (supported, U).
- Migration: about 20 lines in 1 file; risk low (needs a Docker run of the MariaDB e2e-real spec,
  not available in the sandbox).
- Recommendation: replace with `mysql2`.

**`spdx-exceptions` 2.5.0, CC-BY-3.0, dev-only data.**
- Use (V): transitive of the new `spdx-expression-parse` 4.0.0 (also 5.0.0, V registry), used only
  by `lint:licenses`. JSON list of SPDX exception ids.
- Alternatives: own parser (declined by the library rule); `spdx-expression-validate` 2.0.0 is
  `MIT AND CC-BY-3.0` (V), same data.
- Recommendation: keep; attribution-only licence on dev data that never ships. Accepting it in
  `packages` with that note is the owner's call.

### JS, shipped

**`elkjs` 0.12.2, EPL-2.0 OR GPL-3.0-or-later, shipped (lazy chunk).**
- Use (V): 0 direct imports. Hard dependency of `mermaid` 12.4.1 (`^0.12.0`, V `bun.lock`). The
  renderer build contains `dist/assets/elk-O5DQBFGD-*.js`, 1.5 MB, loaded only when a diagram
  selects the `elk` layout; `diagramRender.ts` sets `layout: 'dagre'` (V). Whether proof markdown
  frontmatter can still switch to `elk` is not verified (U).
- Popularity (V): 24.1M per week, updated 2026-11-25.
- Alternatives: `@dagrejs/dagre` 3.1.4 MIT (10.1M per week, V), already mermaid's default layout
  engine; no permissive drop-in for the ELK layout itself. Removing elkjs means a `bun` `overrides`
  stub or forking mermaid (U).
- Gaps: ELK layouts (layered, large-graph quality) would stop working.
- Migration: override plus a build check that mermaid still bundles; risk medium (dependency
  graph hack, mermaid upgrades can break it).
- Recommendation: keep with reason: the `EPL-2.0` branch of the dual licence is chosen, file-level
  and unmodified; add EPL-2.0 notice to `NOTICES.md`. No permissive alternative.

**`@fontsource-variable/inter` 5.3.0 and `@fontsource/jetbrains-mono` 5.3.0, OFL-1.1, shipped (site only).**
- Use (V): `site/src/layouts/Base.astro` (2 imports) and `site/scripts/share-image-input.ts`; test-time
  screenshot capture in `packages/workbench/src/testing/screenshots/capture.ts` (3 font files). The
  app renderer has no `@font-face` or fontsource import, so the app does not ship them (V, grep).
- Popularity (V): Inter package 15.7M per week.
- Alternatives: OFL is the norm for open fonts: `@fontsource/roboto` 5.3.1 and
  `@fontsource/ibm-plex-mono` 5.3.2 also declare OFL-1.1 (V registry). A system font stack adds no
  dependency. No MIT or Apache-2.0 equivalent of Inter or JetBrains Mono (U).
- Recommendation: keep (OSI-approved licence; fonts are data, embedding allowed, the reserved-name
  clause only binds modified fonts). Add the OFL text to `NOTICES.md` for the site build.

**`@vscode/codicons` 0.0.46-24, CC-BY-4.0, shipped (renderer icon font).**
- Use (V): `packages/theme/src/base.css` imports `codicon.css`; 35 glyph names in
  `packages/theme/src/icons.ts`; 14 files reference `codicon`; 23 SVG imports in `site/src/data/icons.ts`.
  `dist/assets` holds two codicon fonts (this package's and `monaco-editor`'s own copy, V).
- Popularity (V): 686k per week, updated 2026-12-07.
- Alternatives: `lucide-vue-next` 1.0.0 and `lucide-static` 1.89.0, ISC (V; 1.6M and 2.4M per
  week); `@mdi/font` 7.4.47 Apache-2.0 (V, 0.96M per week). Glyph parity for git icons unverified (U).
- Gaps: Monaco keeps its own codicon font, so replacing this package does not remove CC-BY-4.0
  from the shipped app.
- Migration: about 35 glyph mappings, 14 files, plus `git-ui` DOM-string icons; risk medium (visual
  regressions in UI and visual suites).
- Recommendation: keep. CC-BY-4.0 is attribution only, not copyleft, and `NOTICES.md` already credits
  it (V).

### Data

No data-only package beyond the fonts, codicons and `spdx-exceptions` above is flagged. Go tests
carry `github-schema.docs.graphql`, already credited in `NOTICES.md` (V line 344).

### Summary

| Dependency | Shipped | Recommendation |
|---|---|---|
| `go-sql-driver/mysql` | binary | keep, add NOTICES; spike `go-mysql-org/go-mysql` only on owner request |
| `hashicorp/golang-lru/v2` | binary | replace with `jellydator/ttlcache/v3` (about 70 lines) |
| `lightningcss` | no | no alternative (Tailwind v4 hard dependency), keep |
| `elkjs` | renderer lazy chunk | keep (EPL-2.0 branch), add NOTICES |
| `mariadb` | no | replace with `mysql2` (about 20 lines) |
| `@fontsource-*` (OFL-1.1) | site | keep, add NOTICES |
| `@vscode/codicons` | renderer | keep (already credited) |
| `@img/sharp-libvips-*` | no | keep |
| `spdx-exceptions` | no | keep |

## Owner-decision items

Each item carries the default chosen when the owner gave none (2026-12-08). Change an answer and the matching fix group follows it.

1. shadcn-vue barrel cycles (28, 16 components). Answered with default: exempt. Rule `no-circular` in `.dependency-cruiser.json` skips `from` paths under `packages/theme/src/components/ui/`; reason named in the rule's `comment` (generated shadcn-vue pattern: `<Name>.vue` imports `<name>Variants` from `./index.ts`, which re-exports the component). The 21 other cycles are baselined. A cycle that mixes a `ui/` file with other code still fails.
2. Copyleft and attribution licences. Default: Part 2 recommendations. Keep and add a `NOTICES.md` section: `go-sql-driver/mysql` (MPL-2.0), `elkjs` (EPL-2.0 branch), OFL-1.1 fonts. Keep, no entry: `lightningcss`, `@img/sharp-libvips-*`, `spdx-exceptions`, `@vscode/codicons` (already credited), `khroma` (MIT file verified). Replace: `hashicorp/golang-lru/v2` with `jellydator/ttlcache/v3` (fix group 5), `mariadb` with `mysql2` (fix group 6). Spike `go-mysql-org/go-mysql` only on owner request.
3. Direct-dependency product-tier audit (160 `direct` entries). Default: accept the seeded `baseline` now (fix group 11 stays low priority).
4. Blocked JS advisories (10). Default: `overrides` for dompurify (ships in the renderer); accept `glob`, `minimatch`, `svgo`, `nth-check` (build or dev tooling, via archiver-utils and seti-icons) in the baseline (fix group 9).
5. `audit:*` policy. Default: PR CI fails on high and critical only (fix group 3 implements the threshold; today every severity fails), moderate and low are reported. A newly published advisory that is high or critical still turns a PR red with no code change: intended, the response is the fix or a reasoned baseline entry.
6. Result-dependent Go skips: `too fast to prove queue wait`, `endpoint did not store the public-read ACL`, `AddExistingBranch moved the branch`, `declined: reaching real AWS` (2). Default: keep; they stay in the per-file skip ratchet, so a new one fails.
7. macOS coverage. Default: no macOS CI run of `audit:go`, `lint:dead:go`; `darwin && cgo` files stay unanalysed, recorded as an open item (`docs/architecture/known-open-items.md`). depguard rides `lint:go`, which the macOS `checks` job already runs.

## Info (not ratcheted)

- govulncheck, per target (called / imported-only / required-only): root-linux 1/1/1, root-darwin 1/1/1, `apps/kira-space/tests/claude` 0/0/1. All the same OSV `GO-2026-6859`.
- deadcode without `-test` (linux): 729 functions. Top packages: `flowharness` 268, `adapters/testsupport` 135, `ipcfixture` 54, `flowharness/fakehost` 54, `flowharness/fakeaz` 41, `flowtest/fakeprovider` 36, `flowtest` 26, `workerproc` 8.
- `bun audit fix --dry-run`: 14 fixable in 6 packages, 10 blocked by a dependent's range (checked 1106 packages).
- Result-dependent Go skips, runtime TS skip owners: see `skip.ts:*` and `skip.go:*` keys in `scripts/checks/baselines/skips.json`.
- `bun.lock` entries not installed on Linux: 169 platform binaries, 12 optional or peer packages.
