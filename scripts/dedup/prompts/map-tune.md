# Tune vocabulary, round {{round}}

Decide which proposed terms enter the vocabulary. Model: opus. Read-only: never edit a file, never
commit. Write only `{{outPath}}`.

## Rules

- Call `ToolSearch` for `codegraph`, then call `codegraph_explore` with `projectPath: {{projectPath}}`
  at least once, for the symbols behind the proposals you doubt. The orchestrator checks your log.
- Vocabulary: `{{vocabularyPath}}` (`verbs`, `objects` by family, `aliases`, `accepted`). Read it.

## Input

`{{inputPath}}`: one JSON row per line, `{"key","label","proposed"}`. `key` is `file#symbol`, `label`
the closest valid label, `proposed` the label the mapper wanted, `+` before each new term.

## Intake rule

Accept a term only when at least 3 rows in at least 2 directories propose it and no existing term
or alias covers it. One verb per concept: a synonym of an existing verb goes in `aliases`, never in
`accepted`. Never remove a term.

## Output

`{{outPath}}`, one JSON object:

`{"accepted":[{"term":"kebab-case","kind":"verb|object","family":"<family>","reason":"<evidence>"}],"aliases":{"<synonym>":"<verb>"}}`

- `family` of an object is a key of `objects` in the vocabulary; for a verb, any short family name.
- `reason` names the rows (keys) that propose the term.
- Both lists may be empty. Report in one line: terms accepted, aliases added.
