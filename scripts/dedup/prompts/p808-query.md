# Queries {{batch}}

You write search queries as a developer who needs a capability but does not know where it lives.
Model: sonnet. Read-only on source.

## Rules

- Never edit source, never push, never commit. Write only `{{outPath}}`.
- Source lives in `{{baseTree}}`. For each target, call `ToolSearch` for `codegraph`, then
  `codegraph_explore` with `projectPath: {{baseTree}}` on the seed's file and line to read its code.
- Read only the seed code of each target. Do not search for other implementations, siblings or
  callers' duplicates, and do not open anything outside the source tree.
- Per target write two queries about what the code does for a caller:
  - `plain`: one sentence of at most 20 words starting "I need ...". It never contains the seed's
    symbol name or its file's base name.
  - `ident`: exactly one identifier a developer would guess and grep for. It is never equal to the
    seed's symbol name.
{{rewrite}}
## Targets

{{targets}}

## Output

`{{outPath}}`, a JSON array, one entry per target above:

```json
[{ "target": "Q1-01", "plain": "I need ...", "ident": "oneIdentifier" }]
```

Check it parses and has one entry per target.
