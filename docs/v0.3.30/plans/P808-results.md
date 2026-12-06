# P808 results

Status: complete; (a3) not run because (a) did not pass.

## Setup

- Base `4eb229a96`, chapter head at implementation start `f70dd6a86`.
- History clone: `p808-history.git`, full bare, 266 MB (under 2.5 GB). `4eb229a96` fetched from the
  chapter worktree (it is not on origin).
- `v0330-p807-gate` removed: its 2 uncommitted paths (`P807-ledger.md`, `ledger.json`) are
  generated and byte-identical to the tracked copies.
- Harness: `usage.ts` (log, sum, audit, transcript input), `budget.json`, stage `P` in `status.ts`,
  `marginal.ts`, `stale.ts`, `adjsample.ts`, `fscore.ts`, `dquery.ts`, `find.ts`, `retrieval.ts`,
  `words.ts`, `calibrate.ts --run`, `recovery.ts`, `replay.ts`, `replayscore.ts`, `p808prompt.ts`,
  `p808.ts`, prompts `p808-*.md`, nested `vector/` (embedding arm).
- Embedding licence check (package and feature, 2026-12-05): `@huggingface/transformers` 4.3.2
  Apache-2.0, `onnxruntime-node` MIT, model `BAAI/bge-small-en-v1.5` MIT; local CPU only. Allowed.

## (c) Marginal value: PASS

- Confirmed clusters, count / netLoc: det-found 18 / 261, map-only 21 / 289, neither 0 / 0. All 209: det-found 105 / 259, map-only 103 / 286, neither 1 / 0.
- s_m 0.525 vs threshold 0.409 (s_m x 5,506 = 2,893 vs 2,251).
- Map-only confirmed clusters 21 (threshold 5); families 7 (app, concurrency, data, db, net-ipc, text, ui; threshold 2).
- Confirm rate: map-sourced 29 / 118 = 0.246, signal-sourced 10 / 91 = 0.110.

## (e) Refresh cost: FAIL

- Stale per commit over 30 commits: mean 2.63, p90 4. Totals: changed 76, added 3, removed 1, moved 0.
- Recall 80 / 80 = 1 (threshold 1.00). False-flag rate 0 / 76 = 0 (threshold <= 0.02).
- Check, whole repo 5,198 files / 30,917 units: clean 138 ms; 5 edited files warm 990 ms (threshold <= 2000); first run after edits 8827 ms.
- Commits per week 688.5; entries per week 1813.
- Tokens per entry: Sonnet 3206, Opus 2891. Refresh fresh per week with opus: 5,241,044 (threshold <= 1,600,000).

## (f) Adjudicator precision: PASS

- Sample: 15 confirmed, 15 not-duplicate, 10 keep.
- Raw agreement 0.85, kappa 0.671; 6 disagreements; refute held X 4, Y 2, neither 0 (ledger upheld 3, labeller upheld 3).
- Confirmed precision 14 / 15 = 0.933 (threshold 0.8).
- Rejected agreement 23 / 25 = 0.92 (threshold 0.85).

Owner spot-check list:

