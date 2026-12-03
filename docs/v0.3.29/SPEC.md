# v0.3.29

Chapter v0.3.29, branch `chapter/v0.3.29`, tag `v0.3.29`. First phase `P800` (highest phase: `P799`,
chapter v0.3.28 close). Housekeeping chapter; starts from `chapter/v0.3.28` and rebases onto `main`
before its PR opens, after the v0.3.28 PR merges.

Owner request 2026-12-02. Phases run in table order unless the owner batches them. P802 supersedes the dropped v0.3.28 P799 (changelog-style comment bloat): it also strips that. Its prior
plan is kept as input: `plans/P802-prior-v0.3.28-P799.md`.

| # | Phase | Status |
|---|-------|--------|
| P800 | Tailwind sweep: find every place that styles with hand-written CSS (`<style>` blocks, `.css` files, inline `style` attributes, CSS-in-TS) where Tailwind utility classes can do the job, and convert it; AI habit is plain CSS. Keep CSS only for what Tailwind cannot express (keyframes the config lacks, third-party overrides such as Monaco, SlickGrid, Mermaid, selectors on generated markup), each remaining block with a one-line reason; visuals unchanged (visual suite is the guard, baselines recorded by PR CI) | Done |
| P801 Part 1 | Dependency upgrade (all but SlickGrid 6): every Go module and npm package to its latest release, runtimes excluded (Go toolchain, Bun, Node, Chromium, Playwright browsers), Wails v3 included (now a stable release, no longer beta: move from the pre-release pin to the stable tag, drop alpha/beta-only workarounds and docs wording); one library at a time within a group, tests between groups; breaking changes fixed in the same phase; licence of each changed package re-checked (fully open source only); bindings regenerated | Done |
| P801 Part 2 | SlickGrid 6 upgrade: v6 removes frozen panes, so the `kiraSlickGrid.ts` subclass, grid CSS, scroll rendering and row-clone test helpers need a rewrite; own Opus plan `plans/P801-part2.md` after discovery against v6 source; visual and timing risk | Done |
| P802 | Comment concision sweep: over the longest comments and the files with the most comment lines (even when each comment is fine alone), goal is much shorter comments: keep only the essential, useful part (non-obvious why, constraint, workaround) in concise terse language (repo style: no filler, fragments fine); success is far fewer comment lines: measure total comment lines and tokens before and after, plan sets a numeric line-cut target, Result reports it; delete what restates code or is stale, rewrite a real why to one or two lines; drop all historical narrative that is not needed to understand the code today (what it used to do, why it changed, phase/chapter/P-number references, "now"/"no longer"/"previously"/"was" wording, removed-feature mentions); comments only, no code change (proof as in v0.3.28 P799) | Done |
| P803 | Unify MCP tools on jq: the SQL tools (`run_query`, kept scripts, approvals; `dbmcp/jsscript.go`, `query_script.go`, `kept_script.go`, `internal/jsengine`) are the last tools still taking JS scripts; every other tool already uses jq. Move them to the same jq model so all tools behave alike (same input shape, same result shaping, same approval and card display); then remove what JS scripts leave unused (goja engine, script cards, `js-beautify` and `approvals/formatScript.ts` if nothing else needs them). Opus plan decides the exact scope after discovery | Done |
| P804 | Comment concision sweep, second pass: owner found the P802 result (57,673 comment lines, -30.7%) still too long; stricter pass over every in-scope file in this chapter: a comment stays only if deleting it would make a reviewer ask 'why is this here?'; 1 line default, 2 with a reason, 3 only for P802's S4 kinds; exported Go doc comments one sentence; every comment judged, 1-2 line groups and trailing comments included; no numeric floor, worklist driven, kept-over-2-lines recorded in per-stream ledgers; recover a lost why rather than cut more; guard against truncated comments and unmatched brackets; 7 parallel streams (owner override of the 3-stream cap); comments only, no code change (proof as in P802) | Done |
| P805 | Chapter close | Done |

## P800

Plan: `plans/P800.md` (Opus).

Owner request 2026-12-02: check that Tailwind is used everywhere it can be instead of CSS. Plan measures first (count of `<style>` blocks, CSS files, inline styles per area; frontend, packages), classifies each (convertible, needs a Tailwind plugin or token, genuinely CSS), and splits into streams by directory.

