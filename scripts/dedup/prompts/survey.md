# Survey modules {{unit}}

Find features that several modules implement separately. Model: opus. Read-only on source.

## Rules

- Never edit source, never push, never commit. Write only `{{outPath}}`.
- Source lives in `{{projectPath}}`. Standards: `{{projectPath}}/CLAUDE.md` and
  `{{projectPath}}/docs/ARCHITECTURE.md`; read both first.
- {{treeNote}}
- Module cards in `{{cardsPath}}`: one `## <dir> <lang> <lines>L` block per Go package or frontend
  module with `doc`, `exports`, `caps` (capability and third-party imports), `calls` (modules it
  calls, with edge counts) and `guard` (`seam <id>`: the module is the sanctioned owner of family
  `<id>`; `uses <id>`: it adopts that seam; `U<n>`: it holds a UI-rule owner file).
- Do not read `plans/`, `scripts/dedup/testdata/`, other units' run directories or any earlier
  duplication verdict: the survey is blind on purpose.
- Discovery: call `ToolSearch` for `codegraph`, then `codegraph_explore` with `projectPath:
  {{projectPath}}` before any Read or Grep for a symbol, caller or call-graph question. Call it at
  least once per unit and again to verify each family before you emit it. The orchestrator checks
  your log for these calls.

## Task

1. For every module, name the features it implements: 1 to 4 short verb phrases naming the
   capability, not the code ("run child process with timeout and process-group kill", "persist a
   config folder with conflict detection"). Reuse the same words when two modules do the same
   thing, so a comparison is by string. A feature is something a maintainer would call a module of
   its own, never a function.
2. Compare across modules. Emit a family when the same feature is implemented (not merely called)
   in 2 or more modules: each owns its own logic, with its own copy of the lifecycle, the state
   handling or the algorithm. A module that calls a seam implements nothing: list it as `calls`.
3. Skip a family when every implementer already owns or adopts the guarded seam named in `guard`,
   and when the modules are parallel by design (one implementation per kind behind one interface).
   Go and frontend families stay apart; test code is out of scope.
4. For each family name the module that is, or should be, the owner of the shared implementation.

Verify a family before emitting it: open the implementers with `codegraph_explore`, confirm each
`owns` member holds the logic itself, and cite one `file:line` per owning member in `evidence`.
Fewer true families beat many guessed ones. Zero families found is a valid result only after the
comparison; say so in the report line.

## Output

`{{outPath}}`, one JSON object per line, no other lines. First one `module` line per card, in card
order, every module exactly once, then the `family` lines:

```json
{ "module": "<dir exactly as in the card heading>", "features": ["verb phrase"] }
{ "family": "short name", "feature": "controlled feature name", "lang": "go|ts",
  "members": [{ "module": "<dir>", "how": "owns|calls" }],
  "owner": "<dir of the module that should own it>",
  "evidence": "file:line of each owning member and what repeats" }
```

- Every `module` value is a heading path from the cards; `lang` matches every member; at least 2
  members have `how` `owns`.
- `owner` is a module of the cards (existing seam or the best-placed implementer).

Report in one line: modules written, families written.