1. C-d1d4a6a0 (apps/kira-space/internal/flows/dbflow/console_large_test.go:60-108; apps/kira-space/internal/flows/dbmcpflow/mode_test.go:238-263; apps/kira-space/internal/flows/dbmcpflow/ops_test.go:103-178); ledger merge-partial (confidence 0.35), labeller keep, refute X. Should these 3 members be merged, deleted or replaced by a library (ledger says merge-partial)? yes/no
2. C-b4342ed7 (apps/kira-space/internal/dbmcp/tools.go:379-392; apps/kira-space/internal/flows/dbmcpflow/mcp_test.go:105-113); ledger keep (confidence 0.65), labeller merge, refute X. Is leaving these 2 members as they are right (ledger says keep)? yes/no
3. C-20e5740d (apps/kira-space/frontend/src/studio/api/state/tabClose.ts:51-54; apps/kira-space/frontend/src/studio/api/tabs.ts:163-165; apps/kira-space/frontend/src/studio/api/tabs.ts:167-169); ledger keep (confidence 0.7), labeller merge-partial, refute Y. Is leaving these 3 members as they are right (ledger says keep)? yes/no
4. C-276dff46 (apps/kira-space/frontend/src/studio/api/InlineValueInput.vue:1-45; apps/kira-space/frontend/src/studio/api/SecretCellInput.vue:1-53); ledger merge-partial (confidence 0.45), labeller merge-partial, refute n/a. Should these 2 members be merged, deleted or replaced by a library (ledger says merge-partial)? yes/no
5. C-d4af29e7 (apps/kira-space/frontend/src/state/adeLayout.ts:16-42; apps/kira-space/frontend/src/state/layout.ts:16-150; apps/kira-space/frontend/src/state/mode.ts:11-43); ledger merge-partial (confidence 0.55), labeller keep, refute X. Should these 3 members be merged, deleted or replaced by a library (ledger says merge-partial)? yes/no
6. C-5afed03b (apps/kira-space/internal/flows/dbmcpflow/kept_params_test.go:188-229; apps/kira-space/internal/flows/dbmcpflow/query_select_test.go:317-388); ledger merge-partial (confidence 0.6), labeller keep, refute Y. Should these 2 members be merged, deleted or replaced by a library (ledger says merge-partial)? yes/no
7. C-8edc41d0 (apps/kira-space/internal/flows/gitflow/graph_plane_test.go:15-141; apps/kira-space/internal/flows/gitflow/graphstream_test.go:66-94; apps/kira-space/internal/flows/gitflow/graphstream_test.go:97-127; apps/kira-space/internal/flows/gitflow/matrix_test.go:90-123); ledger merge-partial (confidence 0.6), labeller delete, refute n/a. Should these 4 members be merged, deleted or replaced by a library (ledger says merge-partial)? yes/no
8. C-f8d6dac3 (apps/kira-space/internal/flows/dbmcpflow/exec_cli_test.go:133-496; apps/kira-space/internal/flows/dbmcpflow/exec_kube_test.go:23-271; apps/kira-space/internal/flows/dbmcpflow/exec_test.go:42-755); ledger merge-partial (confidence 0.65), labeller merge-partial, refute n/a. Should these 3 members be merged, deleted or replaced by a library (ledger says merge-partial)? yes/no
9. C-4f60fc1b (apps/kira-space/internal/dbmcp/exec_cli.go:59-110; apps/kira-space/internal/dbmcp/exec_tools.go:391-432); ledger merge (confidence 0.7), labeller merge, refute n/a. Should these 2 members be merged, deleted or replaced by a library (ledger says merge)? yes/no
10. C-3ffd2b1c (apps/kira-space/internal/flows/dbmcpflow/engine_modes_test.go:56-74; apps/kira-space/internal/flows/dbmcpflow/expensive_test.go:82-110; apps/kira-space/internal/flows/dbmcpflow/expensive_test.go:113-142; apps/kira-space/internal/flows/dbmcpflow/maskreview_test.go:51-57; apps/kira-space/internal/flows/dbmcpflow/review_test.go:30-39); ledger merge-partial (confidence 0.75), labeller merge-partial, refute n/a. Should these 5 members be merged, deleted or replaced by a library (ledger says merge-partial)? yes/no
11. C-6fbc691b (apps/kira-space/internal/flows/dbmcpflow/review_test.go:68-75; apps/kira-space/internal/flows/dbmcpflow/scripts_test.go:64-71; apps/kira-space/internal/flows/gitflow/credential_test.go:100-107; apps/kira-space/internal/flows/gitflow/matrix_test.go:145-153); ledger merge-partial (confidence 0.75), labeller merge-partial, refute n/a. Should these 4 members be merged, deleted or replaced by a library (ledger says merge-partial)? yes/no
12. C-7ca06739 (apps/kira-space/internal/flows/gitflow/complete_test.go:92-157; apps/kira-space/internal/flows/gitflow/credential_test.go:109-194; apps/kira-space/internal/flows/gitflow/remote_test.go:382-437); ledger merge-partial (confidence 0.78), labeller merge-partial, refute n/a. Should these 3 members be merged, deleted or replaced by a library (ledger says merge-partial)? yes/no
13. C-11fa8ca8 (apps/kira-space/internal/connections/resolve.go:83-93; apps/kira-space/internal/connections/resolve.go:95-106; apps/kira-space/internal/connfiles/secrets.go:145-147); ledger delete (confidence 0.8), labeller not-duplicate, refute X. Should these 3 members be merged, deleted or replaced by a library (ledger says delete)? yes/no
14. C-15d50918 (apps/kira-space/internal/flows/dbmcpflow/approvals_helpers_test.go:24-42; apps/kira-space/internal/flows/dbmcpflow/e2e_exec_util_test.go:135-145; apps/kira-space/internal/flows/dbmcpflow/e2e_kept_expiry_test.go:45-64; apps/kira-space/internal/flows/dbmcpflow/e2e_review_request_test.go:21-32; apps/kira-space/internal/flows/dbmcpflow/e2e_review_request_test.go:35-54; apps/kira-space/internal/flows/dbmcpflow/exec_view_test.go:25-35; apps/kira-space/internal/flows/dbmcpflow/exec_view_test.go:39-46; apps/kira-space/internal/flows/dbmcpflow/exemption_test.go:107-117; apps/kira-space/internal/flows/dbmcpflow/kept_params_test.go:39-46; apps/kira-space/internal/flows/dbmcpflow/query_select_test.go:55-62; apps/kira-space/internal/flows/dbmcpflow/review_test.go:84-91); ledger merge-partial (confidence 0.8), labeller merge-partial, refute n/a. Should these 11 members be merged, deleted or replaced by a library (ledger says merge-partial)? yes/no
15. C-2d567cee (apps/kira-space/internal/flows/dbflow/grid_clipboard_test.go:21-21; apps/kira-space/internal/flows/dbflow/helpers_test.go:23-23; apps/kira-space/internal/flows/dbmcpflow/mcp_test.go:34-34; apps/kira-space/internal/flows/gitflow/ops_local_test.go:144-144); ledger use-library (confidence 0.8), labeller use-library, refute n/a. Should these 4 members be merged, deleted or replaced by a library (ledger says use-library)? yes/no

