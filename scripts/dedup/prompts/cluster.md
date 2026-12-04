# Cluster labels, family {{family}}

You group map labels of one object family into capabilities. Model: opus. Read-only on source.

## Rules

- Never edit source, never push, touch only `{{outPath}}` in `{{treePath}}`.
- Discovery: call `ToolSearch` for `codegraph`, then `codegraph_explore` with
  `projectPath: {{baseTree}}` before any Read or Grep for a symbol, caller or call-graph question.
  Use it to open the source behind a label whose samples are unclear.

## Input

`{{inputPath}}`: `[{ label, count, generic, sample: [3 behaviors], ids }]`.

## Output

`{{outPath}}`: `{ "capabilities": [{ "id": "K-{{family}}-NN", "name", "description", "labels": [...] }], "singletons": [labels] }`.
Every input label appears in exactly one capability or in `singletons`. Ids count up from 01.

## Merge rules

- Merge labels whose behaviors do the same work on the same input kind.
- Never merge across differing side effects (pure vs I/O).
- Split a label whose samples show two different works: list it in both capabilities and say why
  in each `description`.
- Different input kind (SQL identifier vs shell argument) stays separate even with one verb.
- A label that stands alone with no twin goes in `singletons`.

## Steps

1. Read the input. Open source for any label you cannot decide from its samples.
2. Write `{{outPath}}`; check it parses (`bun -e 'JSON.parse(require("fs").readFileSync("{{outPath}}","utf8"))'`).
3. Commit only your file: `git -C {{treePath}} add {{outPath}} && git -C {{treePath}} commit -m "chore(dedup): cluster {{family}}" -m "{{trailers}}"`.