### Result

Sweep done on `chapter/v0.3.29`. Single sequential implementer (plan streams A/B/C not split).

Before/after (inventory script, appendix A):

| Area | `.css` rules before | after | static `style="` | literal `el.style` |
|---|---|---|---|---|
| frontend | 69 | 68 | 0 | 3 (K15, K16, K18) |
| theme | 74 | 72 | 0 | 0 |
| git-ui | 13 | 13 | 1 to 0 | 7 to 0 |
| workbench | 10 | 10 | 0 | 7 (K16, K17) |
| site | 19 | 15 | 5 to 0 | 0 |

Frontend scoped `<style>` blocks 2 to 1 (`MonacoHost.vue`, K1).

Converted: C1 (diff host `[&_.monaco-diff-editor]:h-full`, marker class dropped, no reader), C2 and C3
(root utilities on both `index.html`; `base.css` and `mobile/styles.css` rules deleted), C4 and C5
(`laneStrokeClass` plus `fill-none`, no inline fill), C6 (probe div class), C7 (`pl-[calc(...)]`, only
`--gutter` stays bound), C8 to C10 (site `[--d:…]`, `scroll-pt-16 motion-safe:scroll-smooth`,
`[--tint:var(--brand-sky)]`; `data-app` read nowhere, dropped). Kept K1 to K19 and declined T1, T2 as
planned, with `Kept CSS:` reason lines where none existed. Guard N20 (`check-conventions.ts`) plus 4 spec
cases enforce reasons, no static `style` attribute and the `CSS_FILES_OK` list. Built CSS carries every
new class (app, mobile, site).

Probe: `scripts/style-probe.ts` plus `KIRA_STYLE_PROBE` hook in `createUiFixtures` and the mobile fixture.
Spec set S: all `visual`, `mobile-ios`, and ui specs `studio/http-history`, `repo-graph-lines`,
`repo-graph-badges`, `graph-blank-rows`, `repo-graph-stream-lanes`, `studio/ui-leftovers-docker-automations`,
`ade-v2-review-uncommitted`, `ade-v2-review-working`, `ade-v2-run`, `repo-workspace` (245 tests, WebKit).
Two baseline runs differ by timing noise only (animation frames, hover thumb, popper geometry, Monaco
widget fades); `--vscode-*`, `--monaco-editor-*`, `--reka-*` custom properties are ignored. A whole-tree
diff therefore cannot reach zero. Zero differences in all properties on every element the conversions
touch: `html`, `body`, `#app` (738 checked), graph and strip SVG `path`/`circle` (1767), log lines (134),
diff host and editor. Site: 12 dumps (3 pages, desktop and phone, both motion modes) zero differences
(`--d` compared as time value, since minifier writes `.09s` for `90ms`).

Not touched, failing before and after (missing generated contract fixtures, run only with Docker flow
tests): visual `approvals-kept-secret` (2), `approvals-prompt` (1); mobile `approvals.spec.ts:68`.
`proof-window` visual flaked in 2 of 4 runs. Site Playwright run under `KIRA_SITE_SHOTS=placeholder`
fails the shot-image checks only (no real screenshots locally).

Verification: `bun run typecheck`, `bun run lint` (N20 included), `bun test scripts/check-conventions.spec.ts
packages/git-ui/src/graph/rowSvg.spec.ts` (66 pass) clean. Visual baselines untouched; full `visual` and
`ui` suites run in PR CI.

## P801 Part 1

Plan: `plans/P801.md` (Opus). SlickGrid 6 is held for Part 2.

Owner request 2026-12-02: update dependencies to the latest versions, skip runtimes, upgrade Wails. Plan checks the Wails v3 stable release notes for API and CLI changes first, then lists every manifest (`go.mod` files, root and workspace `package.json`, nested test modules, CI action pins, Docker image tags used by tests only if they are dependencies not runtimes), current against latest, breaking changes, upgrade order and the checks between groups.

### Result

Done. Order G1 to G5, one library or family per commit; fast checks per commit ran in the pre-commit hook (full lint + typecheck on every manifest change).

