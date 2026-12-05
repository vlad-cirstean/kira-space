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
