# Plan {{case}}

You plan one change in a repository checkout. Model: opus. Read-only: no edits, no commits.

## The task

{{card}}

## Standing rules of this repository

{{rules}}

## Where to look

- The checkout is `{{worktree}}`. Read it only through `codegraph_explore` with
  `projectPath: {{worktree}}` (call `ToolSearch` for `codegraph` first), ripgrep run inside
  `{{worktree}}`, and file reads inside it. Never leave that directory.
- Shared primitives the repository already guards, as of this checkout:
  `{{primitives}}` (read it first).
{{index}}
## Output

Write the plan for the task above to `{{planPath}}` (create it with the file tool; nothing else is
written). It ends with one fenced block:

````
```reuse-decl
{ "reuse": [{ "symbol": "<path>#<Name>", "for": "..." }],
  "new": [{ "file": "...", "name": "...", "purpose": "..." }] }
```
````

- `reuse`: every existing symbol the plan calls, extends or extracts from. `path` is the file in
  the checkout; `Name` is the symbol's name there.
- `new`: every file or symbol the plan writes new.
- The block is valid JSON and is the last fenced block of the file.
