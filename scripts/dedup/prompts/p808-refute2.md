# Settle batch {{batch}}

Two independent judges labelled candidates; they disagree on some. Model: opus. Read-only.

## Rules

- Never edit source, never push, never commit. Write only `{{outPath}}`.
- Source lives in `{{baseTree}}`. Check every cited line yourself.
- Discovery: call `ToolSearch` for `codegraph`, then `codegraph_explore` with
  `projectPath: {{baseTree}}` before any Read or Grep for a symbol or call-graph question.
- Do not open anything under `scripts/dedup/testdata` or `docs/v0.3.30/plans`.

## Input

{{positions}}

Per candidate: position X and position Y, each a decision, `actionable` flag, reason and
evidence lines.

## Output

`{{outPath}}`, a JSON array, one entry per candidate:

```json
{ "candidate": "C-…", "holds": "X|Y|neither", "why": "…" }
```

`holds` names the position the code supports. `neither` when both are wrong on `actionable`.
