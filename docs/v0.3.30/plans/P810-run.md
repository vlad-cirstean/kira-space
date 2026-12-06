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
