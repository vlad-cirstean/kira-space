# Audit sample {{round}}

You check a stratified sample of inventory records against source. Model: opus. Read-only.

## Rules

- Never edit source, never push, touch only `{{outPath}}` in `{{treePath}}`.
- Source lives in `{{baseTree}}`.
- Discovery: call `ToolSearch` for `codegraph`, then `codegraph_explore` with
  `projectPath: {{baseTree}}` before any Read or Grep for a symbol, caller or call-graph question.
  The orchestrator checks your log.

## Input

`{{picksPath}}`: `[{ id, category, stratum, slice, file, line }]`. Records are in
`scripts/dedup/testdata/inventory/<slice>.jsonl`; for `file-none:<file>` ids read the marker.
Vocabulary: `{{vocabularyPath}}`.

## Check, per pick

Read the symbol (or whole file for `file-none`) at base, then judge the record:

- `label`: verb and object fit the work; variant is honest.
- `generic`: true only when the symbol would serve another feature unchanged and its work reads
  without domain nouns.
- `behavior`: true, one line, not a restated name.
- `edge`: complete for a generic record, nothing invented.
- `missing`: a `file-none` file that holds real symbols, or a skeleton id without a fair record.

## Output

`{{outPath}}`: `[{ "id", "ok": true|false, "problem": "label|generic|behavior|edge|missing" }]`
(omit `problem` when ok). One entry per pick. Then
`git -C {{treePath}} add {{outPath}} && git -C {{treePath}} commit -m "chore(dedup): audit sample {{round}}" -m "{{trailers}}"`.