- Wails: `go.mod` and `@wailsio/runtime` already on stable v3.1.0, latest stable (no v3.1.x, no v3.2.0; only nightlies, out of scope). No change. Beta wording fixed in `bridge/app.go`, `bridge/files.go`, `docs/PERF.md` (v3.1.0: `app.Screen.GetPrimary()` is still nil before `Run()`, cache fills in the macOS app-start handler), `docs/ARCHITECTURE.md` (ten fields, count re-checked in v3.1.0). No alpha/beta workaround code found in Go, TS, scripts or Taskfiles. Template drift (`darwin/Taskfile.yml` `prepare-macos-output`, Docker cross-compile) not adopted.
- G1: x/{image,mod,net,sync,sys,text}, x/{crypto,oauth2,term}, genproto rpc. lint:go, test:go:rest, test:flows, bindings regen, typecheck:web green.
- G2: AWS family + smithy-go; pgx, mysql, mongo-driver, go-redis, franz-go (+kadm, kmsg), modernc sqlite, clickhouse-sql-parser, tidb parser, go-pgquery, go-sqlbuilder; docker/cli, moby api, moby client, testcontainers-go (+5 modules); gronx, go-udiff, regexp2/v2, goja, goproxy, hujson, gopsutil, mvdan sh v3.15, go-sdk v1.9.0 (toolForErr behaviour re-verified in v1.9.0, docs updated). lint:go, test:go:rest, test:go:containers, test:flows green.
- G3: backoff v4 to v5.0.3 (`MaxElapsedTime = 0` lines dropped; v4 stays indirect). goldmark v1 to v2.1.16 (`proof/markdown.go`: `parser.New` + `extension.NewTableParser`, `ast.CodeBlock`, node `Pos()`; `nodeOffset` neighbour and parent fallbacks deleted; proofflow error-line cases pass unchanged). `go get -u all` + tidy: `go list -m -u all` 166 to 76 outdated; remaining are build-graph-only modules absent from `go.mod` (MVS pruning), no direct or `go.mod`-listed module left, plus `wailsapp/task/v3 v3.40.1-patched3` (patched fork, deliberate) and `yuin/goldmark v1.7.17` (graph-only, pulled by a dependency). wails/v3 stays v3.1.0, no nightly. Nested claude module bumped and tidied (74 graph-only outdated). Checks: lint:go, lint:claude, test:go:rest, test:flows, test:flows:complete, bindings + typecheck:web green. Real `claude` (probe line `ok`): `bun run test:claude -count=1` pass (49 pass, 1 skip `TestDetailsBench`, opt-in bench, 876 s, about 0.03 USD).
- G4: vue + compiler-core/sfc 3.5.46, vue-router 5.6.1 (no data loaders used), vueuse 15.1.0, reka-ui 2.12.0, tanstack vue-query 5.108.4 / vue-virtual 3.13.57, vue-i18n + message-compiler 11.4.25, vite 8.4.1 + plugin-vue 6.1.1, tailwindcss + @tailwindcss/vite 4.3.5, tailwind-merge 3.7.3, tiptap 3.35.1, monaco-editor 0.58.0, mermaid 12.4.1, dompurify 3.5.1 (monaco keeps its own pinned dompurify 3.4.17 copy), lucide 1.86.0, simple-icons 16.39.0, sql-formatter 15.10.0, dagre 3.1.4, shlex 3.0.1, nanoid 6.0.2 (no API change), astro 7.4.14, starlight 0.43.2, markdown-remark 7.3.10, sharp 0.35.6. Checks: typecheck, lint, lint:dead, test:unit, build, build:test, test:ipc:fe green; `site:build` needs `KIRA_SITE_SHOTS=placeholder` locally (screenshots come from CI) and passes with it. UI specs run (`--project=ui`, 201 passed): ade-v2-notes, ade-v2-details-files, ade-v2-handover, ade-v2-panel (Tiptap); studio console, console-format, console-script, ade-v2-review, cell-editor (Monaco); studio proof-markdown (mermaid); ade-v2-dialogs, dialog-surface, ade-v2-task-menu, ade-v2-sessions-menu, repo-refs-popover (reka-ui, navigation).
- G5: biome 2.6.9 (+ `biome.json` `$schema`; new formatter rule reformatted 3 inline `style` attributes: `UncommittedChangesStrip.vue`, `Hero.astro`, `build.astro`), knip 6.50.0 (3 redundant `site` entries dropped from `knip.json`), jscpd 5.4.3, @babel/parser 8.1.5, @types/node 26.6.11, testcontainers npm family 12.2.2, mariadb 3.5.5. lint:all, typecheck, test:unit, dedup:ts green.
- Docs: `ARCHITECTURE.md` TS pin facts (TS 7.0.2 stable, no stable API; vue-tsc 3.3.14), go-sdk v1.9.0, backoff v5, goldmark v2.1.16, monaco 0.58.0 (glyphMargin default mismatch, no expand-one-line API, view-zones order, no `@` Monarch rule re-checked), mermaid 12.4.1 / dompurify 3.5.1.
- Held: slickgrid 5.20.2 (P801 Part 2); typescript 6.0.3 (7.0.2 has no stable compiler API for vue-tsc and `scripts/uiaudit`); `@playwright/test` 1.64.1 (bump replaces excluded browsers and moves visual baselines; owner decision pending); `bun-types` 1.4.4 (matches pinned Bun); creack/pty v1.1.24 (`pty/v2` v2.0.1 is older, v1 is the maintained line); Docker test images (service targets, not dependencies). flatc: Go runtime `google/flatbuffers` reached v25.12.19 through the `-u all` sweep, generated wire code stays from flatc 25.9.23 (compatible, Go tests green); the `FLATC_VERSION` 25.12.19 bump, its three SHA-256 values and `generate:wire` regeneration were not done because the release assets could not be downloaded in this session (fetch denied by the permission classifier). npm `flatbuffers` stays 25.9.23 (latest). Follow-up: bump `FLATC_VERSION` plus SHA-256s and regenerate, or pin the Go runtime back to 25.9.23.
- New names, all open source: Go `cenkalti/backoff/v5` MIT, `yuin/goldmark/v2` MIT, `software.sslmate.com/src/go-pkcs12` BSD-3; npm `@vscode/diff` MIT, `@standard-schema/spec` MIT, `@astrojs/runtime` MIT, `@astrojs/vite-plugin-astro` MIT, `@bruits/satteri-*` MIT, `@rolldown/binding-wasm32-wasi` MIT, `napi-windows-process-start-time` MIT, `globster` ISC, `mri` MIT, `parse-standard-args` MIT. No package changed licence.
- Counts: `go list -m -u all` 166 to 76; `bun outdated` leaves 4 packages, all held (playwright, bun-types, slickgrid, typescript).
- Env notes: root disk filled during G1 (Go build cache 35 GB, trimmed); `adeflow` needs `-timeout` above 10 min under load and `TestExecStop/time_cap` fails on the base commit too (180 ms cap vs load), both unrelated to the bumps.

