# P811 run log

- Fix `3a2009509`: flow vector = normalised mean of entry and member row vectors; stub desc = refresh desc; find bars on 45-query subset.
- `dup:index --check`: index fresh (30327 rows, 4484 flows): 5148 files.
- `dup:index --stats`: 4658356 bytes (cap 5000000), largest file 32768 (cap 32768).
- `dup:vectors`: 29669 texts, 2 embedded, 11825 pruned (flows add none).
- `--score-flows` labelled: qA 9/10 (bar 9) ok, qB 10/10 (bar 9) ok, a2b 10/10 (bar 10) ok, b2a 9/10 (bar 9) ok.
- `--score-flows` stub: qB 8/10 (bar 6) ok, a2b 4/10 (bar 5) FAIL, b2a 9/10 (bar 7) ok. Overall FAIL.
- Stub a2b miss cause: B's behaviour sits in its unlabelled entry body, not in member labels (P811-fix.md). Bar not lowered.
- `--score-find`: all-47 plain MRR 0.676 hit@10 0.872, ident MRR 0.479; 45-query subset plain MRR 0.695 hit@10 0.889, ident MRR 0.478: PASS.
- F001 agent a45a35d4ca90b6a99, 240934 fresh, ingest clean, codegraph 17
- F001 G1: c_flow 1268 fresh/card (cap 1500 ok). Remaining flow cap 759,066; N=568 of 895 pending; re-plan --max-cards 568 (rank order keeps stub-entry prod flows first).
- F003 agent a0d78c734b78a7293, 161219 fresh, ingest clean, codegraph 11
- F004 agent a99f0f875f64d3ca3, 181000 fresh, ingest clean, codegraph 11
- F005 agent a1c49bdfb37bf4bb6, 163463 fresh, ingest clean, codegraph 12
- F006 agent a2fd60c0512523547, 49719 fresh, ingest clean, codegraph 10
- F006 done. 333 eligible left, flow cap left 203,665 at 1051/card: N=184 (0.95 rule); re-plan --max-cards 184.
- F008 agent a92929a10e48f54e7, 171689 fresh, ingest clean, codegraph 12