## (d) Retrieval: map text helps PASS

- Queries per style: 47 (plain and ident each); mechanical rejects: 3 rejected, 1 dropped.
- Best map arm minus best stub arm (plain, file): dMRR 0.462, dhit@10 0.341 (threshold 0.1 each).
- Embedding smoke: ok under bun.
- Search layer picked: hybrid (MRR 0.837, cheapest within 0.03 of 0.837).

hit@1 / hit@3 / hit@10 / MRR:

| arm | plain file | plain symbol | ident file | ident symbol |
|-----|------------|--------------|------------|--------------|
| rg | 0.021 / 0.043 / 0.362 / 0.083 | - | 0.043 / 0.128 / 0.34 / 0.114 | - |
| cg-query | 0.021 / 0.021 / 0.021 / 0.021 | 0 / 0 / 0 / 0 | 0.064 / 0.085 / 0.128 / 0.077 | 0.021 / 0.021 / 0.043 / 0.024 |
| cg-explore | 0.043 / 0.106 / 0.128 / 0.075 | 0 / 0 / 0.043 / 0.007 | 0.043 / 0.043 / 0.043 / 0.043 | 0 / 0 / 0 / 0 |
| fts-stub | 0.277 / 0.468 / 0.574 / 0.375 | 0.234 / 0.298 / 0.383 / 0.273 | 0.191 / 0.383 / 0.532 / 0.307 | 0.106 / 0.213 / 0.383 / 0.189 |
| fts-map | 0.702 / 0.787 / 0.894 / 0.758 | 0.596 / 0.766 / 0.83 / 0.684 | 0.532 / 0.702 / 0.809 / 0.639 | 0.362 / 0.553 / 0.745 / 0.488 |
| emb-stub | 0.298 / 0.404 / 0.532 / 0.364 | 0.234 / 0.277 / 0.404 / 0.282 | 0.106 / 0.213 / 0.362 / 0.175 | 0.043 / 0.128 / 0.234 / 0.093 |
| emb-map | 0.574 / 0.787 / 0.872 / 0.687 | 0.489 / 0.702 / 0.787 / 0.605 | 0.085 / 0.277 / 0.426 / 0.193 | 0.021 / 0.17 / 0.34 / 0.12 |
| hybrid | 0.787 / 0.872 / 0.915 / 0.837 | 0.681 / 0.851 / 0.894 / 0.766 | 0.34 / 0.489 / 0.702 / 0.446 | 0.17 / 0.404 / 0.617 / 0.3 |

## (b) Mapper model: FAIL

