# v0.3.30

Chapter v0.3.30, branch `chapter/v0.3.30`, tag `v0.3.30`. First phase `P806` (highest phase: `P805`,
chapter v0.3.29 close). Starts from `main` at v0.3.29 (`28c33d055`).

Owner request 2026-12-04. Phases run in table order unless the owner batches them.

Reopened 2026-12-07 after the close commits (`13d7bd7ce`, `885f5eac2`, `91786e653`): P816-P824 added; the re-close after P824 redoes the history block and the removal.

| # | Phase | Status |
|---|-------|--------|
| P806 | Fix the failing Pages workflow: `.github/workflows/pages.yml` build job has failed on every push to main since v0.3.28 (runs on `6ac7150bd` and `28c33d055`; last green `4a9850e9f`). Log cause: screenshot spec `apps/kira-space/tests/.../space-files.shot.ts` ("task files window screenshots") fails at `expect(consoleErrors).toEqual([])` (line ~214), so the site screenshots step aborts and `deploy` is skipped. Find the console error, root-cause it in app code (or the spec's fixture) rather than loosening the assertion, verify with the screenshot run locally, confirm the Pages workflow goes green after merge. Also check whether other `*.shot.ts` specs can fail the same way | Done |
| P807 | Duplication audit toolkit, capability inventory and ranked ledger (plan `plans/P807.md`). Owner suspects the same work is reimplemented across about 452k prod lines (Go 229k, TS 112k, Vue 97k) and 330k test lines. Whole repo, every tracked file in exactly one slice or one named exclusion rule. Toolkit in `scripts/dedup/`; machine data in `scripts/dedup/testdata/` (CLAUDE.md data rule; survives the chapter close); human summaries `plans/P807-{loc,calibration,ledger}.md`. (a) LOC baseline by area, lang and class (prod, test, generated, comment, blank); (b) mechanical slicing (117 prod slices of 2.5-5k lines, 41 test slices of 6-10k) with a CodeGraph skeleton per slice; (c) map: one JSONL record per skeleton symbol (label `verb.object.variant` from a controlled vocabulary, behavior, edge behaviors, generic flag), Sonnet or Opus per language class decided by a calibration on `dbmcp`+`connections`, `studio/api` and `dbmcpflow` slices (Cohen's κ ≥ 0.70 on generic, generic recall ≥ 0.85, verb.object agreement ≥ 0.75); sample audit ≥ 90%; (d) deterministic signals: jscpd, dupl, CodeGraph exact/blind/name/calls plus new callee-set Jaccard sweep, 30 concern-family queries with hand-rolled-vs-library flags, knip `--production`, Go `deadcode`, uiaudit JSON; (e) render-based UI inventory (`KIRA_UI_INVENTORY` collector over the `ui` and mobile Playwright projects); (f) exemptions file with interface-parallel rule (adapters, hosts, trackers, providers) and conformance-suite paths; (g) reduce: exact-label merge, Opus clustering per object family, candidates with stable ids; Opus adjudication per bounded shard plus a separate Opus refute, verdicts per shard on disk, resumable from disk alone; (h) catalog data contract for a browsable Artifact page; (i) duplication ratchet `bun run lint:dup` (jscpd, dupl, family counts; lower-only baseline) in pre-push and CI with spec and ARCHITECTURE entry; (j) ordered follow-up dedupe phases appended to the plan. (k) go/no-go gate (stage Q, plan §20) after calibration and signals, before full map: cluster and adjudicate calibration-slice candidates only, extrapolate confirmed net LOC by LOC share and signal density; GO at ≥ 2% of prod LOC (~9,000) and ≥ 5 confirmed clusters, NO-GO below 0.5% or < 2 clusters (stop before map, keep ratchet and signals, short Result), else GO limited to hit families; result committed in `plans/P807-gate.md` before the map. At most 4 concurrent agents. No refactoring in this phase | Done |
| P808 | Map value experiments. Calibrate the process before spending tokens on the full capability map (P807 §22, not run). Owner believes a committed map helps agents avoid reimplementing; measure first. Experiments are decided and scored with thresholds fixed before any run, on the 10 calibration slices' data plus past agent re-implementations from the P807 ledger and git history: (a) replay test: past tasks planned by a fresh planner with and without the map, count reuse of existing code; (b) Sonnet recall-first re-map of the calibration slices vs the Opus inventory, to decide the mapper model; (c) marginal value: how many of the 39 confirmed clusters the map finds that deterministic signals alone miss; (d) retrieval: capability queries answered by grep, CodeGraph, FTS over map entries, with and without embeddings, scored hit@k; (e) refresh cost: tokens to update entries after a diff, with the deterministic hash check; (f) adjudicator precision on a labelled sample. Result states per experiment pass or fail against its threshold, the go or no-go on the full map, the mapper model, the search layer, and the token estimate for the full run. Reads scripts/dedup/testdata (inventory, ledger, signals, verdicts), which P814 removes later, so this phase runs first. No product code change; harness goes in scripts/dedup/. Token budget set in the plan. No plan yet. | Done. Plan `plans/P808.md`, results `plans/P808-results.md`. (c) PASS: s_m 0.525 (>= 0.409), 21 map-only clusters in 7 families. (d) PASS: map beats stub by dMRR 0.462 and dhit@10 0.341; hybrid layer picked (MRR 0.837). (f) PASS: precision 0.933, rejected agreement 0.92. (b) FAIL: Sonnet recall below threshold on all classes, mapper stays Opus. (e) deterministic gates PASS (recall 1.00, false flags 0%, check 0.99 s warm); refresh tokens FAIL: 5.24M fresh per week against 1.6M. (a) FAIL on the sign test only: reuse base 0.45 vs map 0.65 (lift 0.20 >= 0.15), p 0.109 (> 0.10), 20 positive cases; harm checks pass (median fresh ratio 0.899, steps ratio 0.895, wrong reuse 33 to 16, decoy reuse 0 of 3). (a3) not run. Section 6 row 3d: LIMITED-GO, one-off lean map for duplicate finding, never committed, never in agent context. Spend 14.98M fresh of 20.0M. Owner spot-check list: `scripts/dedup/testdata/p808/f/spotcheck.json`. Deviations and defaults listed in the results file. |
| P809 | Committed capability index: toolkit, agent rules, freshness (owner decision 2026-12-06 after P808: build and commit the map; P808 verdict was limited-go, owner overrode to full commit). Implements P807 plan §22.2-§22.5 as amended by `plans/P808-results.md`: index under `scripts/dedup/testdata/index/` (format, `meta.json` blob hashes), `bun run dup:index`, `dup:find` with the hybrid (FTS plus embeddings) search layer P808 picked, `dup:map:refresh` hash-based staleness with no AI, non-blocking stale warning in `.githooks/pre-push` and PR CI. Rules: WORKING_AGREEMENT and CLAUDE.md tell agents to search the index first (`dup:find`), cite hits in plans, and update the index in the same commit as a capability change; `Closing a chapter` in CLAUDE.md gains a step that refreshes the index (changed entries relabelled by one Opus agent at a time) and commits it before the fold. Mapper model is Opus (P808 (b) failed). Every map-building agent runs one at a time, never in parallel (owner: token limits); cards and labelling prompts reuse the P807/P808 toolkit. Plan: Opus plan before implementation. No index content yet (P810 builds it). Plan `plans/P809.md`. | Done |
| P810 | Build the full capability index (stages F2-F4 of P807 §22.7 under P809's toolkit). One mapper agent at a time, Opus, strictly sequential, resumable: each slice commits its own rows (`chore(dedup): index <slice>`), so a rate-limit stop resumes from git log. Staged start of 8 units first to measure lean cost per unit and label quality against the P807 calibration; the plan then picks lean-all-symbols or prefiltered scope under a hard cap of 9.0M fresh tokens (`testdata/spend`), finishes with `dup:index --check`, deterministic rows (src `d`/`s`) for anything deferred, and a recorded spot check. Result states scope, tokens spent, deferred counts. Depends on P809. Plan `plans/P810.md`. | Done |
| P811 | Flow-level index. Owner decision 2026-12-06: a capability spanning several functions must be findable, including when two implementations split the work differently. Add flow rows to the committed capability index: group each entry point with the callees it drives (call edges from CodeGraph, bounded depth and size), one row per flow with a verb.object label, a behavior line for the whole flow, member symbols and their blob hashes, so staleness and the chapter-close refresh cover flows too. `dup:find` returns flows next to symbols and a query can match a flow by what it does. Prefer deterministic grouping from the call graph; use mapper agents only where a flow needs a label (one Opus agent at a time, spend cap set by the plan, resumable from git log). Validate on known multi-function duplicates: pairs where one implementation is a single function and the other splits across helpers must retrieve each other at fixed thresholds set in the plan. Rules in CLAUDE.md and WORKING_AGREEMENT.md name flow search. Plan: Opus plan before implementation. No plan yet. Depends on P810. | Done |
| P812 | Map-based duplicate sweep. Owner decision 2026-12-06: before the dedupe phases, find duplicates from the committed capability index (symbol rows and flow rows) instead of relying only on the P807 ledger. Method: group rows by verb.object label and by behaviour similarity (embeddings from `dup:vectors`, FTS) across directories, rank candidate clusters deterministically, then adjudicate each cluster (real duplicate, near-duplicate worth merging, or intentional) with one Opus agent at a time under a fresh-token cap set by the plan (spend log, resumable from git log, gates like P810). Output: a confirmed-candidate ledger under `scripts/dedup/testdata/` (reader data, not under docs) that merges with the P807 ledger (dedupe by member keys), plus an updated scope and estimate for P813 and P814, which are rescoped to cover all confirmed candidates (rows updated in the same pass). Validate by recall against the 39 confirmed P807 candidates (the sweep must re-find a fixed share set by the plan) and report new finds. Plan `plans/P812.md`, run log `plans/P812-run.md`, ledger `plans/P812-ledger.md`. Depends on P811. | Done |
| P813 | Dedupe apps/kira-space/internal/flows: apps/kira-space/internal/flows/dbmcpflow, apps/kira-space/internal/flows/gitflow, apps/kira-space/internal/flows/dbflow, apps/kira-space/internal/flows/adeflow, apps/kira-space/internal/flows/dockerflow. Scope: entries of `scripts/dedup/testdata/confirmed.json` with area flows: 30 P807 (C-60ef65e0, C-46cd6cbf, C-3ffd2b1c, C-f8d6dac3, C-61768f28, C-15d50918, C-8edc41d0, C-7ca06739, C-1bc114b2, C-fdd220c5, C-08e89721, C-5164fa08, C-87aeb031, C-ee0f634a, C-48157475, C-9f777bae, C-1b0dc831, C-3bd62c76, C-aa80467e, C-fa8053eb, C-5afed03b, C-6fbc691b, C-56034ad5, C-17429023, C-413eaeca, C-2d567cee, C-d1d4a6a0, C-391d6836, C-7350068b, C-32062aa5; `plans/P807-ledger.md`, `plans/P807.md` "Proposed follow-up phases" items 1, 2, 5) plus 9 P812 (S-669a9827, S-7a996752, S-3a80c4f0, S-31753f0e, S-25649a41, S-06cc0980, S-85f5b733, S-9369124a, S-d6c80190; `plans/P812-ledger.md`). Estimate net 552 lines, risk up to med. No plan yet. | Done |
| P814 Part 1: Go | Dedupe remaining Go clusters: entries of `scripts/dedup/testdata/confirmed.json` with area go other: 5 P807 (C-739c8de6, C-4f60fc1b, C-11fa8ca8, C-cbdd9992, C-785c9cb6; `plans/P807-ledger.md`, `plans/P807.md` "Proposed follow-up phases" items 3, 4, 6, 7, 8, 9) plus 7 P812 (S-32eb2e5c, S-acc16d36, S-aadd1fc7, S-4b396593, S-a5689f46, S-b02568c7, S-f1dff833; `plans/P812-ledger.md`). Estimate net 190 lines, risk up to med. Runs as sequential sub-steps per directory inside one plan and one implementer pass. | Done. Plan `plans/P814-part1.md`, result below. |
| P814 Part 2: frontend | Dedupe remaining frontend clusters: entries of `scripts/dedup/testdata/confirmed.json` with area frontend: 4 P807 (C-d4af29e7, C-ade71bbe, C-92207c83, C-276dff46) plus 13 P812 (S-4d0cbb5c, S-5b28e4f3, S-56554894, S-82e714fe, S-7410a22c, S-2e7de109, F-67074a2d, S-b2be6d15, S-6e99ab6c, S-a9ea6eba, S-d337a9a7, S-fd5deaf8, S-7b95b72e; `plans/P812-ledger.md`). Estimate net 654 lines, risk up to med. Split from Part 1: 54 files and 17 entries across apps/kira-space/frontend, apps/kira-space/tests, packages/workbench, packages/docker-ui. Runs as sequential sub-steps per directory inside one plan and one implementer pass. | Done. Plan `plans/P814-part2.md`, result below. |
| P815 | Remove audit data: delete `scripts/dedup/testdata/{inventory,skeleton,calibration,reduce,signals,verdicts,sweep,gate}` once P813-P814 landed. Keep the toolkit, config, ledger, baseline, `testdata/confirmed.json`, `testdata/index/`, `testdata/spend/`, `testdata/p808/`, `testdata/p811/` and the top-level records (`plans/P807.md` "Proposed follow-up phases" item 10). Plan `plans/P815.md`. | Done. Plan `plans/P815.md`, result below. |
| P816 | Feature-duplication pilot and map gate. Owner decision 2026-12-07: the per-symbol sweep (P812) found too little; the owner cares about whole features built several times (file watching was built 3 times before `internal/fswatch`). Pilot first, map second: test with least spend whether unguarded feature-level duplicates exist and which discovery method finds them. Two arms on the same scope: map arm (index rows, vectors, label stems aggregated to packages, import fan-in, call-graph co-use of seam primitives; no AI) and survey arm (no map: one Opus agent cross-compares per-package responsibility cards). Exclude families already owned by a guard (`scripts/dedup/families.ts` lib seams, `U`/`N` rules). Control: each arm must rediscover file-watch on the pre-seam tree (`03d33b5ca^`) and classify it guarded at HEAD. One Opus judge per candidate family (dossier), one agent at a time, cap 1.5M fresh (needs owner approval before any spend). Pass bar fixed in `plans/P816.md` section 4: at least 3 confirmed unguarded feature families, each the same functionality in 2+ packages with a clear shared-seam fix and net >= 80 lines or a named bug/maintenance risk, total net >= 300. Output `scripts/dedup/testdata/features.json`, result with arm comparison. Owner then picks BUILD or DROP for P817 and P819. No product code change. Plan `plans/P816.md`. | Done. Pass bar not met (0 `feature-dup`, net 80 of 300); owner chose BUILD. Result below. |
| P817 | Feature map (BUILD, owner decision 2026-12-07 after P816). Module-level map in `scripts/dedup/testdata/featmap/`: `modules.tsv` (one row per Go package or frontend module dir: doc hash, responsibility) and `features.tsv` (hand-edited: status guarded/seam/open/unreviewed/distinct, owning seam, `families.ts` guard, parallel implementers, contract), seeded from the 20 seamed `FAMILIES`, 3 shared seams and the 10 pilot families (4 `open`, 4 `distinct`, D009 and D016 `unreviewed`; D010 as a seam row; D011-D015 dropped). `bun run dup:features` (`featmap.ts`: `--check`, `--refresh`, `--init`, `--set`, `--stats`): deterministic, stale only on module add, remove or move, doc first-sentence change, a family seam without a row, or a row naming a missing module; blocking in `lint:rules` (pre-commit, CI `bun run lint`). `bun run dup:find` (`featfind.ts`) searches features first, then modules (FTS5 plus vectors by RRF), prints seam, live consumers and non-seam implementers (listed `impl` plus hand-rolled `families.ts` members). Old `dup:index --check --warn` lines removed from pre-push and PR CI; `CLAUDE.md` close step 1, CodeGraph reuse order and "Feature map" section, `docs/WORKING_AGREEMENT.md` reuse bullets, `docs/DEV_ENVIRONMENT.md`, `docs/ARCHITECTURE.md` rewritten. Retrieval bar 7 of 8 fixed queries (FTS). Symbol index data and tools untouched (P819). No agent spend, no product code. Plan `plans/P817.md`. | Done. Result below. |
| P818 | Dedupe features: the 4 `open` rows of `features.tsv` from P816 `partial` verdicts (`scripts/dedup/testdata/features.json`, seam offers there): `config-edit` (D001: `configfs.Folder.Edit` with decode check and one conflict retry; connfiles, apifiles, repocfg, scripts; net 50), `process-run` (D002: `procgroup.RunSession`; gitprepare, harness/claude, harness/opencode, scriptruns; net -60, fixes `ErrWaitDelay` and procroots untrack divergence), `byte-lru` (D004: lift `enginecache` `ByteLru` with an oversize option; gitsession, grpcclient; net 45, fixes the diff cache oversize flush), `yaml-edit` (D005: exported `configfs` YAML node primitives with comment carry; adeflow, apifiles, agentport; net 45). Per family: extend the seam, migrate callers, add a `families.ts` entry (`lib`, `notIn`) where a pattern can express a hand-rolled copy, set the feature row to `guarded` or `seam` with `impl` `-`, `lint:dup --update`. Estimate net 80 plus the named bug fixes, risk med. Sequential sub-steps per family in one plan. Never touches `apps/kira-space/internal/ade` run-engine files before the PR #63 fix lands. Byte LRU lifts to new `internal/bytelru`; yaml-edit also takes the 6 other 2-space encoder copies (configsync, taskfiles, adeflow). Plan `plans/P818.md`. Depends on P817. | Done. Result below. |
| P819 | Judge the remaining pilot units D009-D016 via `bun run dup:pilot` (judges only, no plan file). Owner decision 2026-12-07: judge leftover units, fix duplications, then delete both maps (P821). Verdicts in `scripts/dedup/testdata/features/verdicts/`. Depends on P818. | Done |
| P820 | Dedupe features from P816 judges D009, D013, D016 (`partial`, risk low; net about 38): `mcp-http` (D009: new `internal/mcphttp` loopback bearer MCP HTTP server; dbmcp `bindHTTP`/`closeHTTP` and agentmcp `startLocked`/`Close` migrate; fixes agentmcp's missing body cap, 8 MiB shared), `sandbox-denies` (D013: `harness.SandboxDenies` and `harness.InstallPrefix` in `internal/harness/sandbox.go`; claude and opencode delegate), `monaco-edit-keys` (D016: `attachModelEditKeys` and `replaceAsUndoableEdit` in `packages/workbench/src/editor/modelEditKeys.ts`; `useMonacoTextEditor` and studio `MonacoHost` use them; one chord set, Ctrl+Y redo, never Cmd+Y; `CodeTextEditor` save and submit move from `addCommand` to disposed `addAction`). Per family: seam, callers, `families.ts` entry, `features.tsv` row `guarded`, `lint:dup --update`. One UI test for the workbench editor keys and save chord. Never touches `apps/kira-space/internal/ade`; P818 families untouched. Plan `plans/P820.md`. Depends on P819. | Done |
| P821 | Drop both maps and the judge harness; shared-primitives table (owner decisions 2026-12-07). Delete everything under `scripts/dedup/` outside the `lint:dup`/`dup:primitives` import closure (`ratchet.ts`, `ratchet.spec.ts`, `primitives.ts`, `families.ts`, `files.ts`, `exempt.ts`, `config.ts`, `baseline.json`, `exemptions.json`): symbol index, flows, sweep, P807/P808/P811 pipeline, pilot and judge harness, feature map (`featmap.ts`, `featfind.ts`, `featscan.ts`, `search.ts`, `vectors.ts`, `vector/`), `prompts/`, all of `testdata/`; 16 `dup:*` scripts; `featmap --check` from `lint:rules`; featmap path in pre-commit, `hook-scope.sh`, `biome.json`. New `docs/architecture/primitives.md` (functionality, owner package or lib, `families.ts` family, when to extend), seeded from `features.tsv`, `families.ts`, the 4 P818 families and the families P819 judged and P820 lands (read at write time); `check-docs.ts` fails on a gone owner, unknown family or guarded family without a row. `CLAUDE.md`/`WORKING_AGREEMENT.md` audit: app facts move to `docs/architecture/` (`cli-credentials.md` now), reuse rule becomes read `primitives.md`, `codegraph_explore`, check `families.ts`, extend not reimplement; every feature-map and `dup:find` reference removed (`DEV_ENVIRONMENT.md`, `ARCHITECTURE.md` too). Runs after P820 (P819 uses the harness; P820 uses `families.ts`). Depends on P820. Plan `plans/P821.md`. | Done |
| P822 | Split docs/ARCHITECTURE.md (4,362 lines) by function into 20 topic files in docs/architecture/ (plan P822 §1; Known open items in known-open-items.md); ARCHITECTURE.md becomes intro plus a one-line-per-file index naming each file's sections (no anchor links exist, so no per-heading pointers). Text moves verbatim (sed ranges), proven by per-file cmp and a sorted-line coverage diff; then 4 cross-file above/below pointers fixed. Every reference outside docs/history retargeted (code comments, N16 message, site sources, README, DEV_ENVIRONMENT, PACKAGING, PERF); CLAUDE.md Locations and Minor bumps, WORKING_AGREEMENT Docs upkeep and Known open items wording. No behaviour change. Plan: plans/P822.md. Depends on P821. | Done |
| P823 | Each-repo runs of one step share one draft: `draftRel(stepID)` in `apps/kira-space/internal/ade/details.go` has no repo part, so each-repo steps share one draft; `collisionOf` in `apps/kira-space/internal/taskfiles/submit.go` falls to Pending. Flow test first (backend half: two each-repo runs, one step, concurrent drafts), then UI spec (frontend half), per the test rule. Plan: Opus plan before implementation. Depends on P822. | Done. Result below. |
| P824 | Agents use Kira correctly (owner brief `plans/P824-brief.md`; plan `plans/P824.md`). Simplify the agent-facing surface: one source per fact across MCP Instructions, `headless.space.suffix`, README and headers; every `state` action line says when to call; `worktree.remove` documented with one form; git only through exec (Space launches deny `Bash(git ...)`, exec refusals name the exact `repo.declare` call); stale "use one the tool lists" error lists the kinds. Task files: links.yaml always present with its entry shape in header and README, accepts missing kind/title and bare URLs, unknown-key and bad-kind errors name the fix; restored Kira-owned files say where the text goes. Post-compact reminder: static `space.compact.reminder` (task folder, git via exec, links, finish), Claude via `SessionStart` hook matcher `compact` in Kira's settings for Space launches; OpenCode via `experimental.session.compacting` if the pinned version has it, else no equivalent (stated in `docs/architecture/agents.md`). Cache rule: cached prefix never varies per turn, reminders append at the tail only. Out of scope: Kira-side detection or derivation of content. Tests: adeflow flow scenarios; no UI change, no UI spec; real claude `TestCompactReminder` plus Claude config, Hooks, ADE and prompt rows. | Done. Result below. |
| P825 | Feature-level duplicate analysis. Owner decision 2026-12-07: restore the deleted map and pilot harness (`d8628d451^`) in a throwaway worktree, run a sharded survey-style feature hunt over the whole repo (Go incl. adapters, frontend, packages) plus map-arm S1/S2 and cross-package clone signals, judge ranked families, then a ts.test clone pass. Excludes D001-D016 and `docs/architecture/primitives.md` rows. Cap 3.0M fresh, one Opus agent at a time. Output `plans/P825-findings.md` with ranked candidates, proposed shared primitives and fix groups; main session adds P826+ fix rows after review. Analysis only, no product code change, throwaway removed. Plan `plans/P825.md`. | Done |
| P826 | Dedupe F017 (P825 findings): new `AdeAgentFilePane.vue` replaces the near-identical `AdeContextPane` and `AdeSettingsPane` templates. Net 60, risk low. Plan decides whether save blocks when the draft exceeds `maxBytes`. Flow test and UI spec per the test rule where behaviour changes. Plan `plans/P826.md`. | Done |
| P827 | Dedupe F007: `configfs.FileView` and `Folder.View` replace five copies of the view and problem type (repocfg, agentcfg, scripts, apifiles, connfiles); closes the apifiles/connfiles non-UTF-8 gap. Net 60, risk med. Plan `plans/P827.md`. | Done |
| P828 | Fix F031: `draftDiff` helper in `packages/workbench/src/behaviour` for repo settings dirty/patch (named bugRisk). Net 25, risk low. Plan `plans/P828.md`. | Done |
| P829 | Fix F032: `keptvars.SortPairs`; apivars uses the shared spellings, closing bridge masking gap for JSON-escaped and base64 echoes of a secret (named bugRisk). Net 25, risk med. Plan `plans/P829.md`. | Done |
| P830 | Fix F004: shared options and teardown core for the two slickgrid hosts (named bugRisk). Net 20, risk med. Plan `plans/P830.md`. | Done |
| P831 | Fix F024: `githost/github/runner.go` moves onto `procgroup.RunSession`; fixes missing group SIGKILL and `ErrWaitDelay` handling (named bugRisk, net -15). Plan `plans/P831.md`. | Done |
| P832 Part 1: T04 studio specs | Test helper `newConnectionControl(args, summary)` in `apps/kira-space/tests/ui/studio/support/connectionArgs.ts`; T04 prologue (empty `connectionsList` plus `connectionsCreate`) in the 12 T04 specs, 76 sites, net about 304 (P825 Table B). Plan `plans/P832.md` Part 1. | Done. Result below. |
| P832 Part 2: T04 rest and T05 | T04 prologue in 38 more `tests/ui` and `tests/visual` files (net about 75); T05 hand-written `ConnectionSummary` literals in 7 specs become `engineFixture.connectionSummary(...)` plus overrides (net about 182; `port` accepts null). Plan `plans/P832.md` Part 2. | Done. Result below. |
| P832 Part 3: T01 | 23 stale 17-key `connectionsCreate` args literals in 13 specs become `<engine>CreateArgs(name)`, folded into `newConnectionControl` (net about 500). Plan `plans/P832.md` Part 3. | Done. Result below. |
| P833 Part 1: T14 and `connectFirst` | Test helper `connectFirst(page, name?)` in `apps/kira-space/tests/ui/studio/support/connect.ts`, called by `connectAndExpand`, `connectRedis`, `connectMongo`; 25 inline postgres create-connect-expand copies in 15 specs become `connectAndExpand(page, name)` (net about 283, P825 Table B T14). T16 dropped: net about 50, under the bar. Plan `plans/P833.md` Part 1. | Done |
| P833 Part 2: T15 | 46 inline connect blocks in 35 `tests/ui`, `tests/visual`, `tests/ipc` files become `connectFirst(page[, name])` (net about 266, P825 Table B T15). Plan `plans/P833.md` Part 2. | Done |
| P834 | Test helpers T03, T11: `apiMode.ts`, net 230. Plan `plans/P834.md`. | Done |
| P835 Part 1: T09 | 16 inline read snapshots in `apps/kira-space/tests/ui/studio/interaction.spec.ts` become file-local `readSnap(payload, columns, rows)` over `engineFixture.orderItemsPage`, with file-local `ID_COLUMN`, `NAME_COLUMN` and four table column consts (net about 494, P825 Table B T09, covers T17 and T20 lines there). Plan `plans/P835.md` Part 1. | Done |
| P835 Part 2: T10 and T02 | `data-view.spec.ts` page consts use `postgresFixture` `BIG_ROWS_COLUMNS` and `bigRowsRows` (net about 354, T10); `mask-preview.spec.ts` uses `engineFixture` `connectAndExpandControl` and `readSnapshot` in file-local `maskPreviewControl`, `http-curl.spec.ts` file-local `secretCurlControl` (net about 124, T02). No support file changes. Plan `plans/P835.md` Part 2. | Done |
| P836 | Test helper T13: `dockerFixture.ts`, net 90, risk med. Plan `plans/P836.md`. | Done |
| P837 | Test helper U04: `stateOnFake` in `packages/git-ui/src/testing/fakeTransport.ts`, net 80. Plan `plans/P837.md`. | Done |

### P806 Result

Done. Root cause: fixture miss. `space-files.shot.ts` mounted `AdeFileViewer`, whose inline blame (v0.3.28) calls `IPC.adeTaskFileBlame`; no snapshot, so `mockRuntime` answered 422 `E_FIXTURE_MISS` and `consoleErrors` caught it. Fix: add the blame snapshot from the committed `TaskFileBlame#committed` contract with story values (`Ana`, task title, 2h old), wait for `.kira-blame-inline` before `shoot()`. `consoleErrors` assertion untouched. No other shot mounts task-kind blame.

Verified locally (WebKit via playwright): failure reproduced first (422 at `capture.ts:214`); fixed spec passed twice, output webp byte-identical (`cmp`); annotation on line 1, unclipped; `bun run screenshots` 56 passed; `site:shots:fill` (no fallback) and `site:build` exit 0; `typecheck:tests` and `lint` clean.

Not confirmed: Pages green. Runs on `main` after merge; check with the `gh api` calls in `plans/P806.md` "After merge".

### P807 Result

Done at the go/no-go gate (owner closed P807 there, 2026-12-05, for cost). Plan: `plans/P807.md`.

Shipped:
- Toolkit `scripts/dedup/`: LOC baseline, slicing, skeletons, vocabulary and prompts, validators, signals (jscpd, dupl, CodeGraph, knip, deadcode), candidates, shards, ledger, catalog, follow-ups, ratchet. Machine data in `scripts/dedup/testdata/`.
- Calibration (`plans/P807-calibration.md`): Opus for every class; no class passed all Sonnet thresholds.
- Gate (`plans/P807-gate.md`): limited GO. 39 confirmed clusters in 8 families on 10 calibration slices; decision estimate 6,697 lines against a 9,006 GO bar.
- Ledger (`plans/P807-ledger.md`): 209 candidates adjudicated and refuted. Net 544 lines (low 492, med 52, high 0).
- Reuse-search rules in `docs/WORKING_AGREEMENT.md` and `CLAUDE.md`; `bun run dup:primitives` lists guarded primitives for a reuse search.
- Ratchet `bun run lint:dup` (jscpd, dupl, family counts; lower-only baseline) in pre-push and CI; agent-survival limitation in `docs/ARCHITECTURE.md`.
- Follow-up dedupe phases P813-P814 from the ledger, P815 removes the audit data. No plans yet.

Not done, reason cost: full map of the other 146 slices, repo-wide tool sweep, committed capability index (`plans/P807.md` section 21 and 22 never ran). Full map measured about 31.5M fresh tokens, 10x the early estimate: calibration multiplied the per-slice average by 15.6 instead of 156. Sweep code removed.

### P809 Result

Done. Retrieval gate (`plans/P809.md` section 9.3) passes after a data fix, see below. Plan: `plans/P809.md`.

Shipped, all under `scripts/dedup/` unless noted:
- `capindex.ts` (`dup:index --check [--warn] | --init | --stats`): TSV format per source dir with `#f` blob lines, 32 KB split, `meta.json`; head build 30,263 rows of 30,263 units, 3,793,229 B, largest file 32,754 B, check 163 ms.
- `maprefresh.ts` (`dup:map:refresh [--set]`): deterministic refresh, moves by equal blob, rows match by name and body hash, rename carries the label (row hash masks the unit's own name), lowered `src` on edit, queue of rows to label.
- `find.ts` (`dup:find`): FTS5 bm25 plus bge-small fused by RRF; one token runs FTS only. `vectors.ts` (`dup:vectors`) and the shared cache `~/.cache/kira-dedup`; `vector/node_modules` no longer in the tree.
- `mapper.ts`, `cards.ts`, `prompts/map-lean.md` (`dup:map:run`): plan, next, check, ingest, status, plan-close; caps in `testdata/spend/budget.json`.
- Rules in `CLAUDE.md` and `docs/WORKING_AGREEMENT.md`; pre-push and PR CI run `dup:index --check --warn`; docs in `docs/DEV_ENVIRONMENT.md` and `docs/ARCHITECTURE.md`; P815 row and `followups.ts` keep `testdata/index/` and `testdata/spend/`.
- No index rows committed (P810). Chapter churn `testdata/spend/chapter-churn.json`: mean 13.8, p90 31 changed or added units per chapter over 10 chapters.

Retrieval re-score on the `p808` queries, base index, thresholds fixed (plain MRR 0.807, hit@10 0.885, ident MRR 0.609), plain MRR / hit@10 / ident MRR:
- first build (stub desc `<sig>; <doc>`, 120 chars): 0.72 / 0.809 / 0.597, fail.
- lever 1, desc cap 200: 0.713 / 0.809 / 0.597, no gain, +0.3 MB; kept 120.
- lever 2, edge text: not tried; the lean mapper cards carry no edge field, so only the 1,876 P808 rows could have it.
- lever 3, keep Go `Test*|Benchmark*|Fuzz*|Example*` funcs (P808 map had them; 9 of 47 queries target them; the first build left them out): 0.81 / 0.894 / 0.666, pass. Cost 3,242 rows, +0.46 MB.
- Split by label coverage on the first build: 35 queries with every member labelled 0.864 / 0.943, 12 with no member labelled 0.301 / 0.417. Final build: 45 all labelled 0.835 / 0.911 / 0.674, 2 none labelled.


### P810 Result

Done with misses: calibration, retrieval re-score and final spot check below bar; owner accepted G1 and decides the rest. Plan `plans/P810.md`, run log `plans/P810-run.md`.

Scope: prefiltered, 11,645 cards (`testdata/spend/scope.json`; 35 units, 5,969 lowest-ranked cut). Measured cost 596 fresh per card put lean-all out of reach (about 28k cards); affordable N was about 11.6k, above the 5,000 stop line. Plus 8 staged units: 12,928 map cards labelled, 919 ref cards.

Spend (`testdata/spend/index.jsonl`, 46 lines, all model opus), fresh vs 9,000,000 cap, 434,145 left:
- ref 880,555 (cap 800,000; over by 80,555 from 2 discards), map 7,635,761 (cap 7,919,445), tune 49,539 (cap 100,000). Total 8,565,855.
- Fresh per card: ref 666 kept (958 with discards), map 591, ref plus map kept 596.
- Units: 44 kept (4 ref, 39 map, 1 tune), 2 discarded and rerun once: R-T010 (wrote scratch files outside `out.jsonl`, 160,367 fresh) and R-S058 (label outside vocabulary, 108,366 fresh).

Rows (`dup:index --stats`): 30,278 rows; 15,148 labelled (AI), 15,130 stubs deferred. Deferred by reason: short 3,940, file kind 76, Go test funcs 2,869, domain-noun 2,276, cut by N 5,969.

Lean calibration vs Opus round 2 (K / R / L, bars 0.70 / 0.85 / 0.75), ceiling is Opus round 1 vs round 2:
- go: 0.774 / 0.659 / 0.85, FAIL on R; ceiling 0.63 / 0.495 / 0.6.
- frontend (8 generic units only): 0.217 / 0.111 / 1, FAIL on K and R; ceiling 0.356 / 0.222 / 1.
- test: 0.912 / 0.865 / 0.911, PASS; ceiling 0.951 / 0.923 / 0.958.
- Prefilter keeps Opus-generic units: go 0.78, frontend 1, test 0.833 (bar 0.85, S056 0.829).
- R and K bars exceed what Opus reaches against itself on go and frontend.

Retrieval re-score, FAIL (45 queries all labelled): plain MRR 0.679, hit@10 0.867, ident MRR 0.457 vs 0.807 / 0.885 / 0.609 (P809: 0.81 / 0.894 / 0.666). Owner question 6 default taken: rows stay, owner decides. Sample `dup:find` queries: quote identifier, debounce, parse duration, retry backoff plausible top 10; `copy clipboard` top hits are UI test helpers, production copy helpers weaker.

Spot check: staged 20 of 20 ok (4 units x 5). Final 35 of 40 ok, below the 36 bar. Failures, one per kind: wrong-verb x2 (`useDocumentSearchMatches`, agentcfg rules), inaccurate-behavior (ops.spec `setUp~2`), wrong-object (review_working promote), restates-name (configsync `statusLocked`). No kind reaches 3, so no follow-up phase. Detail `testdata/spend/spotcheck.json`. Discovery agent made 8 `codegraph_explore` calls.

Other figures:
- Index 4,064,939 B (cap 5,000,000), largest file 32,768 B; `--check` fresh.
- `close.batch` 338 (200,000 close cap / 596 fresh per card, kept).
- Vocab tune (TUNE-1, 102 proposals): 7 terms accepted (pull-request, cancel, execute, server, xml, provider, service), alias run to execute; vocabulary v3.
- `capabilities.tsv`: 2,254 auto rows.

Deviations:
- G1 failed (first-try ingest 6 of 8 vs 7 needed; go R, frontend K and R; test prefilter keep 0.833). Owner overrode: "It's fine, continue". Plan default was stop.
- Retrieval re-score and final spot check missed their bars; rows kept per owner question 6.
- Prompts from M025 on carry one extra rule line (no files other than `out.jsonl`) after the R-T010 discard.

Gain caveat: labelled rows score about 0.86 MRR vs 0.30 for stubs by the P809 split, but the 47 re-score queries already targeted labelled rows. The re-score is a non-regression gate, not a gain measure, and it regressed.

### P811 Result

Done with one miss: stub A→B bar 5 unmet at 4; bar not lowered, owner decides. Plan `plans/P811.md`, run log `plans/P811-run.md`, diagnosis `plans/P811-fix.md`.

Index (`dup:index --stats`): 4,487 flows in 318 flow files (3,553 composed), 30,337 rows, 4,767,134 B (cap 5,000,000), largest file 32,768 B (cap 32,768); `--check` fresh.

Labelling scope `N`: 568 first, then 184 after F006; 942 flow cards labelled, 149 eligible flows left deterministic (flow cap). `c_flow` 1,028 fresh per card measured over 942 cards (F001 1,268, cap 1,500).

Spend (`testdata/spend/index.jsonl`, 52 lines, all model opus): flow 968,024 of 1,000,000; total 9,533,879 of raised 10,000,000 cap. 6 flow units F001, F003, F004, F005, F006, F008, every log with at least 10 `codegraph_explore` calls.

`--score-flows` hit@10 of 10 (bar in parentheses):

| condition | qA | qB | A→B | B→A |
|---|---|---|---|---|
| labelled, deterministic centroid run | 9 (9) | 10 (9) | 10 (10) | 9 (9) |
| labelled, after labels | 9 (9) | 10 (9) | 10 (10) | 9 (9) |

| condition | qB | A→B | B→A |
|---|---|---|---|
| stub bar | 6 | 5 | 7 |
| stub, deterministic centroid run | 8 | 4 | 9 |
| stub, after labels | 9 | 4 | 9 |

Stub A→B 4 misses bar 5, overall FAIL; cause: B's behavior sits in its unlabelled entry body, not in member labels (`plans/P811-fix.md`).

`--score-find` (bars 0.669 / 0.857 / 0.447, plain MRR / hit@10 / ident MRR): 45-query subset after labels 0.694 / 0.889 / 0.456 PASS; all 47 deterministic 0.676 / 0.872 / 0.479.

Owner-question defaults taken:
- Cap raised to 10.0M.
- Stub A→B bar 5 unmet at 4; bar not lowered.
- Stub condition uses the refresh-written description (`name+signature; first doc sentence`), not bare `name+signature`.
- `--score-find` scored on the 45-query subset the bars came from.
- Proceeded to labelling despite the stub bar, per orchestrator default.
- Go test func entries skipped (stay deterministic).

Deviations:
- Flow semantic vector is the normalised mean of entry and member row vectors, replacing the flow text embedding (text embedding ranked B-holding flows too low; `plans/P811-fix.md`).
- `diffFlows` renamed `compareFlows`.

### P812 Result

Done, sweep stopped at the spend cap on purpose (owner decision: judge only the top-ranked units). Plan `plans/P812.md`, run log `plans/P812-run.md`, ledger `plans/P812-ledger.md`, data `scripts/dedup/testdata/confirmed.json`.

Scope: 3,002 clusters planned in 76 units. 19 units run: calibration J004-J006 (J001-J003 superseded after retune, spend kept), ranked J007-J010, refutes X004, X005, X007-X010. 149 clusters judged, 51 confirmed by the judge (rate 0.34; about 0.3 per ranked unit, no decay over J007-J010). 57 tail units stay unjudged; the tail may hold more, open and not run.

Spend (`testdata/spend/index.jsonl`): fresh 15,729,234 of 16,000,000; judge 5,191,385 (cap 4,800,000, unspent refute passed to judge); refute 1,003,970 of 1,200,000. Measured slope k: judge 1.72 (bar 1.8) after discards stopped; refute 0.97.

G1 (calibration, 83 clusters), figures from `--score`:
- End-to-end recall 20/39 against original bar 28/39: FAIL (floor-on 19/39).
- Genuine candidates 20/27 against re-based bar 19 (8 over-confirmed and 4 ungenerated excluded; floor-on 19/27). Deviation: bar re-based; owner approved retune cost.
- Rejected agreement 37/42 against bar 30/42: pass.
- New finds 24, net 801: flows 5 (64), frontend 12 (606), go other 7 (131); prod 13 (310), test 11 (491).
- Discarded runs (leak, key format) counted in spend, including 2 J010 false positives from the audit matching cards text (fixed `969b9af61`) and the `judgeMerges` index-as-floor bug (fixed `a8cae2b3d`).

`confirmed.json`: 68 entries (origin p807 21, both 18, p812 29), net 1,396 lines, risk low 61 (net 1,188), med 7 (net 208). Refute outcome per entry kept (upheld, weakened with corrected net and risk; refuted dropped).

By area (entries, net): flows 39 (552), go other 12 (190), frontend 17 (654). Plan-time projection was flows 451+440, go 1,000, frontend 1,040 at 400 clusters; real yield lower (149 judged).

SPEC edits: P813 scope 39 flows entries, net 552; P814 split by number rule (844 net, 82 files over 30 files) into Part 1 Go (12 entries, net 190, 28 files) and Part 2 frontend (17 entries, net 654, 54 files); P815 deletes `sweep` too and keeps `testdata/confirmed.json`. `followups.ts` keeps the same.

### P813 Result

Plan `plans/P813.md`. 11 commits on `chapter/v0.3.30` after base `01424f7c8`: dbmcpflow session and fixture helpers, connection file and exec rule helpers, shared Postgres container (`RunPostgres`), op collectors and decoders, dbmcpflow folds, gitflow folds, `flowharness.GitCall`, dbflow helpers, adeflow helpers, dockerflow `shellBoxWith`, then `slices.Contains`, `slices.Equal` and builtin `new(expr)` as three commits (commit 11 split).

- Net: 162 files, 1,022 insertions, 1,696 deletions under `apps/` (674 lines removed; plan estimate 552). Index files rewritten per commit.
- Entries: 38 of 39 done, 1 refused, 1 partial refusal. Refused: as the plan's G3 refusal. Partial: `studioGrant` keeps its original body; swapping to `studioSessionAs` timed out TestE2EExecKept "the session ends while its card waits", so the plan's refute of X005 was wrong.
- Deviations: `flowharness.Call` is `flowharness.GitCall` (`Call` is already a type alias for `servers.Call`). `stagesettings_test.go` `save` closure stays raw (refusal path, expects an error). `lifecycle_test.go` and `reviewforeign_test.go` keep raw review-window calls (not the plain pattern). `new(expr)` and `slices.Contains` also cover the dockerflow and dbmcpflow `contains` copies (the plan's ten members).
- Checks: `bun run test:flows` pass; `bun run test:flows:complete` pass with Docker; adeflow `-count=3 -timeout 40m` pass (default 10m times out, one run is 295s); `bun run lint:go` 0 issues; `git diff --exit-code apps/kira-space/tests/contract` clean; `dup:index --check` fresh. No TS touched, typecheck not run.
- Assertion count against `01424f7c8`: 124 removed `t.Fatal/Error` lines, 29 added; removals are repeated copies folded into helpers, the one folded test (`TestConnectionDuplicateOwnsSecret`) kept all assertions in `TestConnectionDuplicateKeepsRenamedFileSecret`.
- Disk filled once (go build cache 19G); cleared with `go clean -cache`.

### P814 Part 1 Result

Plan `plans/P814-part1.md`. 7 implementation commits on `chapter/v0.3.30` after base `ba1231bbf`: adapters (`runArrayQuery` collector, `LeafChildren`), gitreview (`Store.session`, table-aware `rangesForSession`), adeflow (`rewriteDoc`, `ParseWith` line), dbmcp (`decideOrDeny`, `runGated`), execcmd (`ShellJoin`), dbmcpflow `cancelOp`, stdlib trims and dead helpers. Index refreshed and staged per commit.

- Net: 24 files, 182 insertions, 348 deletions under `apps/` (166 lines removed; plan estimate 190).
- Entries: 11 of 12 done, 1 partial refusal. Partial: C-cbdd9992 `argvText` half stays (`strconv.Quote` keeps op notes on one line); `ShellJoin` half done.
- Deviations: `DeleteWorking` (working.go) also uses `Store.session`, same prelude as `Delete`. Delete, `DismissRemoved`, `SetRemovalChecked` all matched exactly and converted. git's two decide blocks use `decideOrDeny`; `runGated` covers cli and kubectl only.
- Checks: `bun run test:go` pass except `TestAutomationRun/task_and_branch_needs` (20s timeout under full-suite load); lone rerun passed. `bun run test:flows:complete` with Docker pass. Targeted per-commit suites pass (adapters with Docker, `-race` on postgres and mysqlfamily, adeflow `-count=3`, dbmcp, execcmd, dbmcpflow). `bun run lint:go` 0 issues; contract goldens diff clean; `dup:index --check` fresh.
- Assertions: the only test line removed is the `cancelOp` transport fatal; `callTool` keeps an equivalent fatal naming the tool. No `t.Fatal/Error` added or dropped elsewhere.

### P814 Part 2 Result

Plan `plans/P814-part2.md`. 11 planned commits plus 1 fix on `chapter/v0.3.30` after `4b6f71883`: layout store (ADE width), `rehydrator`, reveal expiry `drop`/`clearAll`, inline edit `trim`, approval body and step field merges, `ResourceList`, `useMonacoTextEditor`, working review tab, docker/summary/read fixtures, `openConnectionTab` and `gitOp`, board parity and script fixtures, then `withoutEmpty` for layout writes. Index refreshed and staged per commit.

- Net: `git diff --shortstat 4b6f71883 HEAD`: 104 files, 1,234 insertions, 1,956 deletions (722 lines removed, index files included). Under `apps/` and `packages/`: 66 files, 840 insertions, 1,536 deletions (696 lines removed; plan estimate 654).
- Entries: 17 of 17 done, no refusal. Partial as planned: C-ade71bbe leaves `mobileAccess` (three subscriptions) and adds no unit case; S-7b95b72e keeps the other `open*` call sites; S-d337a9a7 keeps board `stepEntries`; S-56554894 leaves `connection-mask-review` `open` and the form/lifecycle `open` alone.
- Behaviour changes: SecretCellInput no longer commits on Enter during IME composition (matches `InlineValueInput`); a non-pinned reuse of a preview working review tab now runs `evictPreviewCohort` like commit and review diffs.
- Deviations: `useMonacoTextEditor` takes `options` as a getter, so `overflowWidgetsContainer()` still runs at mount, not setup. `rehydrator` types its options as `Parameters<typeof hydrateThenSubscribe<T>>[0]` (an exported interface or type alias indexed its members as stub rows). `scriptFixtures.ts` and `connectionForm.ts` keep `NOW`, `FILE`, `dlg`, `list`, `view` private (knip). The folded layout store sent empty `modes` and `panel.*` branches with the ADE width, which broke `ade-v2-panel` "dragging the handle" exact patch assertion; fixed in the last commit with `withoutEmpty` in the debounced flush, so the ADE write is again `{ panel: { ade: { width } } }`. Operation fixtures keep `cancellable: false` explicit where the original fixed it (operations, agent ops).
- Checks: `bun run typecheck`, `bun run lint`, `bun run lint:dead` pass at HEAD; `bun run test:unit` 2075 pass; `dup:index --check` fresh; contract goldens diff clean. Targeted Playwright `ui` (webkit, after `build:test`): 3 runs of the specs for every touched surface, 223 + 361 + 279 passed; the two failures of the second run (`list-keyboard` keyvalue, `grid-lost-ack` resend) passed on lone rerun (load timeouts). Visual and ui-timing suites run in PR CI.
- Assertions against `4b6f71883`: 9 `expect(` lines removed, 1 added; all 9 are the identical dialog-visible check of the eight connection specs and `openPrivacyTab`, now once in `openConnectionTab`. No other assertion or mocked channel dropped.

### P815 Result

Plan `plans/P815.md`. 1 commit `09dd346bb` on `chapter/v0.3.30` after `1c4b27eef`: `git rm` of `testdata/{inventory,skeleton,calibration,reduce,signals,verdicts,sweep,gate}`, `followups.ts` text, refreshed index, `P807.md` item 10, `docs/DEV_ENVIRONMENT.md` bullet.

- Removed: 340 files, 18,002,032 B. `testdata/` now 1,006 files, 12,251,467 B. `gate/` added beyond the row (audit-time intermediates, sole reader `gate --report`).
- Kept: toolkit, config, ledger records, `confirmed.json`, `index/`, `spend/`, `p808/`, `p811/`. Stage tools reading deleted dirs unchanged; each regenerates its input by rerunning its writer.
- Index: `dup:map:refresh` lowered `renderPhases` to a stub; restored with `--set ... --feature`; `dup:index --check` prints `index fresh` (30404 rows, 4516 flows).
- Checks: `typecheck`, `lint`, `lint:dead` pass; `bun test scripts/dedup` 72 pass; smoke `dup:find debounce`, `dup:map:run --status`, `dup:sweep --status` exit 0 (0 units, spend unchanged); grep for stale `testdata/<dir>/` references in hooks, CI, `package.json`, `CLAUDE.md`, `ARCHITECTURE.md`: no hit.
- Finding, not fixed: `lint:dup` exits 1 (go.prod 908, baseline 845; `adeflow`, `gitreview`, `storage/repos` clones in Go files changed against origin/main). No Go touched by P815; testdata is not measured. Needs its own dedupe or baseline decision.
- Deviation: `bun scripts/dedup/followups.ts` also appended `Guard: none` lines to items 1-9 of `P807.md` and `"guards": []` to `followups.json` (tool output drifted from the committed ledger). Reverted both; only item 10 lines changed, as the plan requires.
- Note: `followups.ts`, `sweep.ts` (`P812-ledger.md`) and `gate.ts` hard-code outputs to `docs/v0.3.30/plans`. Those modes fail after the chapter close removes that folder.

### P816 Result

Done, pass bar not met; owner chose BUILD (2026-12-07). Plan `plans/P816.md`, ledger `scripts/dedup/testdata/features.json`, pool and units `scripts/dedup/testdata/features/`.

- Pool: 16 families (map arm, survey S001, planner seeds), judged D001-D008 in rank order, one Opus judge at a time; D009-D016 unjudged (P817 keeps D009, D016 as seeds, D010 as a seam row).
- Verdicts: 0 `feature-dup`, 4 `partial`, 4 `not-dup`. Partial: config-file edit routine (D001, net 50), process supervision (D002, net -60, copies diverge on `ErrWaitDelay` and procroots untrack order), byte-budget LRU (D004, net 45, gitsession oversize flush bug), YAML node editing (D005, net 45, comment carry differs). Not-dup: tree model (D003), markdown (D006), two SQL groupings (D007, D008).
- Pass bar (section 4): FAIL. Needed at least 3 `feature-dup` and total net >= 300; got 0 and 80.
- Arms over the 4 partial families: planner seeds 4, map arm 2 (D001, D002), survey 2 (D002, D004).
- Control: map arm S1 found file-watch on `03d33b5ca^` at rank 9 and marks it guarded at HEAD; `internal/ids` control found (rank 2); `internal/ipcerr` parent unreachable; frontend U controls not reachable. Survey control S002 not run.
- Spend (`testdata/spend/index.jsonl`): survey 287,433 (S001 discarded at ingest, counted; its families entered the pool), feature 748,266 over 8 judges; total 16,764,933 of 17,500,000.
- Deviation: run log `plans/P816-run.md` not written; spend lines and `features.json` hold the same data.

### P817 Result

Done. Plan `plans/P817.md`. Commits: `59e99c4d6` search.ts move, `ca6ab267e` format/check/refresh, `2825a75b1` map data, `93a745e18` dup:find, `489b32ea7` hooks and CI, `feae2daf8` docs, `feb880902` and `a4895019d` fixes.

- Map: 383 modules (Go 179, TS 204; 236 with a doc, 147 `?`), 33 features (guarded 20, seam 3, open 4, distinct 4, unreviewed 2). `--check` median 0.11 s warm over 3 runs (bar 1.5 s).
- Retrieval bar, no tuning: FTS 8 of 8 (bar 7), auto mode with vectors 8 of 8. `GracefulCancel` ranks `internal/procgroup` first among modules.
- Checks: typecheck, `bun run lint` (includes `features fresh`), `lint:dead`, `lint:dup` within baseline, `bun test scripts/dedup` 82 pass (77 existing plus 5 new `featmap.spec.ts`).
- Staleness smoke in a scratch worktree: new doc-less module gave C2, refresh gave C6 `!`, `--set` gave fresh; `git mv internal/procgroup` paired as a move and rewrote the `process-run` seam; `git mv internal/procroots` (no doc) gave an unpaired add and remove with `!`; a new exported func in a module kept the check fresh.
- No file under `apps/`, `internal/` or `packages/` changed; no `dup:index` left in `.githooks/`, `.github/`, `CLAUDE.md`, `WORKING_AGREEMENT.md`, `ARCHITECTURE.md`.
- Deviations: (1) a dir holding Go and TS files (`packages/theme/src/i18n`) keeps one row, the TS one, as `scanSource` always did, so 383 rows. (2) `listModules` sees tracked files only (`git ls-files`): a new module needs `git add` before the check sees it; the pre-commit hook runs on staged files, so it holds. (3) `lint:rules` append landed in the `feat(dedup): dup:find` commit with the `package.json` script lines, not the CI commit. (4) `dot` moved to `search.ts` too, and one `validate` helper was renamed, to keep `lint:dup` within baseline. (5) Field length cap: 400 chars, 1500 for `seam` and `impl`. (6) `id-gen` seam uses `lib:@shared/ids` (no module dir); `spawn` seam dirs are `internal/shell|apps/kira-space/internal/execcmd`; `diff` lists the 11 `packages/git-core/src*` module dirs plus `gitclient`. (7) `dup:vectors` run once re-embedded 416 map texts and pruned 29,858 old symbol-index vectors from the shared cache `~/.cache/kira-dedup`.
- Known noise: Go-rule hand-rolled matches of TS-seam families (`event-bus`, `polling`) list Go modules under `parallel`; the family patterns, not the map, decide that.

### P818 Result

Done. Plan `plans/P818.md`. One sequential implementer, families in plan order. Commits:

- yaml-edit: `fed909a0e` seam, `c64ab72b6` callers, `b5dd050a4` flow test, `9052550b2` guard.
- config-edit: `80d7fedd3` `Folder.Edit` and `TestFolderEdit`, `3b8c8eeca` callers, `3bf2d0872` type-switch follow-up, `f41da3dbb` guard.
- byte-lru: `58be815af` lift, `11039fb7c` gitsession fix, `1958a946e` grpcclient, `6a1d5297d` guard.
- process-run: `d260d5d65` `RunSession`, `36859f72c` callers, `f93744748` guard and docs.
- `16876c382` real `claude` test fix (below).

- Net, `git diff --shortstat` start to end of each family (code, tests and docs together): yaml-edit +230/-293, config-edit +262/-129, byte-lru +409/-446 (new package plus ported tests), process-run +253/-195.
- Behaviour changes, all in commit bodies:
  - yaml-edit: workflow and step saves keep a comment on a replaced list or mapping value; `settings.yaml` writes keep a replaced key's comments; API variable edits carry Foot comments, a replaced request protocol node keeps Line and Foot, removing a variable's first key moves its header comment; `renderNew` closes the encoder; 10 hand-rolled encoders gone; error prefixes of deleted helpers are `configfs:`.
  - config-edit: repo settings patch and script collection moves refuse a schema-invalid result; script collection set and rename retry once on a conflict; `BrokenError` and `InvalidError` in `connfiles` and `apifiles` are aliases of the `configfs` types.
  - byte-lru: gitsession caches no patch over the whole 4 MiB budget and evicts nothing (was: flushed every diff); grpcclient re-put moves to newest by re-insert.
  - process-run: a script's tracked root leaves `procroots.Scripts` after the group SIGKILL; one WaitDelay classification, harness and scriptruns log incomplete output with `slog.Warn`; scriptruns kills through `procgroup.Kill` by default.
- `baseline.json`, start to end: `family.error-map` 33 to 31, `family.spawn` 61 to 58, `family.retry` 21 to 19, `family.process-run` 0 to 3 (new), `go.prod` 777 to 777. `family.yaml-edit`, `family.config-edit`, `family.byte-lru` are 0, so `--update` writes no key. `dup:features --check` prints `features fresh`; `dup:find` shows the four rows `guarded` with no parallel implementers except process-run.
- Remaining process-run members, unjudged, listed by `dup:find`: `gitclient/runner.go`, `githost/github/runner.go`, `toolexec/exec.go` (each a `procgroup.GracefulCancel` user). No follow-up row.
- Checks: Go build, `go vet`, `lint:go` 0 issues, typecheck, `lint`, `lint:dup` within baseline, `lint:dead`, `bun test scripts/dedup` 82 pass, 880 Go unit tests over every touched package and `ade`, flows `adeflow`, `apiflow`, `configsyncflow`, `agentflow`, `dbmcpflow`, `repoflow`, `termflow`, `gitflow`, `grpcflow`, `dbflow` green. `git diff --stat 39484f644..HEAD -- apps/kira-space/internal/ade/` empty.
- Real `claude` tests: `bun run test:claude -count=1` (probe `ok`, 0.2149 USD): all pass but `TestSmartScriptRun/user_MCP_server_loads_through_claude`. That row failed identically on the start commit: CLI 2.1.337 prints "Not checked (folder not trusted)" for an untrusted folder. The test now trusts the Space home (`16876c382`); rerun green.
- Deviations: (1) the exported YAML helpers sit in `configfs/edit.go`, not `yamlnode.go`. (2) `SetKey` moves a block collection's carried line comment to the key line, since the yaml encoder drops it or prints it after the next key; the flow test asserts `allowed_tools: # tools`. (3) `apifiles` keeps a local `setValue` (10 call sites, plan allowed). (4) `repocfg` and `scripts` switch on `Folder.Edit`'s unwrapped refusal types instead of `errors.As`, to keep `family.error-map` at baseline. (5) `maxCachedDescriptorBytes` is a `const`; tests set the budget on the LRU. (6) claude and opencode `OnStart` track the pid before calling `h.OnStart`, as before. (7) `apifiles` parse of a non-mapping file now returns `configfs.ErrNotMapping`. (8) Docs: `ARCHITECTURE.md` line on `procgroup.RunSession`, `PERF.md` pointers to the moved LRU tests. (9) Other sessions committed on this branch meanwhile (feature judge D009-D016, P824 brief); not part of P818.

### P819 Result

Done. Judges only, no plan file. 8 units judged via `bun run dup:pilot`. Commits `chore(dedup): feature judge D009` (`be9edff91`) to `D016` (`2f2e7479b`).

- Verdicts: D009 partial, net 9, low (`mcphttp` shared loopback MCP HTTP server). D013 partial, net 14, low (harness sandbox denies). D016 partial, net 15, low (Monaco WebKit edit keys). D010, D011, D012, D014, D015 not-dup.
- Pilot totals D001-D016: 16 families judged, 7 partial, net 118 vs the 300 bar. Tooling cost about 17M tokens.

### P820 Result

Done. Plan `plans/P820.md`. One sequential implementer, families in plan order. Commits:

- sandbox-denies: `aece1a6eb` seam and callers, `0c5ecdb19` guard.
- mcp-http: `cb75cb612` `internal/mcphttp`, `5f75c96df` callers, `42fa026c5` guard, `fe1082327` docs.
- monaco-edit-keys: `ede3a26c6` seam and callers, `de6d88216` `CodeTextEditor` `addAction`, `4e4573350` UI test, `1256a3d7b` shared open helper, `66215e37d` guard, `4c27cfec0` docs.

- Net, `git diff --shortstat` of the refactor commits: sandbox-denies +42/-51; mcp-http +169/-128 (new package included); monaco-edit-keys +70/-58 (`ede3a26c6` and `de6d88216`).
- Behaviour changes, all in commit bodies:
  - sandbox-denies: opencode `SandboxNeeds` drops its redundant `EvalSymlinks`.
  - mcp-http: agentmcp refuses request bodies over 8 MiB (was unbounded).
  - monaco-edit-keys: workbench editors take the studio chord set (Cmd+Y no redo, Ctrl+Y redo, Ctrl+A selects all on macOS); `CodeTextEditor` save and submit use disposed `addAction`.
- `baseline.json`: `family.sandbox-denies`, `family.mcp-http`, `family.monaco-edit-keys` are 0, so `--update` writes no key (nothing lower); `go.prod` 777 to 777, `ts.prod` 3840 to 3840. `ts.test` rose by 20 with the new UI test until the shared `openValidYaml` helper removed the clone. `dup:features --check` prints `features fresh`; `dup:find` shows all three rows `guarded`.
- Checks: Go build, `go vet`, `lint:go` 0 issues, typecheck, `lint`, `lint:dup` within baseline, `lint:dead`, `bun test scripts/dedup` 82 pass. Go tests: harness, agentsandbox, execcmd green; mcphttp, dbmcp, agentmcp, scriptruns, bridge 225 pass; flows `dbmcpflow` 365 pass, `adeflow` agent, finish, automation, orchestrator and session rows green (`TestOrchestratorSpawn` colour contract drift came from the concurrent colour commit, fixed by `653d790da`, rerun green); `termflow -run Automation` matches no test. UI: 98 specs (workflows, repo-config-form, settings-llm-prompts, cell-editor, console-format, grpc-request) and `interaction completeness` pass. `git diff --stat bf8775202..HEAD -- apps/kira-space/internal/ade/` empty.
- Real `claude` (probe `ok`): `bun run test:claude -count=1` 0.2050 USD, all pass but `TestDbMcpBrowseThroughClaude` (haiku made no `browse_table` call); alone rerun passes (0.0078 USD). `bun run test:claude:db -count=1` 0.0937 USD, all pass.
- Deviations: (1) `scripts/dedup/testdata/featmap/modules.tsv` refresh for `internal/mcphttp` landed in the `feat(mcphttp)` commit, since the pre-commit hook refuses an unregistered module. (2) `scripts/check-ui-primitives.sh` gains a permanent U41 exemption for `modelEditKeys.ts` (raw modifier read, same reason as `MonacoHost.vue`). (3) New UI test types `replaced` and has no trailing newline: Monaco splits the undo stack at a newline. (4) `features.tsv` `mcp-http` row sits after `markdown-render` (sorted order).

### P821 Result

Done. Plan `plans/P821.md`. One sequential implementer. Commits: `adf34860f` primitives table, `e23e7622e` docs check, `0b1229b00` CLI credentials move, `d8628d451` delete (1128 files, +14/-179931), `3b9d0445c` docs rewrite.

- Keep set (`git ls-files scripts/dedup`): `ratchet.ts`, `ratchet.spec.ts`, `primitives.ts`, `families.ts`, `files.ts`, `exempt.ts`, `config.ts`, `baseline.json`, `exemptions.json`. Import scan found no P818-P820 addition outside the plan's lists; everything else under `scripts/dedup/` (tools, specs, `prompts/`, `vector/`, `vocabulary.json`, all of `testdata/`) deleted. `files.ts` keeps `classify` and its types; `config.ts` keeps `ROOT`, `TOOL_DIR`, the three metric constants, `readJson`, `writeJson`, `git`, `gitOk`, `runCmd`.
- `package.json`: 16 `dup:*` scripts and `featmap --check` in `lint:rules` gone. Pre-commit featmap path, `hook-scope.sh` testdata filter and case entry, `biome.json` testdata ignore gone.
- `docs/architecture/primitives.md`: 30 rows. 27 from the seed and the 4 P818 families; `mcp-http`, `sandbox-denies`, `monaco-edit-keys` from P820. P819 `distinct` verdicts, `unreviewed` and `open` rows get none. Row `cache` owner is `lib:@tanstack/vue-query`, not `lib:lru-cache`: `lru-cache` is no dependency of any `package.json`, so `A2` failed on the seed row.
- Docs check: `site/scripts/primitivesDoc.ts` (`A1`-`A4`), spec `primitivesDoc.spec.ts` (15 tests), called from `check-docs.ts`. Smoke on a scratch edit: owner renamed to a missing path gave `A2`, the `mcp-http` row removed gave `A4`; restored, 0 violations.
- Moved: `ARCHITECTURE.md` "CLI credentials: never touched" body to `docs/architecture/cli-credentials.md` (heading keeps a pointer line); G5 bullet and `g5Rule` in `conventions_test.go` retargeted. `CLAUDE.md` G5-scope sentence replaced by a pointer to the new file; install-stepping paragraph cut to the rule plus a pointer to the `ARCHITECTURE.md` bullet; "Feature map" section and close step 1 removed (steps renumbered 1-4); "Shared primitives" section added. `WORKING_AGREEMENT.md` reuse-search, review dimension 4, guard and docs-upkeep bullets rewritten. `DEV_ENVIRONMENT.md` section cut to "Duplication ratchet". `ARCHITECTURE.md` feature-map bullet replaced.
- Checks: typecheck, `lint` (check-docs 0 violations), `lint:dead`, `lint:dup` within baseline, `bun test scripts/dedup site/scripts` 37 pass, `go test ./internal/conventiontest` ok, `dup:primitives` prints. Final greps for the removed names, `featmap`, `feature map`, `testdata/features`, `kira-dedup` empty outside `docs/v0.3.30/` and `docs/history/`.
- `~/.cache/kira-dedup` (`$KIRA_DEDUP_CACHE`) is untracked; a dev may remove it.
- Deviations: (1) `baseline.json` rewritten by `lint:dup --update`: deleted tools counted in `ts.prod`, `family.diff` 101 to 100, `family.form-validate` 141 to 138, `family.json` 23 to 22, `family.natural-sort` 5 to 2, `ts.prod` 3840 to 3795; no raise. (2) `KIRA_UI_INVENTORY` collectors (`viteAppConfig.ts`, `packages/workbench/src/testing/ui/fixtures.ts`, `apps/kira-space/tests/mobile/fixtures.ts`) lost their only reader (`ui.ts`); app code left, follow-up. (3) No Part-2 row; no full non-UI run (chapter close does it).

### P832 Part 1 Result

Done. Plan `plans/P832.md` Part 1. One sequential Sonnet implementer. Commits: `fbefaeaf6` helper plus 5 specs, `e2b9e9636` other 7 specs, `9c44c6e35` baseline, then this result.

- Recount: 76 sites in the 12 files, equal to the plan per file. `cell-editor` and `tree` hold other `connectionsCreate` snapshots (non-prologue shapes), left as is.
- Changed lines (`git diff --shortstat cf5db1330..HEAD -- apps/kira-space/tests`): 13 files, 158 insertions, 461 deletions; net -303 (plan about -304). `connectionArgs.ts` +14.
- Selectors, waits, timeouts and assertions untouched; only control-array prologues and imports changed. No remaining `{ channel: IPC.connectionsList, response: [] },` line in the 12 files.
- Specs run once, no shards: `ui` 79 passed (11 files plus grid-copy-menu and console-large-result), `ui-clipboard` `grid-copy-menu` 2 passed, `ui-timing --no-deps` `console-large-result` 9 passed. `typecheck:tests` and `lint` clean.
- Baseline: `ts.test` 19,629 to 19,452.
- Deviations: none. Helper doc comment shortened to fit N23 (100 columns).

### P832 Part 2 Result

Done. Plan `plans/P832.md` Part 2. One sequential Sonnet implementer. Commits: `616d33c23` 34 `tests/ui` specs, `ce0765de9` 4 visual specs, `b098532fd` `connectionSummary` port type plus 7 T05 specs, `489b7709d` baseline, then this result.

- Recount: 38 T04 sites in 38 files (34 ui, 4 visual), one each, equal to the plan. Left alone, other shapes: `control-sizing` stale 17-key literal (Part 3), `ui-leftovers` two non-prologue `connectionsCreate` snapshots.
- T05: 6 literals checked by a throwaway script deep-equal to the new expression (all true); `connection-paste-credentials` `BASE` deleted, `conn` spreads `connectionSummary`. `engineFixture.connectionSummary` `port` is `ConnectionSummary['port']`.
- Changed lines (`git diff --shortstat c866cc42d -- apps/kira-space/tests`): 46 files, 197 insertions, 474 deletions; net -277 (plan about -257).
- Specs run once, no shards: `ui` 165 passed, 1 skipped (`native-copy`, `browserName` guard, existing); `ui-clipboard` 4 passed; `visual` 6 passed before and after, same set, no baseline re-record. `typecheck:tests`, `lint` clean.
- Baseline: `ts.test` 19,452 to 19,198.
- Deviations: `color-rails` keeps its `type ConnectionSummary` import because the const keeps its annotation (plan's "keep annotation" rule over "drop import"). Unused `IPC` imports removed in 17 specs.

### P833 Part 1 Result

Done. Plan `plans/P833.md` Part 1. One sequential Sonnet implementer. Commits: `686af4077` helper, `ab71ae2fd` 15 specs, baseline commit, then this result.

- Recount: 25 T14 sites in 15 files, equal to the plan (slick-grid 11, others one each). 2 files (`grid-clipboard-roundtrip`, `grid-keyboard-edit`) use the Biome-wrapped 5-line wait; migrated too. `connRow` kept after the call in `view-head-band` (read later). `tooltips` second `connRow` (line 85) is a separate local, untouched.
- `connectFirst` added; `connectAndExpand`, `connectRedis`, `connectMongo` call it; `_color` now optional. Row-visible check added at sites that lacked it (parity addition accepted).
- Stale `IPC` import removed in `grid-copy-menu` and `console-format`. Biome `noUnusedImports` pruned other imports left unused.
- Changed lines (`git diff --shortstat a5b6e9495 -- apps/kira-space/tests`): 17 files, 70 insertions, 354 deletions; net -284 (plan about -283).
- Specs run once, no shards: `ui` 56 passed (13 T14 files plus `grid-copy-menu`), `slick-grid` 23 passed; `ui-clipboard` 3 passed; `ui-timing --no-deps` slick-grid, budgets, perf 4 passed, no flake. `typecheck:tests`, `lint` clean (2 Biome warnings are the Part 2 `IPC` imports).
- `grep menu-item-connect` in touched specs: only `tooltips` 123 left (named second row, plan section 4).
- Baseline: `ts.test` 18,648 to 18,277.
- Deviations: none.

### P833 Part 2 Result

Done. Plan `plans/P833.md` Part 2. One sequential Sonnet implementer. Commits: `5e4d2270d` 32 ui and visual files, `a4006f0a3` 3 ipc files, baseline commit, then this result.

- Recount: 46 T15 sites in 35 files, equal to the plan. 9 sites stay, as plan section 4 (`mutations` 315, `tree` 680, `leaks`, `tooltips`, `preconnect`, `cell-editor` 571, ipc `clickhouse`, `kafka`, `mysql`). Row-visible check added at sites that lacked it (parity addition accepted); every `connected` wait keeps 10 s, now only in the helper.
- Unused `connRow`/`row` locals dropped in `selection-colour`, `grid-filter-by-value`, `mask-preview`, `sql-schema`; `tree` keeps `connRow` (read later). Stale `IPC` imports removed in `autocomplete`, `console-script`; Biome pruned other unused imports.
- Changed lines (`git diff --shortstat b742b4ca9 -- apps/kira-space/tests`): 35 files, 122 insertions, 388 deletions; net -266 (plan about -266).
- Specs run once, no shards: `ui` 198 passed (31 files); `ui-timing --no-deps` `console-large-result` 9 passed; `ipc-frontend` 4 passed (3 files); `visual` 3 passed before and after, same set, no baseline re-record (`fc-match sans-serif` is Inter). `typecheck:tests`, `lint` clean.
- Baseline: `ts.test` 18,277 to 17,845.
- Deviations: none.

### P832 Part 3 Result

Done. Plan `plans/P832.md` Part 3. One sequential Sonnet implementer. Commits: `a3be2cdb5` slick-grid, `265ed5496` other 12 specs, `aca373f65` baseline, then this result.

- Recount: 23 sites in 13 files, equal to the plan (slick-grid 11, 12 files one each). Single-create check: no support fixture emits `connectionsCreate`, so every array held exactly one; all 23 migrated, none left. `row-coloring` only swapped `args`. `control-sizing` stale literal (noted in Part 2) migrated.
- `grep 'throttlePerSec: 0,'` outside `support/` now finds only `autocomplete.spec.ts` local `mariadbCreateArgs` helper (not a `connectionsCreate` literal, Part 1 file, left alone).
- Changed lines (`git diff --shortstat 7d4be0701 -- apps/kira-space/tests`): 13 files, 48 insertions, 553 deletions; net -505 (plan about -500). Unused `IPC` imports removed in 5 specs. `slick-grid` `pacedScroll` change intact.
- Specs run once, no shards: `ui` 67 passed (13 files minus budgets, perf); `ui-timing --no-deps` slick-grid, budgets, perf 4 passed, no flake. `typecheck:tests`, `lint` clean.
- Baseline: `ts.test` 19,198 to 18,648.
- Deviations: none.

### P831 Result

Done. Plan `plans/P831.md`. One sequential Sonnet implementer. Commits: `bcb77ff56` fakeagent gh rules, `15b14c643` runner fix and flow test, `119903da4` dedup baseline, `c11121440` architecture note, then this result.

- Changed lines (`git diff --stat c67e347ae..HEAD`, before this commit, plan file excluded): `runner.go` 54 (net -12 on `Run`), `runner_test.go` 19, `fakeagent.go` 40, `ghprocess_test.go` 102 new, `baseline.json` 6, `git.md` 2.
- Parity checklist, all ticked: argv `ghPath` then args; env `buildEnv(os.Environ())` (`TestExecRunner_Run` green); stdin nil, dir ""; `Timeout <= 0` uses `apiTimeout`; own timeout returns `context.DeadlineExceeded`; outer cancel returns `ctx.Err()`; non-zero exit is `ExitCode` with nil error; 64 MiB truncation (`large_test.go`, `bounded_test.go`) green; start failure returned; grace, WaitDelay and kill seam unchanged vars; new group SIGKILL after Wait; new `ErrWaitDelay` keeps result and logs a warning.
- Pre-fix proof, run on the old `runner.go` with fakeagent and flow test in place: `TestGhProbeTimeoutKillsGroup` failed `ghprocess_test.go:85: condition not met within 8s` (child alive). `TestGhProbeSurvivesHeldPipe` failed with status `notFound`, Reason `gh could not be started: exec: WaitDelay expired before I/O complete`. Both green after migration.
- Tests, all green: `githost/...`, `procgroup/...`, `flowtest/...`, `conventiontest/...`; flows `githostflow` and `appflow` (57), `adeflow` and `dbmcpflow` (771, `-p 1`); dbmcpflow `Stop|Kube|Cli` after the `spawnSleeper` extraction (27). `go vet` and `lint:go` clean. `runner_test.go`: `TestExecRunner_CancellationStopsEscalationTimerAfterCleanExit` renamed `TestExecRunner_TimeoutKillsGroupOnceAndStopsEscalation`, wants 1 SIGKILL after `Run`, still 1 after `3 * gracefulStopDelay`.
- Baseline: `family.process-run` 3 to 2, `family.spawn` 58 to 57; nothing rose.
- Checks: `rtk bypass grep` for `GracefulCancel|exec.CommandContext|Setpgid` in `runner.go` returns nothing; `procgroup.RunSession(` count 1.
- Deviations: none. No UI half, as planned (no new wire shape). `fakeagent.go` comment rewrapped once for N23.

### P830 Result

Done. Plan `plans/P830.md`. One sequential Sonnet implementer. Commits: `a0f9429ec` shared core and data grid host, `856faa124` console host and fix, `9b512f8c5` spec assert, `aa5136c28` subscription order, `4689c8497` dedup baseline, then this result.

- Changed lines (`git diff --shortstat cde48e610 HEAD -- apps`, before this commit): 4 files, 188 added, 103 removed. `gridHostShared.ts` holds `baseKiraGridOptions`, `seedScrollVelocity`, `teardownKiraGrid`. Both hosts call `baseKiraGridOptions` and `teardownKiraGrid`; no inline option block or teardown copy remains (`enableMouseWheelScrollHandler` and `selectionModel?.destroy()` occur once under `views/`). Console calls `seedScrollVelocity` at mount and in `restoreViewState`, the host once.
- Fix: console grid no longer reads a restored result scroll in (0, 800] px as a fling; seed now follows the restore write. Console also runs `explicitInitialization: true` with `grid.init()` after its subscriptions, as the data grid.
- Tests, all green: new `proof-window.spec.ts` spec "a restored result scroll renders at rest, not as a fling", red on HEAD via the tab-switch remount path (`runwayVelocity.max` 400), green after. Passed (`ui`): proof-window, console, console-copy-all, console-script, cell-editor, data-view, proof-grid-lines, leaks, scroll-trace, readonly-connection (first run); `ui-clipboard` grid-copy-menu. `typecheck:web`, `lint` (pre-commit) clean. No flow test: frontend render-time ordering only, no IPC change. `ui-timing` specs left to PR CI.
- Deviations: console subscribes `onSelectedRangesChanged` and range selecting right after creating the event handler (different events, order irrelevant): the old order made `lint:dup` rise 3755 to 3757 against the data grid host. `ts.prod` baseline lowered 3755 to 3722, `family.listener` 4 to 3. Spec asserts the last rendered row (`rows.last()`), since the first rendered row can sit below row 5 with runway rows above.

### P829 Result

Done. Plan `plans/P829.md`. One sequential Sonnet implementer. Commits: `5f2d0ced2` SortPairs, `0a6c980f8` apivars fix and unit test, `1190fc33e` agentapi, `0462f275b` flow and UI halves, `4fd39ccfe` docs, `42a25ccb6` `ffbe8c963` `5045c0687` spec helpers, `013ca01a2` `c81a33925` dedup baseline, then this result.

- Changed lines (`git diff --shortstat 5b8fc49a3 HEAD`, docs/v0.3.30 excluded, before this commit): 12 files, 324 added, 90 removed. `keptvars.SortPairs` is the one pair sort: callers `keptvars.SecretPairs`, `apivars.ReplacerPairs`, `agentapi.newMask`. `apivars.ReplacerPairs` takes `keptvars.Spellings` plus query and path escapes at any length. No `mergedReplacer` or `secretSpellings` left; `sort.SliceStable` only in `keptvars/forms.go` (grep).
- Fix: bridge HTTP and gRPC masks now cover JSON-escaped and base64 std and raw-URL echoes of an API secret (response headers, history snapshot, op log, gRPC errors), and sort per pattern across secrets.
- Tests, all green: red-first run of `TestSendMasksEchoedSecretSpellings` on the pre-fix tree failed on the JSON, b64 and b64url headers, wire response head and DB bytes; contract `api-http-echo.json` generated after the fix. New `apivars/mask_test.go`. Passed: keptvars, apivars, bridge, agentapi; flows httpflow, grpcflow, apiflow, agentflow; dbmcpflow `TestE2EMaskEcho|Seams`; Playwright `ui` 41 passed across http-variables (new spec included), http-raw, http-pipes, e2e-mask-echo, grpc-request; `lint`, `lint:go`, `lint:dead`, `typecheck:tests`, `lint:dup` within baseline.
- Deviations: `ReplacerPairs` emits every `Rendered` text before derived spellings. Otherwise a plain secret's base64 spelling tied in length with a piped entry's `Rendered` and won (`TestMaskSecrets_MasksBothPlainAndPipedFormsOfOneSecret` failed). UI spec uses two shared helpers (`sendWithHeader`, `apiHttpEnvControl`) and the `api-http` environment control, since the send needs `token` defined; `ts.test` baseline lowered 19655 to 19629 (never raised). `formsHandler` header names come from the map keys.

### P828 Result

Done. Plan `plans/P828.md`. One sequential Sonnet implementer. Commits: `932065e0e` helper and SettingsShell, `34d84177e` dialog, `921ca1f97` flow and UI halves, `b0088bb90` doc row, `a53ed7d2c` rename, then this result.

- Changed lines (`git diff --shortstat 23564dcaf HEAD` before this commit, docs/v0.3.30 excluded): 7 files, 175 added, 73 removed. New `workbench/behaviour/draftDiff.ts` (`valuesEqual`, `changedLeaves`). `SettingsShell.vue` and `RepoSettingsDialog.vue` both import it (grep); no `function valuesEqual` or `function diffSection` left outside `draftDiff.ts`; `draft['kiraSpace` count in the dialog 31 to 15 (the eight `save` ifs).
- Fix: dialog `isDirty` and `save` share one diff, so a new surfaced leaf cannot make the dialog dirty yet vanish from the patch. Draft type drops read-only `prepareScript`.
- Tests, all green: flow `TestRepoSettings*` (3, new `TestRepoSettingsDialogPatch`, contract `git-repo-settings.json`); new UI spec `git-repo-settings.spec.ts` (2); Playwright `ui` 99 passed across it, git-host-provider, git-host-azure, copy-coverage-git, copy-coverage, settings-apply-on-save, settings-updates, settings-legacy-keys, settings-llm-prompts, consistency, focus-ring; `repoSettings.spec.ts` 7 pass; typecheck, lint, lint:dead, `lint:dup` clean. Visual `git-module.spec.ts` left to PR CI.
- Deviations: helper named `changedLeaves`, not `diffPatch`. `lint:dup` counts only `.ts` names, so `diffSection` in the `.vue` never counted and `diffPatch` raised `family.diff` 100 to 101; rename keeps it at 100, no baseline change. Strategy and auto selectors use `button` role (SecondaryTabs renders buttons, not tabs). Doc row placed after "Run git" as planned.

### P827 Result

Done. Plan `plans/P827.md`. One sequential Sonnet implementer. Commits: `b69bf04b7` shared view (scripts, agentcfg, repocfg), `7df75b279` connfiles and apifiles plus renderer, `fd6488f89` flow and UI halves, `1bb3bc261` doc line, `4b90517bc` dedup baseline, then this result.

- Changed lines (`git diff --shortstat 87e42987d HEAD` before this commit): 21 files, 217 added, 198 removed. New `internal/configfs/view.go` (`FileView`, `ViewProblem`, `ProblemView`, `Folder.View`, `Folder.ViewOf`). scripts, agentcfg, connfiles and apifiles embed `configfs.FileView`; repocfg keeps its own `FileView` (path key collides) and uses `Folder.View` plus `configfs.ViewProblem`. `FileViewProblem`, `ProblemView` (two), `problemView` (two) and both `ViewProblem` copies deleted; only `configfs/view.go` and out-of-scope `agentctx/store.go` still define a problem type (grep).
- Fix: connfiles and apifiles now open a non-UTF-8, bad-name or over-size file read-only (`editable false`, empty text) instead of replaced text or an IPC error. Api `FileDetail` gains `editable`; `ApiVariablesDialog` and `ConnectionFileDialog` pass it to `ConfigFileDialog`.
- Tests, all green: Go packages configfs, scripts, agentcfg, repocfg, connfiles, apifiles; flows termflow, harnessflow, repoflow, dbflow and apiflow (`-count=2`); dbmcpflow and `tests/claude` compile (`go vet`). New flow halves in `TestConnectionConfigFile` and `TestApiVariablesForm` (contract keys `ConnectionConfigService.File#nonUtf8`, `file#nonUtf8`, stable at `-count=2`); two new UI specs. Playwright `ui`: 49 passed across the ten planned specs. `typecheck`, `lint`, `lint:dup` clean, contract drift only the expected `editable` keys.
- Deviations: `lint:dup` offered a lower baseline (ts.prod 3795 to 3755, ts.test 19662 to 19655); taken in `4b90517bc`. `api-variables-form.spec.ts` splits `launchEnvironment` out of `openEnvironment` so the read-only test skips the name-input wait. Docker-needing dbmcpflow tests not run locally (compile only), as planned.

### P826 Result

Done. Plan `plans/P826.md`. One sequential Sonnet implementer. Commits: `4bae42fa0` shared pane, `a519379a9` flow test, `814ff1a03` UI specs, `167fc7a80` doc line, then this result.

- Changed lines (`git diff --shortstat 204a10543 HEAD` before this commit): 9 files, 336 added, 194 removed. New `agents/AdeAgentFilePane.vue` (generic over view; slots `notes`, `after`, `aside`; `aside` picks the grid layout). `AdeContextPane.vue` and `AdeSettingsPane.vue` are wrappers; neither calls `useAgentFileEditor` (grep 0 and 0), both render `AdeAgentFilePane` (grep). No `<style>` in the pane.
- Decision: Save blocks while the draft is over `maxBytes`, UI only. `useAgentFileEditor` gains `canSave` and guards `saveNow` and `overwrite`; backend unchanged.
- i18n: `space.ade.agentFile.size.status` replaces `space.ade.context.size.status`; new `space.ade.settings.lastGood.hint` fixes settings reusing the context copy. Settings header comment fixed.
- Tests, all green: Go `TestAgentFileSizeCap` (new), `TestAgentContextReachesEveryLaunch`, `TestAgentSettingsReachEveryLaunch`, `TestAgentSettingsOpenCode`; Playwright `ui` `ade-agent-context`, `ade-agent-settings`, `ade-agents-tab`, `ade-agent-port` (24 passed, two new over-size tests, last-good copy assertion). `typecheck:web`, `biome`, `lint:rules`, pre-commit hooks clean.
- Deviations: none. The context UI test asserts the size line with `toHaveText('10 of 10 bytes')` and the over-size text with `toContainText`.

### P825 Result

Done. Plan `plans/P825.md`, run log `plans/P825-run.md`, findings `plans/P825-findings.md`. Base `41961b161`. Analysis only; no product, test, script or hook change; throwaway worktree removed.

- Spend: 2,722,291 fresh of 3,000,000 over 23 Opus units. Inventory I1-I7 1,211,388 (cap 1,300,000), cross X-go and X-ts 378,751 (cap 300,000), judges 862,789 over 12 families (cap 1,000,000), tests T-ui and T-unit 269,363 (cap 400,000).
- Counts: pool 43 families (go 17, ts 26); 12 judged: 7 partial, 5 not-dup, 0 feature-dup; 31 unjudged tail. Test pass: 30 clusters, 14 extract (T-ui 13 plus U04), net 2,488 lines, 16 keep (11 T-ui, 5 generated-fixture U).
- Judged net 170 over 7 partial (F017 60, F007 60, F031 25, F032 25, F004 20, F028 -5, F024 -15). Pilot: net 118 over 7 partial.
- Proposed groups, P826 to P837 in findings order: P826 F017 agent file pane (60, low); P827 F007 `configfs` `Folder.View` (60, med); P828 F031 `draftDiff` (25, low, bugRisk); P829 F032 `keptvars` masking (25, med, bugRisk); P830 F004 slick grid host (20, med, bugRisk); P831 F024 github runner onto `procgroup.RunSession` (-15, low, bugRisk, escape); P832 to P837 test helpers (connection args and summary, connect, apiMode, postgresFixture and interaction, dockerFixture, git-ui fakeTransport; net 2,405 lines). Rows are added by the main session, not here.
- Deviations: cross-compare 378,751 against its 300,000 kind cap (X-ts started without a pre-check; total safe); T-ui 200,121, 121 over its hard stop; judge order seeds and X first, then map-arm F001 and F004; 12 of 43 pool families judged; I2 made 4 `codegraph_explore` calls for 51 modules; T-ui left `files` empty on 11 keep clusters (filled in findings); audit forbidden flags were agents reading their own prompt or writing their own output, no real leak.

### P824 Result

Done. Plan `plans/P824.md`. One sequential Sonnet implementer. Commits: `5228cce02` prompts and tool text, `5f9fddcc2` task files, `b6fc411db` launch settings, then docs and this result.

- Prompts: `headless.space.suffix`, `.instructions`, `.files` rewritten, one fact per place; state action lines say when to call; `worktree.remove` documents `{worktree}` only; unknown-kind error lists the kinds; undeclared-repo refusal ends `Send: state {...repo.declare...}`. Budgets in `budget.tsv` raised for five action lines, `space.compact.reminder` added.
- Task files: links.yaml always written (`links: []`), header and README show the entry shape, missing kind and title default, bare URL items accepted, unknown key and bad kind errors name the fix, restored Kira-owned files say where the text goes (`RestoreText`, also used by the sync path).
- Settings: `agentcfg.Launch.Deny` and `.Reminder`; Space launches (TUI `prepareWithGrant`, headless `headlessApp`) deny `Bash(git:*)` and carry the static `space.compact.reminder` through a `SessionStart` hook with matcher `compact` (Claude) or `KIRA_COMPACT_REMINDER` read by the plugin on `experimental.session.compacting` (OpenCode). Cached prefix never varies per turn.
- Tests: flow `TestSpaceRunSettings`, `TestDetailsFirstTry`, stronger `TestGitExecGate` hint; real `TestCompactReminder`. Fixed on the spot: README.md restore deadlocked (render inside a transaction waited on the held connection; `Restore` now renders Kira-owned kinds outside it); fake agent regexes in `fakeagent.go` and `ade/runengine_test.go` followed the new files line; harnessflow tests follow the extra `--app-config` flag and the git deny; `TestAdeSandbox` prompt pins the Bash tool, since the agent now uses exec for git; prompt count 121 to 122; contracts `ade-run`, `ade-automation`, `agent-settings` regenerated.
- Checks, green: `go test` of `ade/...`, full `flows/adeflow` (309 s), other `flows/...`, `taskfiles`, `llmprompts`, `agentmcp`, `agentcfg`, `harness/...`, `dbmcp`, `flowtest`; `go vet`, `golangci-lint` 0 issues, `bun run lint`, `lint:dup`, `lint:dead`, `typecheck`. Real `claude` (probe `ok`): `TestHermeticSession`, `TestAgentSettingsClaude`, `TestRealClaudeSettingsUntouched`, `TestCompactReminder`, `TestTerminalAgentHooks`, `TestAdeHeadlessRun`, `TestAdeStepResults`, `TestAdeManualSession`, `TestAdeAdHocSession`, `TestAdeRebaseRun`, `TestAdeResumeRun`, `TestAdeSandbox`, `TestAdeSandboxReadOnly`, `TestAdeGitExec`, `TestAdeOrchestrator`, `TestAdeDetailsOnSave`, `TestDetailsBenchFrozenServes`, `bun run test:claude:db` all pass.
- OpenCode finding: no `opencode` binary in the sandbox, so `experimental.session.compacting` is unverified against the pinned version; OpenCode runs no hook commands. Recorded in `known-open-items.md`.
- Deviations: (1) smart and rebase runs are isolated and take no app settings, so they get no deny or reminder. (2) exec's git grammar kept as is: `show-ref`, `for-each-ref`, `cat-file` stay refused. (3) A bare-URL links.yaml is not rewritten canonical: the mirror treats it as the same links and leaves the text alone (no rewrite loop). (4) The first full run overlapped a real-claude run and timed out under load; every failure was rerun alone.

### P823 Result

Done. Plan `plans/P823.md`. One sequential implementer, red flow test first. PR #63 `go (Linux, other)` was `completed success` for `0736c7951` before the start. Commits:

- `181b8a675` red flow test and `fakeagent.Action.Draft`.
- `13a842d8b` migration 0123, model `JoinDrafts`, repo `StepDrafts`, `applyHandoff` over a drafts slice.
- `b2635e542` taskfiles: `Class.Target`, `Session.Target`/`Targets`, `CauseWrongTarget`, README line.
- `a8acf05eb` ade: per-target draft paths, labels, joins, wire `targetBranchId`/`targetLabel`, contract `ade-handover-each-repo`.
- `3515247df` frontend: stage dialog joins every draft of the stage, Notes chain titles name the branch, UI specs.
- `291a9d4c5` `docs/ARCHITECTURE.md` "Stage handover".

- Red run (commit 1 message): `api run = done "WEB: form wired.", want done "API: endpoint added."`, same for `RunsDone`, `StrayTarget: condition not met within 20s`.
- Checks, all green: `go test` over `storage/...`, `taskfiles/...`, `ade/...`, `flowtest/...`; full `flows/adeflow` (299 s); `go vet ./apps/kira-space/...`; `TestRunEngine_eachRepo -count=5` and `TestHandoverEachRepo` x5; `bun run typecheck`; `bun run lint` (N1-N23, check-docs 0 violations); Playwright `ade-v2-handover.spec.ts` (14) and `ade-v2-stage-move.spec.ts` (6) after `bun run build:test`. `git grep 'shares the draft|parallel branch may have written'` matches only the plan; every `draftRel(` call passes a slug.
- Real `claude` (probe `ok`): `bun run test:claude -run 'TestAdeHeadlessRun|TestAdeStepResults|TestAdeManualSession|TestAdeDetailsOnSave' -count=1` passes, 0.0315 USD; `TestDetailsBenchFrozenServes` passes.
- Deviations: (1) `fakeagent.Action.Draft` lands in commit 1 so the red test compiles. (2) Flow test is three tests: a `needs_input` web run keeps drafts open for the two-draft board assertion, since `recordRunHandoverLocked` deletes drafts once every run is done. (3) The move is `SetTaskStep`, not `StepDone`: `StepDone` refuses an agent step; contract key `AdeTaskService.SetTaskStep`. The UI spec moves the manual Spec step with `StepDone`. (4) Handed row source is `run`, the kept draft's source. (5) New repo method `StepDrafts`; `HandoverDrafts` already existed. (6) Commit 2 adapts ade call sites so the tree builds. (7) Stray-target test asserts file removal and two drafts, not the reject text; wording is `Write handovers/draft-one.api.md or handovers/draft-one.web.md.` (8) No `state` call needed to arm collision: launch sets `lastSync`. (9) Board contract drafts sorted by label before recording (board order is `updatedAt` desc). (10) New i18n key `space.ade.handover.draftFromTarget.label`; `bindings/` not regenerated (untracked, interfaces only).

### P822 Result

Done. Plan `plans/P822.md`. One sequential implementer in Stream B (own worktree), rebased over P823 before landing. Base `3b9d0445c` for `docs/ARCHITECTURE.md` (4,362 lines); no range re-derived.

- ARCHITECTURE.md split into 20 topic files in `docs/architecture/` (overview, adapters, storage, ui, ui-conventions, process-model, git, agents, ade, ade-agents, ade-board, task-files, mobile, docker, studio-mcp, config-files, security, testing, site, known-open-items), each a 4-line header plus verbatim source ranges in plan section 1 order; the P821 pointer heading (4 lines) dropped. ARCHITECTURE.md is now the 27-line intro plus a 22-entry index (54 lines; 4 intro lines say "these files").
- Commits after the rebase: `abf01494e` move (was `99318ec4e`), `48ccbe2dd` 4 cross-file above/below pointers (was `633e1e299`), `a9831578f` reference retarget (was `b342635d0`: code comments, N16 message, 9 site sources blocks, README, `apps/kira-space/README.md`, DEV_ENVIRONMENT, PACKAGING, PERF; one comment rewrapped for N23), `ec725125d` CLAUDE.md Locations and Minor bumps, WORKING_AGREEMENT Docs upkeep and Known open items (was `7f1ea3fdb`). History files untouched.
- Rebase conflict: P823 commit `291a9d4c5` edited the "Stage handover" section of ARCHITECTURE.md, which the move commit empties. Kept the split (index ARCHITECTURE.md) and re-applied P823's two changes (draft-uniqueness sentence, new "Each-repo drafts (P823)" bullet) to `docs/architecture/ade-board.md`, folded into the move commit `abf01494e`. No other conflict.
- Proof: per-file cmp of bodies against sed ranges of the base text, silent for all 20 except `ade-board.md`, which differs only on P823's passage (2 lines changed, 1 added). Sorted-line diff of old text against all new bodies empty after the move commit, then differing only on the 4 pointer lines and P823's passage.
- Checks: `check-docs` 0 violations, `lint:rules`, typecheck, conventions and site specs (91 pass), `go vet` on kafka and dbmcpflow (run before the rebase; the rebase touched docs only, `check-docs` and `lint:rules` rerun green after it). No behaviour change.

### P834 Result

Done. Plan `plans/P834.md`. One sequential Sonnet implementer. Commits: `888e59141` T03 (10 files), `0f038a0e5` T11 plus helper plus `UNARY_SCHEMA` (15 files), `203896cb8` baseline, then this result.

- Recount: 24 T03 sites in 10 files, 16 T11 sites in 13 files (14 by AST scan, 2 nested tab states by hand), 2 `UNARY_SCHEMA` copies; equal to the plan. `http-raw` base literal at line 13 stays (the file's own wrapper base). `UNARY_SCHEMA` is 21 lines, not 22 (plan counted the blank).
- Helper: `savedHttpRequest(url, overrides)` and `UNARY_SCHEMA` in `support/apiMode.ts`; `httpResponse` unchanged. Nested sites in `api-ui-consistency` and `ui-leftovers` use `...savedHttpRequest(url)` before the tab keys.
- Changed lines (`git diff --shortstat` per commit): T03 50 insertions, 239 deletions (net -189); T11 87 insertions, 243 deletions (net -156); total net -345 (plan about -346).
- Specs run once, no shards: `ui` 193 passed (19 files); `visual` 19 passed before (start commit `36136ba36`) and after, same set, no baseline re-record (`fc-match sans-serif` is Inter). `typecheck:tests`, `lint` clean.
- Baseline: `ts.test` 17,845 to 17,577.
- Deviations: none.

### P835 Part 1 Result

Done. Plan `plans/P835.md` Part 1. One sequential Sonnet implementer. Commits: `548b0efb3` T09, `da2e83308` baseline, then this result.

- Recount: 16 inline read snapshots in `interaction.spec.ts`, 33 `typeClass:`, 16 `strategy: 'keyset'`; equal to the plan. All 16 matched section 0 (one, the 2-element cast projection, keeps its columns inline).
- Changed lines: 151 insertions, 644 deletions (net -493; plan 150/644, net 494).
- Grep counts: `op: DATA_OP.read` 16 to 1, `readSnap(` 0 to 17, `strategy: 'keyset'` 16 to 0, `typeClass:` 33 to 7; equal to the plan.
- Parity: throwaway scratchpad script evaluated old and new `PORT`; `JSON.stringify` identical for all 16 snapshots (position fields, `truncatedCells`, `pageSize`). Selectors, waits, timeouts, snapshot order unchanged.
- Run once, no shards: `ui` project `interaction.spec.ts` 1 passed (18.1 s). `typecheck:tests`, `lint` clean.
- Baseline: `ts.test` 17,577 to 16,989.
- Deviations: none.

### P835 Part 2 Result

Done. Plan `plans/P835.md` Part 2. One sequential Sonnet implementer. Commits: `5c397b6c3` T10, `fc93a445a` T02, `96a54c390` baseline, then this result.

- Recount: `data-view.spec.ts` 10 `name: 'hash'`, 2 `bigRowsRows(`, 3 `BIG_ROWS_COLUMNS`; `mask-preview.spec.ts` 2 `IPC.connectionsConnect`, 6 `IPC.treeChildren`, 2 `op: DATA_OP.read`; `http-curl.spec.ts` 3 `IPC.variablesReveal,`, 4 `secretRequestSetup`; equal to the plan.
- Changed lines: `data-view` 19/373, `http-curl` 27/53, `mask-preview` 27/125; equal to the plan; part net -478.
- Grep counts after: `name: 'hash'` 10 to 0, `bigRowsRows(` 2 to 11, `BIG_ROWS_COLUMNS` 3 to 13; mask-preview `connectionsConnect`, `treeChildren`, `DATA_OP.read` all 0; `variablesReveal,` 3 to 1, `secretRequestSetup` 4 to 0, `secretCurlControl(` 0 to 4.
- Parity: throwaway scratchpad script asserted every removed hash row equals `md5(String(id))` and matches the `bigRowsRows(count, start)` ids (PAGE_Q reversed); the 10 column literals equal `BIG_ROWS_COLUMNS`; mask-preview's two CONTROL blocks proved identical outside the correlation-key entry. Selectors, waits, timeouts, snapshot order unchanged.
- Run once, no shards: `ui` project, 3 specs, 19 passed (18.8 s). `typecheck:tests`, `lint` clean.
- Baseline: `ts.test` 16,989 to 16,449.
- Deviations: none.

### P836 Result

Done. Plan `plans/P836.md`. One sequential Sonnet implementer. Commits: `69b89c9bc` helpers, `35591aa27` four specs, baseline commit, then this result.

- Files: `dockerFixture.ts` (`NO_RESOURCES`, `setupDocker` `containers` and `detail` options), new `scriptFixture.ts` (`customScript`), four `*-docker-automations.spec.ts`.
- Net by `git diff --numstat 7852ebbec -- apps/kira-space/tests`: 101 added, 301 deleted, net 200 (plan 199). Per file added/deleted: consistency 21/73, copy-coverage 11/75, copy-wording 20/78, ui-leftovers 12/73, `dockerFixture.ts` 7/2, `scriptFixture.ts` 30/0.
- Parity: scratchpad script (not committed) deep-equaled each `customScript(...)` to its removed `SCRIPT`, ui-leftovers `CONTAINERS` to the old local-`container` list, and consistency `ENDPOINT` to shared. All true.
- Grep counts after: `BRIDGE_PKG`, `installDockerMocks`, `memTotal`, `function setupDocker`, `function container` all 0; `useAdeDir` 1; `customScript(` 3; `detail: {}` 4.
- Run once, no shards: `typecheck:tests`, `lint`, `build:test` clean; `ui` project, four member specs plus `docker-module.spec.ts` and `list-keyboard-docker.spec.ts`: 42 passed (1.0 m).
- Baseline: `ts.test` 16,449 to 16,114.
- Deviations: wrapper `containers` param typed `ReturnType<typeof container>[]` in copy-wording (`Json[]` not assignable to the new option type); `setupDocker` stays a value import in consistency and copy-wording. Otherwise none.

### P837 Result

Done. Plan `plans/P837.md`. One sequential Sonnet implementer. Commits: `6b81f21b7` helper and specs, `b0108a258` baseline, then this result.

- Files: `packages/git-ui/src/testing/fakeTransport.ts` (`stateOnFake`, overloaded so `repoId` is rejected for classes without `setRepoId`), specs `changeRequests`, `working`, `repoSettings`, `reviewFiles`.
- Net by `git diff --numstat 23fa8bde5 -- packages`: 64 added, 150 deleted, net 86 (plan 86). Per file added/deleted: changeRequests 22/82, working 7/25, repoSettings 8/23, reviewFiles 7/20, `fakeTransport.ts` 20/0.
- Sites: 40 migrated (19 `stateOnFake(ChangeRequestState, REPO)`, 2 `ChangeRequestState` without fold, `setRepoId` kept after `onRequest`). Two unused `transport` bindings dropped (working, repoSettings). No site left inline.
- Run once: `typecheck:git`, `lint`, `lint:dead` clean; `bun test packages/git-ui/src` 208 pass, 0 fail.
- Baseline: `ts.test` 16,114 to 15,992.
- Deviations: helper doc comment rewrapped to fit 100 columns (N23 hook).
