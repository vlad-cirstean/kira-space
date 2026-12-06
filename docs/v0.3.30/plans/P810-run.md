# P810 run log

Setup: 4 ref units (R-S056, R-S013, R-T010, R-S058), 56 map units prefiltered (18,897 cards).
Staged picks: M-go-prod M012, M-frontend M001, M-test-helpers M025, M-shared-lib M041.
Order: R-S056, M012, R-S013, M001, R-T010, M025, R-S058, M041.

Note (Implementer A): prefilter keep share on S056 0.829, T010 0.833 (gate 0.85, G1 reads it).

## Units
- R-S056 agent ae2e190b556591a02, 179,321 fresh / 218 cards = 822 per card, ingest clean, codegraph calls 10
- M012 agent a90aef1b764a7da2b, 178,445 fresh / 343 cards = 520 per card, ingest clean, codegraph 11
- R-S013 agent a0461519362f33f23, 133,743 fresh / 263 cards = 509 per card, ingest clean, codegraph 13
- M001 agent a4851744b3521849d, 116,925 fresh / 215 cards = 544 per card, ingest clean, codegraph 13
- R-T010 agent af490735855d27edc DISCARDED (wrote chunk files to scratchpad; audit: Write outside out.jsonl), 160,367 fresh counted; rerun once with explicit line
- R-T010 rerun agent adeec2c1d57f2717a, 180,660 fresh / 272 cards = 664 per card, ingest clean, codegraph 11
- M025 agent ac4cc8984bf1a3c70, 207,679 fresh / 371 cards = 560 per card, ingest clean, codegraph 14. Deviation: prompts from M025 on carry one extra rule line (no files other than out.jsonl) after the R-T010 discard.
- R-S058 agent aa55f9ad1e4d15db2 DISCARDED (line 117 label cache.number.row-count-if-current not in vocabulary), 108,366 fresh counted; rerun once naming the problem
- R-S058 rerun agent a9fd38e74085d8ec5, 118,098 fresh / 166 cards = 711 per card, ingest clean, codegraph 13
- M041 agent a2cd373f5fbc54cd5, 184,057 fresh / 354 cards = 520 per card, ingest clean, codegraph 13

## G1 (after 8 staged units): FAIL, map stopped per plan §12 Q4
Spend 1,567,661 fresh of 9.0M (ref 880,555 over its 800k kind cap because of 2 discards; map 687,106). 2,202 cards labelled, 17,614 pending. Fresh per card (kept units): 520-711, map 520-560, projected remaining at 590/card 10.4M.
- First-try ingest: 6 of 8 (need 7). Discards: R-T010 (scratch files), R-S058 (label outside vocabulary). Both clean on rerun.
- Lean vs Opus round 2 (K/R/L, need 0.70/0.85/0.75): go 0.774/0.659/0.85 FAIL (R); frontend 0.217/0.111/1 FAIL (K,R; only 8 generic units); test 0.912/0.865/0.911 PASS. Opus round 1 vs round 2 ceiling: go 0.63/0.495/0.6; frontend 0.356/0.222/1; test 0.951/0.923/0.958. Lean beats the Opus ceiling on go, trails on frontend (n=8).
- Prefilter keeps Opus-generic units: go 64/82 0.78 FAIL, frontend 8/8 PASS, test 40/48 0.833 FAIL (need 0.85).
- Spot check, 5 rows from each of M012, M001, M025, M041: 20 of 20 plausible (g flags on mergeOnRemote and sessionClient arguable).
- Scope N (G1 formula): floor(0.95 x (9.0M - 0.2M - 1.568M) / 590) approx 11.6k cards, above 5,000.
Decision: stop; owner decides. Thresholds R 0.85 and K 0.70 exceed what Opus reaches against itself on go and frontend.

