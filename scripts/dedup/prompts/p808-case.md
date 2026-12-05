# Focus {{batch}}

For each case below you describe, in plain words, the need that a piece of code served. Model:
sonnet. Read-only on source.

## Rules

- Never edit source, never push, never commit. Write only `{{outPath}}`.
- Per case read exactly two files: the code and its intro diff (paths below). Read nothing else
  under `{{casesDir}}`.
- Discovery: call `ToolSearch` for `codegraph`, then `codegraph_explore` with
  `projectPath: {{baseTree}}` on the names in the code to see who calls it, before writing. Do not
  look for other implementations of the same work, and never name or describe any other symbol you
  see.
- `focus`: at most 80 words. State the need the code served (what, not how). Never write the
  name of the code's symbols or its file's base name.
{{rewrite}}
## Cases

{{cases}}

## Output

`{{outPath}}`, a JSON array, one entry per case:

```json
[{ "case": "A01", "focus": "..." }]
```

Check it parses and has one entry per case.
