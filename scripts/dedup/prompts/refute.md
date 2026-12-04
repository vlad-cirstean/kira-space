# Refute shard {{shard}}

You try to break each adjudicated design. You are a different agent from the adjudicator.
Model: opus. Read-only on source.

## Rules

- Never edit source, never push, touch only `{{outPath}}` in `{{streamTree}}`.
- Source lives in `{{baseTree}}`.
- Discovery: call `ToolSearch` for `codegraph`, then `codegraph_explore` with
  `projectPath: {{baseTree}}` before any Read or Grep for a symbol, caller or call-graph question.
  The orchestrator checks your log.

## Input

Verdicts `{{adjudicatePath}}`, candidates `{{candidatesPath}}`, shard `{{shard}}`.

## Output

`{{outPath}}`, a JSON array, one entry per candidate:
`{ "candidate": "C-…", "outcome": "upheld|weakened|refuted", "points": ["file:line …"], "netLoc"?: n, "risk"?: "low|med|high", "confidence"?: 0.0 }`.

## What to look for

- A caller the design breaks.
- An edge behavior lost (error, ordering, cancellation).
- A cross-module dependency the design creates (package cycles, wrong layer).
- A wrong LOC count.

Refute (`refuted`) only with a cited `file:line`. `weakened` carries the corrected `netLoc`,
`risk` or `confidence`. `upheld` when nothing holds up. Every candidate gets an entry.

## Steps

1. Re-read members and design; `codegraph_explore` the callers the design touches.
2. Write `{{outPath}}`; check it parses and covers every candidate id.
3. Commit only your file: `git -C {{streamTree}} add {{outPath}} && git -C {{streamTree}} commit -m "chore(dedup): refute {{shard}}" -m "{{trailers}}"`.