## G1 override (owner: "It's fine, continue")
Owner accepted G1 figures. Scope: prefiltered, max 11,645 cards (35 units, 5,969 lowest-ranked cut). budget map 7,919,445; close.batch 338 (200,000/590). Defaults: no prompt tuning round before widening.
- M042 agent a71b210e366fdbabd, 249154 fresh, ingest clean, codegraph 12
- M043 agent aa80a8fc83753c4dc, 218821 fresh, ingest clean, codegraph 11
- M044 agent aa142065300949ade, 194291 fresh, ingest clean, codegraph 11
- M045 agent af8ba1ad401787e06, 225601 fresh, ingest clean, codegraph 13
- M046 agent ad4bade5eb208ad77, 210568 fresh, ingest clean, codegraph 11
- M047 agent ad075efb82fcbb8c4, 227939 fresh, ingest clean, codegraph 10
- M048 agent afbfe5d6d4161387e, 195324 fresh, ingest clean, codegraph 11
- M049 agent ab8a8f2854934ac41, 177771 fresh, ingest clean, codegraph 14
- M050 agent a7b2d3ff7a0f4fdbf, 223326 fresh, ingest clean, codegraph 14
- G2 after M050: projected remaining 5,199,008 vs map cap remaining 5,309,544; within band, no re-plan.
- M051 agent ac1b5c6776f6cde7d, 196733 fresh, ingest clean, codegraph 12
- M052 agent a6706e956a13a88bc, 186043 fresh, ingest clean, codegraph 15
- M053 agent a16e7771682e43c57, 232454 fresh, ingest clean, codegraph 13
- M054 agent a69adbf335f00d117, 164869 fresh, ingest clean, codegraph 11
- M055 agent ad81c01b375254590, 158426 fresh, ingest clean, codegraph 11
- M056 agent a67c24066f7354ff8, 202060 fresh, ingest clean, codegraph 11
- M057 agent a23805759a25c359f, 203243 fresh, ingest clean, codegraph 12
- M058 agent a93afb404bf878cb8, 204106 fresh, ingest clean, codegraph 11
- M059 agent ae4ad6b03227588ad, 211045 fresh, ingest clean, codegraph 13
- M060 agent a227a41006c666324, 179781 fresh, ingest clean, codegraph 13
- M061 agent af12de47a9f71adb7, 213257 fresh, ingest clean, codegraph 11
- M062 agent a8c7508001f3792b3, 236053 fresh, ingest clean, codegraph 13
- M063 agent ac1361f1f60aa9c4f, 234042 fresh, ingest clean, codegraph 12
- M064 agent ab22fd3976592c884, 221849 fresh, ingest clean, codegraph 13
- M065 agent af0145c31b0ef67ec, 147952 fresh, ingest clean, codegraph 11
- M066 agent ac7aee6be45fd9ee7, 213810 fresh, ingest clean, codegraph 10
- M067 agent a6050f4fb34fc0445, 202247 fresh, ingest clean, codegraph 14
- M068 agent ad31ce4609b66da54, 180582 fresh, ingest clean, codegraph 11
- M069 agent ab2e6d59323d14d89, 195717 fresh, ingest clean, codegraph 12
- M070 agent aa211cb8ecfdfa8e1, 222315 fresh, ingest clean, codegraph 12
- M071 agent a1556a6b7d57be423, 195425 fresh, ingest clean, codegraph 11
- M072 agent aa27b2097115df7d7, 186661 fresh, ingest clean, codegraph 11
- M073 agent a32fa5f35156b1659, 184502 fresh, ingest clean, codegraph 12
- M074 agent a4d617471cfd96058, 156960 fresh, ingest clean, codegraph 11
- M075 agent abbd90a1cb51a990f, 202427 fresh, ingest clean, codegraph 13
- M076 agent a1697b4347ddd3ede, 93301 fresh, ingest clean, codegraph 11
- TUNE-1 agent a93cd1b65eedd5a78, 49539 fresh, ingest clean, codegraph 10
- Map done: 43 units, 13,847 cards, fresh 8,516,316 of 9,000,000 (tune 49,539 incl.). M072-M076 clean; 4+1+2 proposals.
- TUNE-1 agent a93cd1b65eedd5a78: 102 proposals, accepted pull-request, cancel, execute, server, xml, provider, service; alias run->execute. Vocabulary v3.
- capabilities.tsv: 2254 auto rows. `--check` fresh; `--stats` 4,064,939 bytes, largest 32,768, labelled 15,148, unlabelled 15,130.
- Retrieval re-score FAIL: plain MRR 0.679 hit@10 0.867 (45 all-labelled), ident MRR 0.457; thresholds 0.807 / 0.885 / 0.609. Owner question 6 default taken: rows stay, owner decides.
- dup:find queries: quote identifier, debounce, parse duration, retry backoff plausible top-10. copy clipboard: top hits are UI test helpers, production copy helpers weaker.
- Spot check agent a5704eb1dc873b1f4 (8 codegraph calls): 35 of 40 ok, below the 36 bar. Failures, one per kind: wrong-verb useDocumentSearchMatches, agentcfg rules; inaccurate-behavior ops.spec setUp~2; wrong-object review_working promote; restates-name configsync statusLocked. No kind reaches 3, so no follow-up phase; owner decides. Detail: `testdata/spend/spotcheck.json`.
