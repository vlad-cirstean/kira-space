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