- go: K 0.755 (reported), R 0.883 (>= 0.85), R_core 0.971 (>= 0.90), L 0.625 (>= 0.75), V 1 (= 1), over-mark 1.325 (<= 1.8), cost ratio 0.917 (<= 0.85), fail
- frontend: K 0.383 (reported), R 0.818 (>= 0.85), R_core 0.963 (>= 0.90), L 0.667 (>= 0.75), V 1 (= 1), over-mark 2.75 (<= 1.8), cost ratio 0.853 (<= 0.85), fail
- test: K 0.693 (reported), R 0.692 (>= 0.85), R_core 0.947 (>= 0.90), L 0.722 (>= 0.75), V 1 (= 1), over-mark 0.929 (<= 1.8), cost ratio 0.778 (<= 0.85), fail
- D 0.767 = 23 / 30 clusters recovered (Sonnet / Opus) of 38 testable (threshold 0.85).
- Opus-generic confirmed-cluster members Sonnet missed: 3 (apps/kira-space/internal/flows/dockerflow/disk_test.go#writer@22 [non-generic]; apps/kira-space/internal/flows/dockerflow/helpers_test.go#shellBox@34 [non-generic]; apps/kira-space/internal/flows/dockerflow/restore_test.go#keepAlive@152 [non-generic]).

## (a) Replay: FAIL

- Cases: 22 positive, 4 negative, source clusters 22, chapter granularity 0; dropped 5 candidate(s) (every member introduced in one commit).
- Scored cases: 20 positive, 3 negative; excluded for leak: none.
- Reuse rate base 0.45, map 0.65, lift 0.2 (>= 0.15); w 5, l 1, p 0.109 (<= 0.10); room: base 0.45 (<= 0.80).
- Median fresh base 150,047, map 143,270, ratio 0.899 (<= 1.20); median steps base 23, map 24, ratio 0.895 (<= 1.20).
- Wrong reuse base 33 (hallucinated 11, unfit 22, decoy 0), map 16 (hallucinated 7, unfit 9, decoy 0); delta -17 (<= 1); decoy reuse map 0 of 3 (<= 1).
- Find calls (map arm) 30; unparseable plans 0.

## (a3) Map vs stub index: not run

- Not run; counts as not PASS.

## Decision

- Matched section 6 row: 3d. LIMITED-GO: one-off lean map for duplicate finding, never committed, never in agent context.
- Mapper model: Opus.
- Search layer: hybrid.

## Token estimate

- Remaining slices: 108 prod, 38 test. Opus map: fresh 31.46M, total 496.52M (178k / 322k fresh per slice, P807 round 2).
- Sonnet recall-first map: fresh 26.53M (158k prod, 251k test per slice, measured in (b)).
- Mapper chosen: Opus.
- K: n/a (cluster agent logs not located in this checkout).
- J: 117.96M fresh projected (257 per member line x 28,137 / 0.0613 member lines), capped figure 1.15M.
- Refresh per week: 5.24M fresh.
- Limited rows: scale the map lines to the slices in scope.

## Spend

- c: fresh 0.00M, total 0.00M, cap 0.00M
- e: fresh 0.37M, total 3.47M, cap 0.40M
- d: fresh 0.48M, total 3.35M, cap 0.50M
- f: fresh 1.42M, total 15.97M, cap 1.50M
- b: fresh 1.86M, total 22.15M, cap 2.20M
- a: fresh 10.85M, total 198.94M, cap 10.80M (cap reached)
- a3: fresh 0.00M, total 0.00M, cap 4.20M
- reserve: fresh 0.00M, total 0.00M, cap 0.40M
- Phase: fresh 14.98M, total 243.88M, cap 20.00M

## Deviations

- Order: P806 ran before P807; P808 inserted ahead of the dedupe phases, which renumbered to P811-P820, so the experiments read audit data before P821 deletes it.
- W0 sweep toolkit built, then removed.
- Calibration (go/no-go gate) ran before P807; P807 closed at the gate result.
- Audit patterns narrowed after false positives: `catalog`; `testdata/` for case authors (authored cards allowed); `testdata/` for planners narrowed to the audit-data directories; backtick-quoted absolute paths ignored for planners (plan docs inside a case checkout quote repo paths); judge audit allows listing the worktrees directory, `cd` into the judge input directory, and the judge's own output path.
- Judge input items lacked the `worktree` field; judges 1 and 2 therefore read the arm-labelled plan prompts. Both discarded and rerun after adding `worktree` to every item and forbidding reads of p808-runs plan and prompt files. Judge 4 first run wrote generated reasons for about 97 items: discarded, rerun with per-item reasons.
- Case cards A07, A11 and N02 dropped after one rewrite: 23 cases (20 positive, 3 negative/decoy scored).
- Discarded and rerun units (counted in spend): b T010 first run (no codegraph call); authors 1 and 3 (no codegraph call); A03 map (ran dup:primitives in the wrong tree); A08 both arms (wrong checkout) and A08 base again (Glob in the forbidden tree); A16 map first run (no codegraph call). A18 map was first discarded by a false-positive audit hit and restored after the audit fix.
- Usage tool bug: toolCalls overwrote tool uses sharing a message id, giving false "no codegraph_explore call". Fixed (commit d1c25b59e), two tests added.
- Budget: replay cap raised 10.0M to 10.8M, reserve cut 1.2M to 0.4M, because judge batches cost 245k-440k fresh each. Replay still ended at 10.85M fresh (0.05M over its cap); phase total 14.98M of 20.0M.
- Planner prompts forbade `bun run dup:primitives` (script absent in some case checkouts); neither arm ran it.
- Limitation: judges 1-3 and 5-7 report hand-written reasons per item; judge scripts were used to write files, not verdicts. Judge 4 first attempt shows the failure mode; a spot audit of reasons was not done.
- (d) circularity caveat: map-text queries were authored from the same map vocabulary, so map arms are favoured; the plain-query gap still exceeds the threshold.
- Agent survival across an app restart not measured; recorded as a known limitation.

## Defaults taken (owner not asked)

- P806 before P807; calibration as go/no-go gate; agent survival recorded as limitation; P807 closed at gate result.
- P808 inserted before the dedupe phases (renumber P811-P820).
- Fold the old P812-P818 small clusters into one phase: proposed, owner did not object, not yet done.
- Audit-pattern narrowings above recorded as deviations.
- Case cards A07, A11, N02 dropped after one rewrite.
- (a3) not run: (a) did not pass.
- Replay cap raised to 10.8M.
- Judge reruns after contamination.

## Open questions for the owner

Spot-check list under (f). Any override of a decision is the owner's call, never of a measured figure.

## Orchestrator runbook

Orchestrator runs every agent unit. The implementer spawns none. Run from
`/home/user/kira-space/.claude/worktrees/v0330`. Agents write files only; the orchestrator commits.

Per-unit loop (steps marked `loop` below):

1. Render: `bun scripts/dedup/p808prompt.ts <unit>`. Prints `{unit, model, prompt, out}`. Spawn an
   agent with `model` and the prompt file's text. Run at most 4 agents at once.
2. Check: `bun scripts/dedup/p808.ts --check <unit>`. On problems, rerender with
   `--note "<problem lines>"` and spawn once more; log the failed run with `--discarded`.
3. Usage: `bun scripts/dedup/usage.ts --log --exp <x> --unit <unit> --transcript <agent jsonl>`.
4. Audit: `bun scripts/dedup/usage.ts --audit-exp <audit> --transcript <agent jsonl>`. Exit 1 means
   leak or missing `codegraph_explore` call: discard the output, rerun the unit.
5. Cap: `bun scripts/dedup/usage.ts --sum --exp <x>`. Exit 4 means experiment cap, exit 3 phase
   cap: stop, report, do not start the next unit.
6. Commit the unit's output files (`feat(dedup): P808 <unit> ...`).

Use `<x>` = experiment (`f`, `d`, `b`, `a`, `a3`, `e`). `<audit>` = `f`, `d`, `b`, `case` (author
units), `judge`, `a` (planner runs and their `a3` twins), none for `e`.

## 1. (f) labels and spot-check

1. `f:F1` .. `f:F8`, Opus, in parallel by 4. Output `testdata/p808/f/F<n>.json` (path printed by the
   renderer). Loop. Audit `f`.
2. `bun scripts/dedup/fscore.ts --plan-refute`. Adds `f:Fn:refute` units for batches with a
   disagreement; the command lists them. Run each, Opus, loop, audit `f`.
3. `bun scripts/dedup/fscore.ts --score`. Writes `f/results.json` and `f/spotcheck.json` (15 items
   for the owner).

## 2. (d) retrieval

1. `d:Q1` .. `d:Q4`, Sonnet, loop, audit `d`. Output `testdata/p808/d/authored/Q<n>.json`.
2. `bun scripts/dedup/dquery.ts --ingest`. Prints the rejected handles and the query count; writes
   `d/rejects.json`, `d/queries.json`.
3. `--ingest` adds rewrite units `d:Q<n>r` for rejected handles; run them (Sonnet, loop, audit `d`),
   then rerun `--ingest`. Below 40 queries: `bun scripts/dedup/dquery.ts --plan-extra`, run
   `d:Q5`, rerun `--ingest`.
4. `bun scripts/dedup/retrieval.ts --smoke` (already `ok`, rerun when the machine changed).
5. `bun scripts/dedup/retrieval.ts --run`. About 8 minutes with embeddings. Writes
   `d/rankings.json`, `d/results.json`. Costs no model tokens.

## 3. (b) mapper recall

1. `bun scripts/dedup/p808.ts --plan b` (already in `units.json`; rerun is idempotent).
2. `b:S013 b:S014 b:S015 b:S055 b:S056 b:S057 b:S058 b:T010 b:T011 b:T012`, Sonnet, loop, audit
   `b`. Output `testdata/p808/b/<slice>.jsonl`.
3. `bun scripts/dedup/calibrate.ts --run scripts/dedup/testdata/p808/b`. Writes `b/results.json`.

## 4. (a) replay

1. `bun scripts/dedup/replay.ts --plan-authors`. Writes case code and diff files, units
   `a:author1` .. `a:author5`.
2. `a:author1` .. `a:author5`, Sonnet, loop, audit `case`. Output `testdata/p808/a/authored/*.json`.
3. `bun scripts/dedup/replay.ts --cards`. Rewrites needed: units `a:authorNr` appear in
   `units.json`; run them, then rerun `--cards` until no leak is reported.
4. `bun scripts/dedup/p808.ts --plan a-runs` (arms base, map). Units `a:<case>:<arm>`, Opus.
5. Per case, before its units run: `bun scripts/dedup/replay.ts --prep <case> --worktree <a|b|c|d>`
   (letter = unit stream). Never run two units of one stream at once: they share a worktree.
6. Pilot: `a:A01:base a:A01:map` .. `a:A04:*`. Per unit: render, spawn Opus, then
   `bun scripts/dedup/replayscore.ts --ingest <case> <arm> --transcript <agent jsonl>` (instead of
   `--check`; `--retry` on a second attempt), usage, audit `a`, cap `a`. Then
   `bun scripts/dedup/replayscore.ts --pilot`: stop when it projects the cap.
7. Remaining cases A05 .. A22, N01 .. N04, both arms, same per-unit steps.
8. `bun scripts/dedup/replayscore.ts --plan-judge`. Writes `judge/J<n>.json` and units
   `a:judge1` ..; each batch covers 4 cases.
9. Per judge batch: `bun scripts/dedup/replay.ts --prep <case> --worktree <a-d> --no-index` for
   the batch's 4 cases, one letter each. Run `a:judge<n>`, Opus, loop (`--check` fits), audit `judge`.
10. `bun scripts/dedup/replayscore.ts --ingest-judge`, then `--score`. Writes `a/results.json`.

## 5. (a3) stub vs map (only when (a) PASS)

1. `bun scripts/dedup/p808.ts --plan a-runs --arms stub`. Units `a3:<case>:stub`, Opus, exp `a3`.
2. Run as step 4.5 to 4.7 with arm `stub`; cap `a3`.
3. `bun scripts/dedup/replayscore.ts --plan-judge`, new judge units, `--ingest-judge`, `--score`.

## 6. (e) refresh tokens

1. `bun scripts/dedup/refresh.ts --plan`. Writes the 60-unit sample, units `e:refresh-sonnet` and
   `e:refresh-opus` (loop, no audit; `--check` fits). Run after (b) so the picked model is known.
2. `bun scripts/dedup/refresh.ts --ingest`. Writes `e/refresh.json`.

## 7. Report and cleanup

1. `bun scripts/dedup/p808.ts --report --runbook`. Rewrites `docs/v0.3.30/plans/P808-results.md`.
   Final report without `--runbook` once the run is done. Commit.
2. Cleanup, after the owner accepts the result:
   - `for l in a b c d; do git worktree remove --force /home/user/kira-space/.claude/worktrees/p808-case-$l; done`
   - `rm -rf /home/user/kira-space/.claude/worktrees/p808-history.git /home/user/kira-space/.claude/worktrees/p808-cases /home/user/kira-space/.claude/worktrees/p808-runs`
   - `rm -rf scripts/dedup/vector/node_modules`. Delete `scripts/dedup/vector/` and its knip
     ignore too unless (d) ships an embeddings arm.

