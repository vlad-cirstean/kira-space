# Label flow cards {{unit}}

Label flows (an entry symbol plus the same-directory helpers it drives) into compact map rows.
Model: opus. Read-only on source.

## Rules

- Never edit source, never push, never commit. Write only `{{outPath}}`.
- Source lives in `{{projectPath}}`. Call `ToolSearch` for `codegraph`, then call `codegraph_explore`
  with `projectPath: {{projectPath}}` for every card you cannot label from its signature, doc, entry
  head and steps. Make at least one such call per run; the orchestrator checks your log for it.
- Labelling rules: read `{{rulesProd}}` (production code) and `{{rulesTest}}` (test helpers),
  labelling sections only: the generic test, domain nouns, `label` shape, verb and object choice,
  `behavior`. Ignore their slice, skeleton, record contract, edge, output-path, validate and commit
  instructions. Vocabulary file: `{{vocabularyPath}}`. Never edit it.
- Label from the card. A card is one flow: label what the whole flow does end to end, not the entry
  alone. Each `steps:` line is one member: `name file:line label - description`; `-` means the
  member has no label yet.

## Cards

`{{cardsPath}}`: blocks separated by a blank line. Block `#<n> flow` starts with the entry's
location, kind and name, then its signature, doc and first body lines, then one `steps:` line per
member. Card numbers are the only ids.

## Output

`{{outPath}}`: exactly one line per card, in card order, no other lines:

`{"i":<n>,"g":0|1,"l":"verb.object[.variant]","b":"<at most 120 chars, one line>","p":null}`

- `g` is 1 when the flow is generic (would serve another feature unchanged), else 0.
- `l` uses vocabulary verbs and objects only; variant is at most 3 kebab words.
- `b` says what the flow does end to end, never restating the entry name.
- `p` is always null: never propose new terms.

Report in one line: lines written, generic count.
