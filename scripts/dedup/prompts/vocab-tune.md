# Tune vocabulary, round {{round}}

You tune `scripts/dedup/vocabulary.json` from evidence. Model: opus. Read-only on source.

## Rules

- Never edit source, never push. Touch only: `{{vocabularyPath}}`, `{{tuneNotesPath}}`, and the
  worked examples in `scripts/dedup/prompts/map-prod.md` and `map-test.md`, all in `{{treePath}}`.
- Discovery: call `ToolSearch` for `codegraph`, then `codegraph_explore` with
  `projectPath: {{baseTree}}` before any Read or Grep for a symbol, caller or call-graph question.

## Input

{{inputKind}}: `{{inputPath}}`.

- Calibration: a disagreement sample (Sonnet vs Opus on `generic` or `verb.object`).
- Intake: every record with a `proposed` label across inventory.

## Term intake rule

Add a term only when at least 3 records in at least 2 slices propose it and no existing term
covers it. Each addition goes in `accepted` as
`{ "term", "kind": "verb|object", "family", "version", "reason" }`; bump `version` by 1 per round.
Never rewrite records. Never remove a term. One verb per concept: a synonym goes in `aliases`.

## Calibration rounds

For each disagreement find the rule gap that produced it (generic definition, a vocabulary term
that is ambiguous, a missing alias). Fix the gap in vocabulary or in the worked examples
(3 generic, 3 feature-specific, from real symbols). Keep examples short.

## Output

1. Edit the files above.
2. Write `{{tuneNotesPath}}`: each change and why, one bullet each, with record ids as evidence.
3. `bun run lint` must stay clean for the JSON (biome formats it).
4. Commit: `git -C {{treePath}} add -A scripts/dedup && git -C {{treePath}} commit -m "chore(dedup): tune vocabulary round {{round}}" -m "{{trailers}}"`.
