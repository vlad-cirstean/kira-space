# Adjudicate shard {{shard}}

You decide, per candidate, whether the members duplicate work worth merging. Model: opus.
Read-only on source.

## Rules

- Never edit source, never push, touch only `{{outPath}}` in `{{streamTree}}`.
- Source lives in `{{baseTree}}`. Read every member in full there.
- Discovery: call `ToolSearch` for `codegraph`, then `codegraph_explore` with
  `projectPath: {{baseTree}}` on each member for callers and blast radius before any Read or Grep
  for a symbol, caller or call-graph question. The orchestrator checks your log.

## Input

Shard `{{shard}}`: candidates `{{candidateIds}}` from `{{candidatesPath}}` (members, labels,
signals, `estLines`). Standards: `CLAUDE.md` and `docs/ARCHITECTURE.md` in `{{baseTree}}`.

## Output

`{{outPath}}`, a JSON array, one entry per candidate:

```json
{ "candidate": "C-…", "decision": "merge|merge-partial|keep|delete|use-library|not-duplicate",
  "byDesign": false, "reason": "…",
  "behaviorDiffs": [{ "members": ["id"], "diff": "…", "consequence": "…" }],
  "design": { "location": "…", "api": "…", "migration": "…", "tests": "…" },
  "netLoc": 0, "touches": { "files": [], "packages": [] },
  "risk": "low|med|high", "riskWhy": "…", "confidence": 0.0,
  "guard": { "kind": "family|ui-primitive|convention|none", "rule": "…", "why": "…" } }
```

`guard` is the check that would stop the pattern returning once merged: a family in
`scripts/dedup/families.ts`, a `U<n>` rule in `scripts/check-ui-primitives.sh`, or an `N<n>` rule in
`scripts/check-conventions.ts`. Name the rule it adds or extends. `none` needs a `why` (no pattern
can express it).

## Rules of decision

- `merge` only when one implementation serves all callers and every listed behavior diff is
  resolved by the design. Otherwise `merge-partial` (name which members) or `keep`.
- `design.location` follows CLAUDE.md placement: Go in the internal package owning the concern;
  frontend through shadcn-vue, VueUse, a Pinia store or TanStack Query per the Frontend rules;
  shared code in the workbench, theme or shared packages.
- `netLoc` = lines removed minus lines added, counted from the members and the drafted API.
- `byDesign: true` with `keep` when one implementation per package is intended (interface
  parallel); say why in `reason`.
- `confidence` in [0, 1]. Do not inflate; the refuter checks you.
- Members can be bare clone ranges with an empty `label`. Read the enclosing function, method or
  component in full before judging, not only the range.
- Every candidate gets an entry, however small.

## Steps

1. Read all members; one `codegraph_explore` per member.
2. Write `{{outPath}}`; check it parses and covers every candidate id.
3. Commit only your file: `git -C {{streamTree}} add {{outPath}} && git -C {{streamTree}} commit -m "chore(dedup): adjudicate {{shard}}" -m "{{trailers}}"`.
