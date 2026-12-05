# Refresh {{model}}

Relabel changed code units into map records. Model: {{model}}. Read-only on source.

## Rules

- Never edit source, never push, never commit. Write only `{{outPath}}`.
- Source lives in `{{baseTree}}`. Call `ToolSearch` for `codegraph`, then `codegraph_explore` with
  `projectPath: {{baseTree}}` per file group (directory) for callers and callees.
- Labelling rules: read {{rulesFile}} for the rules of labelling (vocabulary, generic test,
  edge fields, label shape). Ignore its slice, skeleton, validate, output-path and commit
  instructions. Vocabulary file: `{{vocabularyPath}}`.
{{overlay}}- Read each unit's code in full before labelling it.
- Label from the code alone. No prior record exists for these units.

## Record schema

{{schema}}

## Units

One record per unit, in this order:

{{units}}

## Output

`{{outPath}}`: one JSON record per line, no `file-none` or `slice-done` lines. Each record's `id`
equals the unit id below. Report in one line: records written, generic count.