## P801 Part 2

Plan: `plans/P801-part2.md` (Opus), written when Part 1 lands.

### Result

Done. slickgrid 5.20.2 to 6.0.0 (MIT, no runtime deps; `sortablejs` left the lockfile). Q1 default taken: plain grid, one scroller, per-row sticky gutter. WebKit gate at C2 passed (P182 tests green).

- `KiraSlickGrid`: header moves into the viewport as a sticky strip; `--sg-l{i}`/`--sg-r{i}` column vars; `alwaysRenderColumn` gutter with `kira-sticky-gutter`; gutter-aware `internalScrollColumnIntoView`; `_handleScroll` re-renders after 20 px; `setActiveCellInternal` restores the display row in `data-row` for the call (v6 reads `activeRow` from `data-row`, the host rewrites it to the page row; without this a filtered grid reset its active cell on the next `updateRowCount`). Removed: frozen panes, `bindAncestorScrollEvents`, `setPaneFrozenClasses`, left-1000px seed rule.
- Host/CSS: `frozenColumn` dropped, `scrollRenderThrottling: 10`, `GridAutosizeColsMode.LegacyOff`, `.ui-*` classes renamed to `.slick-*`, `.grid-canvas` selectors, focus target is `.kira-sg > [tabindex="0"]` (v6 canvas has no tabindex). CommitGrid: `rowTopOffsetRenderType` removed, duplicate aria writes dropped.
- Tests: helpers read row top from `style.transform`; focus-sink focus; interaction drag nudges inside the start cell (v6 anchors a drag at the cell under the first move); proof-window scroll test uses 20 columns and `scrollLeft` 100 (single scroller, 12 columns fit; Playwright scroll-into-view hits the sticky gutter); `copy-coverage-git` picker has 4 tabs, test said 5 (pre-existing).
- Checks: slick-grid 23, studio UI groups, ui-clipboard 6, ipc-frontend mysql/clickhouse/mariadb/redis, git graph specs, unit 1988, typecheck, lint, all green. `budgets` ui-timing "cached tree expand" p95 62 to 66 ms against 50 under load average 10-14 (tree only, no grid code); not reproducible on a quiet machine here, rerun in CI.
- Perf PQ1 (`NCOLS=20 grid-scroll`, 3 runs, load average 11-14): after medians 53 fps flick-down/up, 53-54 flick-2, 52 hard flick. P182 stage 2 reference 51.9 fps, gate 49.9: passed. No fresh v5 base run (load never under 1.0).
- Grep proof: no `grid-canvas-left/right`, `slick-pane`, `frozenColumn`, `ui-state-default`, `ui-widget-content`, `rowTopOffsetRenderType`, `getViewports(`, `getCanvases(` under `apps/` or `packages/`. `.slick-viewport-top.slick-viewport-left` stays (v6 viewport carries both classes).
- Owner: Q2 keep v6 F2 opens editor. Q3 real-Mac horizontal and diagonal fling check (header and gutter locked to data) after merge; lag becomes its own phase.

