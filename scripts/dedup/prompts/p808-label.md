# Label batch {{batch}}

You decide, per candidate, whether its members duplicate work worth merging. Model: opus.
Read-only on source.

## Rules

- Never edit source, never push, never commit. Write only `{{outPath}}`.
- Source lives in `{{baseTree}}`. Read every member in full there.
- Discovery: call `ToolSearch` for `codegraph`, then `codegraph_explore` with
  `projectPath: {{baseTree}}` on every member before any Read or Grep for a symbol, caller or
  call-graph question. The orchestrator checks your log.
- Use only the input below and the source; decide from the code. Read nothing else in this
  repository's tooling or planning directories.

## Input

{{candidates}}

Each candidate lists member ids, `file:line-end` ranges, type and signal sources.

## Decisions

Decide with these rules. `actionable` is true for `merge`, `merge-partial`, `delete`,
`use-library`; false for `keep`, `not-duplicate`.

{{rules}}

## Output

`{{outPath}}`, a JSON array, one entry per candidate, in this shape:

```json
{ "candidate": "C-…", "decision": "merge|merge-partial|keep|delete|use-library|not-duplicate",
  "actionable": true, "reason": "…", "evidence": ["file:line …"] }
```

Check it parses and covers every candidate id.
