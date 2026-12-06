# P811 fix: flow scores vs §5.4

Diagnosis only, no source edited. Head `32981738b`. Experiments ran in scratch worktree off head;
tracked tree untouched.

## Setup

- Tracked index has no `flows/` (§7.3 commits only on pass). Scored a scratch copy after
  `bun scripts/dedup/maprefresh.ts --dir <copy>`: 4,487 flows, 317 flow files.
- Reproduced implementer figures exactly: labelled qA 9, qB 10, A→B 8, B→A 9; stub qB 7, A→B 2,
  B→A 9.

## Facts

1. No prototype ever scored flow mode. Prototype files (`p811/flows.ts`, `base.ts`, `stubbase.ts` in
   orchestrator scratchpad) only group flows and score symbols-only baseline (§5.3). §5.4 bars are
   targets, never measured. "Prototype text differs from §4" is not the cause.
2. Non-regression bars (0.669 / 0.857 / 0.447) are P810's 45-query subset ("all members labelled")
   less 0.010. `scoreFind` checks `FIND_PASS` against all 47 queries. At `045e83a89` all-47 figures
   are 0.650 / 0.830 / 0.459, so symbols-only baseline fails its own bar. Current flow text: all-47
   0.677 / 0.851 / 0.479 (FAIL hit@10), subset 0.703 / 0.867 / 0.478.
3. `stubCondition` desc is `name+signature`, src `s` (§5.2 wording). A freshly written entry that
   `dup:map:refresh` indexes gets `unitInfos` desc: `name+signature; first doc sentence`, src `d`.
   §5.2 stub is harsher than real code with a doc comment.

## Cause

Flow semantic vector embeds one long string (`head: desc. steps:` up to 8 `label: desc`).
bge-small on that multi-topic string gives a diluted vector; for a stub entry head is a signature.
Semantic rank of best B-holding flow among all 34k pool rows, stub A→B query (`exp.ts`):

| pair | text embed | member centroid |
|---|---|---|
| FP01 | 562 | 40 |
| FP02 | 9 | 10 |
| FP03 | 23 | 18 |
| FP04 | 152 | 60 |
| FP05 | 30 | 18 |
| FP06 | 474 | 14 |
| FP07 | 397 | 64 |
| FP08 | 265 | 787 |
| FP09 | 12 | 5 |
| FP10 | 978 | 1066 |

Labelled A→B misses (FP01 fused 16, FP06 fused 14) are this cause; flow text variants (drop
signature, member labels moved) keep the long-string embedding, so they cannot help.

## Fix

Flow semantic vector = L2-normalised mean of entry and member row vectors (`covers`), all already in
vector cache. FTS text, `fuse` (k 60, arms 30), folding unchanged.

- `find.ts` `createFinder`: after row vectors load, flow vector `i >= symbols` = normalised sum of
  `rowVecs` of `pool.rows[i].covers` keys.
- `flows.ts` `indexTexts`: symbol texts only (flows add no vectors; first run needs no
  `dup:vectors` for flows). Drop `FlowText.embed`.
- Plan §4 "Flow embed text" bullet: replace with centroid rule. No query- or pair-specific term, no
  weight tuned to pairs (pure mean, no parameter).

Measured (scratch, deterministic flows):

| metric | bar | text (now) | centroid |
|---|---|---|---|
| labelled qA | 9 | 9 | 9 |
| labelled qB | 9 | 10 | 10 |
| labelled A→B | 10 | 8 | 10 |
| labelled B→A | 9 | 9 | 9 |
| stub qB | 6 | 7 | 7 |
| stub A→B | 5 | 2 | 3 |
| stub B→A | 7 | 9 | 9 |
| find all-47 MRR / hit@10 / ident | 0.669 / 0.857 / 0.447 | 0.677 / 0.851 / 0.479 | 0.676 / 0.872 / 0.479 |
| find subset-45 | same | 0.703 / 0.867 / 0.478 | 0.695 / 0.889 / 0.478 |

Centroid passes every bar but stub A→B; `--score-find` PASS on both views. Labelled FP01 A→B sits at
rank 10 (edge). §9 sample `inline cell input that commits on enter or blur` prints `VariableCell`
flow holding `SecretCellInput`.

## Unreachable: stub A→B ≥ 5

Best honest figure 3 (FP02, FP06, FP09); 4 with real stub desc (fact 3, adds FP10).

- A's text summarises behavior that B keeps in its unlabelled entry body, not in member labels:
  FP05 pending/live sessions in `CloseWindow`, FP07 socket bind and HTTP start in `New`, FP08
  relaunch and install in `setupDocker`, FP04 delete and pointer clear in `RejectEdit`.
- Member rows alone do not match A: best member semantic rank FP05 243, FP07 204, FP08 10,990,
  FP04 11 but FTS flows-only 51; B flow FTS rank among flows FP03 50, FP04 51, FP05 54, FP10 64.
- A's own neighbourhood (A, file siblings, A's tests, caller flows) fills the top 10: FP05 stub top
  10 is all `internal/docker`. Excluding rows that hold A from top 10 changes no stub miss.

Candidates tried (scratch, all bars):

| candidate | lab qA | lab A→B | stub A→B | find all-47 MRR / hit@10 |
|---|---|---|---|---|
| kind-balanced RRF (4 arms: fts/sem × symbol/flow) | 8 | 9 | 2 | 0.667 / 0.851 |
| text + flow score adds entry RRF | 9 | 9 | 2 | 0.550 / 0.851 |
| text + flow adds max member RRF | 8 | 10 | 3 | 0.513 / 0.851 |
| centroid + text vector (weight n) | 9 | 9 | 2 | 0.661 / 0.851 |
| centroid + kind-balanced RRF | 8 | 9 | 3 | 0.674 / 0.894 |
| centroid (fix) | 9 | 10 | 3 | 0.676 / 0.872 |
| centroid, real stub desc | 9 | 10 | 4 | 0.676 / 0.872 |
| centroid, real stub desc, max member RRF | 8 | 10 | 5 | 0.519 / 0.851 |

Only last row reaches 5. It fails labelled qA (8) and find MRR (0.519), and its stub needs the §5.2
change. No honest variant meets all bars.

## Owner decisions

1. Accept centroid with stub A→B 3 of 10 (bar 5 not met), or 4 of 10 if §5.2 stub takes refresh's
   real desc (`name+sig; doc`).
2. Bar 5 needs B's behavior in text: label stub-entry flows (§6, AI spend) before scoring, so stub
   bars gate only labelled flows; or rescope stub A→B.
3. `FIND_PASS`: check bars on 45-query subset they came from, or rebase bars on all-47 figures
   (0.640 / 0.820 / 0.449). Centroid passes either way.