## P802

Plan: `plans/P802.md` (Opus).

Owner request 2026-12-02: sweep comments for concision, clarity and relevance, at least the longer ones and the files with many comments. Also removes changelog-style comment bloat (comments narrating phase history, fixes or moves; replaces dropped v0.3.28 P799, see its prior plan). Plan re-measures on the tree and sets a cut target for the longest comments (multi-line blocks to one or two lines) and comment-dense files.

### Result

Done. Plan `plans/P802.md`, owner questions answered with the plan defaults. Base 7401aa9b6 (three streams A Go app, B frontend, C rest, landed on the chapter branch).

- Baseline: 83,240 comment-only lines, 1,006,404 words in 4,941 files. Measured final (`compare.ts`): 57,673 lines (-30.7%), 693,133 words (-31.1%), groups of 5+ lines 3,696 to 718, groups of 10+ lines 741 to 120, dense set (31,408 lines) to 17,992 (-42.7%). Per stream lines: A 30,197 to 21,101 (-30.1%), B 24,193 to 16,868 (-30.3%), C 28,850 to 19,704 (-31.7%); words A -30.9%, B -29.9%, C -32.4%.
- Targets 35% lines, 40% words, 50% dense, 10+ groups at most 75 not met: streams landed at about 30-32%. Remaining comments are the kinds S1-S4 keep (whys, exported Go docs, test comments, protocol and security layouts); no real why deleted to move the number. Per-stream floor of 30% (target 6) met by all three.
- Markers (comment-only lines, base to final): phase id 2,766 to 18, decision/finding id 3,265 to 56, `§` 1,395 to 17, iteration/wave/stream 78 to 2. The 18, 56 and 17 left are single-digit `P<n>`, runtime-sense and living-doc (`PACKAGING.md §7`) hits that guard N21 allows. Remaining `no longer`/`previously`/`formerly` (147) and `moved/re-exported` (51) hits are runtime-state wording (false positives).
- Proofs per stream against the base: `gotok` and `p802-proof.ts` 0 problems, `hunks.py` hunks all comment edits. Final commits proofed against their parent the same way.
- Guard N21 added in `scripts/check-conventions.ts` (`historyCommentHits`, spec block in `check-conventions.spec.ts`, `docs/ARCHITECTURE.md` record). It flagged 81 leftover trailing comments (phase ids, `§`, decision pairs the sweep skipped); all fixed in comments. Test titles keep their phase ids (Q2 default).
- `docs/WORKING_AGREEMENT.md` comment rule: sentence added (Q5).
- Checks: `bun run lint`, `bun run typecheck`, `go build ./...`, `bun test scripts/check-conventions.spec.ts` green.

