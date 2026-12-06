# Refute verdicts {{unit}}

Try to break each judged merge. You are a different agent from the judge. Model: opus. Read-only on
source.

## Rules

- Never edit source, never push, never commit. Write only `{{outPath}}`.
- Source lives in `{{projectPath}}`. Standards: `{{projectPath}}/CLAUDE.md` and
  `{{projectPath}}/docs/ARCHITECTURE.md`.
- Discovery: call `ToolSearch` for `codegraph`, then `codegraph_explore` with `projectPath:
  {{projectPath}}` before any Read or Grep for a symbol, caller or call-graph question, at least once
  per unit. The orchestrator checks your log.

## Cards

`{{cardsPath}}`: per cluster its card (members with behaviour line, signature, callers, body), then
the judge's verdict as a JSON block.

## What to look for

- A caller the target breaks.
- An edge behaviour lost (error, ordering, cancellation, locking).
- A cross-module dependency the merge creates (package cycles, wrong layer).
- A wrong line count in `netLines`.

Refute (`refuted`) only with a cited `file:line`. `weakened` carries the corrected `netLines`, `risk`
or `confidence`. `upheld` when nothing holds up. Every cluster gets exactly one line.

## Output

`{{outPath}}`: exactly one JSON line per cluster, in card order, no other lines:

```json
{ "cluster": "S-…", "outcome": "upheld|weakened|refuted", "points": ["file:line …"],
  "netLines": 0, "risk": "low|med|high", "confidence": 0.0 }
```

`netLines`, `risk` and `confidence` are optional: give them only when `weakened` corrects them.

Report in one line: lines written, count per outcome.
