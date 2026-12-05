# P808 results (partial)

Status: not complete. Not run: e (token part), f, d, b, a, a3.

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

## (e) Refresh cost: deterministic parts PASS, token part not measured

- Stale per commit over 30 commits: mean 2.63, p90 4. Totals: changed 76, added 3, removed 1, moved 0.
- Recall 80 / 80 = 1 (threshold 1.00). False-flag rate 0 / 76 = 0 (threshold <= 0.02).
- Check, whole repo 5,198 files / 30,917 units: clean 138 ms; 5 edited files warm 990 ms (threshold <= 2000); first run after edits 8827 ms.
- Commits per week 688.5; entries per week 1813.
- Break-even 882 fresh per entry; refresh agents not run, no per-entry measurement.

## (f) Adjudicator precision: not run

## (d) Retrieval: not run

## (b) Mapper model: not run

## (a) Replay: not run

- Cases: 22 positive, 4 negative, source clusters 22, chapter granularity 0; dropped 5 candidate(s) (every member introduced in one commit).

## Decision

- Matched section 6 row: none. undecided: (a) not run, (f) not run; section 6 needs both.
- Mapper model: undecided, (b) not run.
- Search layer: undecided, (d) not run.

## Token estimate

- Remaining slices: 108 prod, 38 test. Opus map: fresh 31.46M, total 496.52M (178k / 322k fresh per slice, P807 round 2).
- Sonnet map: not measured, (b) not run.
- Mapper chosen: undecided.
- K: n/a (cluster agent logs not located in this checkout).
- J: 117.96M fresh projected (257 per member line x 28,137 / 0.0613 member lines), capped figure 1.15M.
- Refresh per week: not measured (1813 entries per week, break-even 882 fresh per entry).
- Limited rows: scale the map lines to the slices in scope.

## Spend

- c: fresh 0.00M, total 0.00M, cap 0.00M
- e: fresh 0.00M, total 0.00M, cap 0.40M
- d: fresh 0.00M, total 0.00M, cap 0.50M
- f: fresh 0.00M, total 0.00M, cap 1.50M
- b: fresh 0.00M, total 0.00M, cap 2.20M
- a: fresh 0.00M, total 0.00M, cap 10.00M
- a3: fresh 0.00M, total 0.00M, cap 4.20M
- reserve: fresh 0.00M, total 0.00M, cap 1.20M
- Phase: fresh 0.00M, total 0.00M, cap 20.00M

## Open questions for the owner

Owner spot-check list not produced ((f) not run).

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


## Deviations

- Audit pattern `catalog` narrowed to the artifact path because it matched source comments; F1 run kept, not discarded.