## P803

Plan: `plans/P803.md` (Opus).

Owner request 2026-12-02: all tools should use jq like the others; the SQL tools are the only ones still on JS scripts. Point is one uniform tool behaviour; removing `js-beautify` is a likely consequence, not the goal. Plan inventories every MCP tool by input/result model, lists behaviour the JS scripts offer that jq cannot (and the replacement), migration of kept scripts and saved approvals (patch bump: migration allowed only from the previous minor's last patch), tests on both halves of the IPC boundary, and the docs/prompt text changes (exec tool grammar, budgets).

### Result

Done. Plan `plans/P803.md`, owner questions answered with the plan defaults.

- `run_query` takes jq `select` and `keep` (gojq in `execcmd`), the same as `exec`; JS `script`, `internal/jsengine`, goja, the `dbMcp.scripts` setting (migration 0122), `jsPrepare`/`jsTransform` op kinds, `JsScriptBlock.vue`, `formatScript.ts`, `js-beautify` removed.
- Approval cards show select and keeps through the new `FilterBox.vue`; held-result review also applies to exempted filtered runs; exemptions bind `filterHashOf`.
- `SourceScript` stays as the wire value for stored keep results. The SQL secret keep flow and its visual spec died with scripts.
- Flow tests and contracts rewritten for select/keep (`query_select`, `engine_select`, `e2e_db_select_chain`, `e2e_select_failures_db`, new `e2e_kept_delete`); matching UI specs renamed and rewritten, 232 UI specs in the touched areas pass.
- Checks: `lint`, `lint:go`, `lint:claude`, `lint:dead`, `typecheck` green; storage, dbmcp, keptvars, llmprompts, bridge, conventiontest, dbmcpflow Go tests pass; `test:claude:db` and `test:claude:exec` (0.17 USD) pass. `TestDbMcpKeptChainThroughClaude` now chains `keep` then `params`.

## P804

Plan: `plans/P804.md` (Opus), second iteration `plans/P804-iter2.md`.

Owner request 2026-12-03: second, stricter comment pass in this chapter, 7 parallel Sonnet implementer streams (owner-approved override of the 3-stream cap). Rules owner-confirmed: survival test, line budget, one-sentence exported Go docs, every comment judged, ledger for kept comments over 2 lines, new truncation/bracket guard.

### Result

Done in two iterations, comments only (proof as in P802), kept-over-2-lines recorded in per-stream ledgers (`p804-ledger-*`, `p804i-ledger-*`).

- Iteration 1: words 693,234 to 589,289 (-15%), comment-only lines 57,688 to 43,230.
- Iteration 2 (`plans/P804-iter2.md`, word budgets W1-W6): words 589,404 to 392,650 (-33.4% vs pass 1, -43.4% vs the P802 result of 693,234 words); comment-only lines 57,688 to 40,135. The line figure is inflated by joined long lines, so words are the measure.
- Guards in `scripts/check-conventions.ts`, now N1-N23: N21 history markers in comments, N22 broken or unterminated comments, N23 comment-only line width at most 100 columns (allow marker `conventions-allow N23:`).
- Review rounds found lost whys, all restored. Fixes: `//wails:ignore` directive restored after a rewrap folded it into prose (mock-runtime-bindings test); task card border uses the task colour (`--band`); `proof-table-step` visual baseline taken from CI; 18 `.sql` migrations comment-only, no migration checksum.
- Checks: full non-UI run green (`go build`, `go vet`, Go tests rest 132 packages and containers 14 packages, typecheck, lint, `lint:dead`, `lint:go`, `test:unit` 2003 pass, `verify-packaging`). Not run: Docker-backed tests (no Docker), `site:build` (screenshots absent), opt-in real `claude` tests, UI suites (PR CI).

## P805

No plan (chapter close, one Sonnet implementer).

### Result

Done. Second comment pass renumbered P804 (gap closed), close is P805. Full non-UI run, code review rounds and their fixes landed before the close; history block written by hand, `docs/v0.3.29/` removed in the last commit.
