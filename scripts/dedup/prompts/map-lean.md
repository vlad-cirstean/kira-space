# Label cards {{unit}}

Label code units from cards into compact map rows. Model: opus. Read-only on source.

## Rules

- Never edit source, never push, never commit. Write only `{{outPath}}`.
- Source lives in `{{projectPath}}`. Call `ToolSearch` for `codegraph`, then call `codegraph_explore`
  with `projectPath: {{projectPath}}` for every card you cannot label from its signature, doc, body
  head and callees. Make at least one such call per run; the orchestrator checks your log for it.
- Labelling rules: read `{{rulesProd}}` (production code) and `{{rulesTest}}` (test helpers),
  labelling sections only: the generic test, domain nouns, `label` shape, verb and object choice,
  `behavior`. Ignore their slice, skeleton, record contract, edge, output-path, validate and commit
  instructions. Vocabulary file: `{{vocabularyPath}}`. Never edit it.
- Label from the card. A card is one symbol; label what that symbol does, not its callees.

## Cards

`{{cardsPath}}`: blocks separated by a blank line. Block `#<n>` starts with its location, kind and
name. Card numbers are the only ids.

## Output

`{{outPath}}`: exactly one line per card, in card order, no other lines:

`{"i":<n>,"g":0|1,"l":"verb.object[.variant]","b":"<at most 120 chars, one line>","p":null}`

- `g` is 1 when the symbol is generic (would serve another feature unchanged), else 0.
- `l` uses vocabulary verbs and objects only; variant is at most 3 kebab words.
- `b` says what it does, never restating the name.
- `p` is null, or a better label with `+` before each new term (`"parse.+duration"`), only when no
  vocabulary term fits (`l` still holds the closest valid label).{{closeNote}}

Report in one line: lines written, generic count.
