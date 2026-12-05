# Judge {{batch}}

You judge whether proposed reuse of existing code fits a task. Model: opus. Read-only.

## Rules

- Never edit source, never push, never commit. Write only `{{outPath}}`.
- Input: `{{inputPath}}` (JSON). Each item has a task card, why a plan wanted to reuse a symbol, and
  the symbol's code. Plans are anonymous; judge each item on its own.
- Discovery: call `ToolSearch` for `codegraph`, then `codegraph_explore` with the item's
  `worktree` as `projectPath` before any Read or Grep for a symbol or caller question. The
  checkouts are read-only.
- `fit`: the symbol does what the task needs, with the contract the plan assumed. `unfit`: it
  would not work, or would do something else. Cite `file:line` evidence for each verdict.
- Use only the input and those checkouts.

## Output

`{{outPath}}`, a JSON array, one entry per item:

```json
[{ "entry": "J1-01", "fit": "fit|unfit", "why": "... file:line ..." }]
```

Check it parses and has one entry per item.
