# P808 results (partial)

Status: not complete. Experiments needing spawned agents ((d), (f), (b), (a), (a3)) did not run:
the implementer session had no agent-spawn tool. No §6 verdict. No map, mapper model or search
layer decided. Fresh tokens spent: 0 of 20.0M (`testdata/p808/spend.jsonl` absent).

## Setup

- Base `4eb229a96`, chapter head at implementation start `f70dd6a86`.
- History clone: `p808-history.git`, full bare, 266 MB (under 2.5 GB). `4eb229a96` fetched from the
  chapter worktree (it is not on origin). Worktree `p808-case-a` at `75abb8d7c`, CodeGraph index.
- `v0330-p807-gate` removed: its 2 uncommitted paths (`P807-ledger.md`, `ledger.json`) are
  generated and byte-identical to the tracked copies.
- Harness committed: `usage.ts` (log, sum, audit), `budget.json` (caps per §7), stage `P` in
  `status.ts`, exports (`fileUnits`, `readSignals`, `isGateCluster` (was `isConfirmed`; renamed to stay under the dup ratchet name families), `capabilityKind`, `openIndex`),
  `marginal.ts`, `stale.ts` + spec, `adjsample.ts`, prompts `p808-label.md`, `p808-refute2.md`.
  Gate rerun after the refactor: unchanged (C 39, E 6,697).

## (c) Marginal value: PASS

| Class | confirmed count | confirmed netLoc | all 209 count | all 209 netLoc |
|-------|----------------:|-----------------:|--------------:|---------------:|
| det-found | 18 | 261 | 105 | 259 |
| map-only | 21 | 289 | 103 | 286 |
| neither | 0 | 0 | 1 | 0 |

- s_m = 289 / 550 = 0.525 vs threshold 0.409 (s_m x 5,506 = 2,893 vs 2,251). PASS.
- Map-only confirmed clusters 21 vs 5; families 7 (app, concurrency, data, db, net-ipc, text, ui)
  vs 2. PASS.
- Confirm rate: map-sourced 29 / 118 = 0.246, signal-sourced 10 / 91 = 0.110.
- Output: `testdata/p808/c/results.json`.

## (e) Refresh cost: deterministic parts PASS, token part not measured

- Range: `chapter/v0.3.29`, 30 most recent non-merge source commits, `cd9397ff7`..`fa9d3ffeb`
  (`testdata/p808/e/range.txt`). Chapter branches before `4eb229a96` all have >= 30.
- Stale (changed + added) per commit: mean 2.63, p90 4. Totals: changed 76, added 3, removed 1,
  moved 0.
- Recall 80 / 80 = 1.00 (threshold 1.00). False-flag rate 0 / 76 = 0% (threshold <= 2%).
- Check: whole repo 5,198 files, 30,917 units. Clean 0.14 s. Five edited files, index already
  synced (warm): 0.99 s (threshold <= 2 s). Observation: first run after the edits pays
  `codegraph sync`, 8.8 s total; the threshold read "warm" as index synced.
- Commits per week: 2,754 source commits in the 28 days before `4eb229a96` / 4 = 688.5.
  Entries per week = 1,813.
- Refresh fresh per week not measured (needs the two refresh agents). Break-even: 1.6M / 1,813 =
  882 fresh tokens per entry. Proxy only, not a measurement: P807 round-2 fresh over the 2,286
  calibration records is 967 per record for Opus (7 x 178k + 3 x 322k) and 735 for Sonnet
  (10 x 168k).
- Output: `testdata/p808/e/{units.json,results.json,check.json}`.

## (f) Adjudicator precision: not run

Sample committed: `testdata/p808/f/sample.json` (15 confirmed, 15 not-duplicate, 10 keep, 8 batches
F1-F8), units in `testdata/p808/units.json`. Labeller and refute prompts written. No labels.

## (d), (b), (a), (a3): not run

Need Opus and Sonnet agents; none could be spawned. (d) needs `find.ts`, `retrieval.ts`,
`words.ts`; (b) needs `calibrate.ts --run`; (a) needs `replay.ts`, planner and case prompts; none
built.

## Decision

None. §6 needs (a) or (a3), (f). Run order on resume: (f) labels, (d), (b), (a), then (a3) if (a)
passes. (c) and (e) deterministic results stand.

## Spend

Fresh 0 of 20.0M; total 0. No stop-rule event.

## Open questions for the owner

Owner spot-check list not produced ((f) not run).
