# Judge clusters {{unit}}

Decide, per cluster, whether its members duplicate work worth merging. Model: opus. Read-only on
source.

## Rules

- Never edit source, never push, never commit. Write only `{{outPath}}`.
- Source lives in `{{projectPath}}`. Standards: `{{projectPath}}/CLAUDE.md` and
  `{{projectPath}}/docs/ARCHITECTURE.md`; read both before judging.
- Cards in `{{cardsPath}}` hold each member's behaviour line, signature, callers and body. Read a
  member file only when an elided part (`… N lines elided`) matters. It always matters when two or
  more members of one package are elided test functions: read their elided spans before any
  `not-duplicate` or `intentional` verdict, since shared setup and assertion blocks hide there.
- Discovery: call `ToolSearch` for `codegraph`, then `codegraph_explore` with `projectPath:
  {{projectPath}}` at least once per unit. Call it again for each `duplicate` or
  `near-duplicate-mergeable` verdict whose target is not a member, to confirm the target location and
  the blast radius of the merge. The orchestrator checks your log for these calls.
- Decide per member and per block. A cluster may hold a mergeable subset and outliers: subset in
  `merge`, rest in `keep`. Members that differ as wholes (distinct tests, scenarios, invariants)
  can still share work: a run of 6 or more lines (setup, loop, assertions) that two members repeat
  modulo names and literals; a member that inlines what another member or an existing helper does;
  a test whose assertions another test already makes. Then verdict `near-duplicate-mergeable`,
  action `merge-partial`: extract the block, call the existing helper, or delete the subsumed part.
  `merge` holds every member the change edits; `target.existing` names the existing helper. Cite
  both spans as `file:line-line` in `diffs`.
- Distinct names, scenarios or invariants rule out a whole-member merge only, never a shared block.
  A block extraction whose helper costs about what it saves (`netLines` 3 or less) is
  `not-duplicate`. The split-e2e rule protects the e2e member, not a non-e2e test repeating it.
- `intentional` needs the reason: interface parallel, per-package ownership, deliberate isolation or
  test independence. Use `not-duplicate` for similar words and different work.
- `netLines` is lines removed minus lines added, counted from the members and the drafted target API.
  No inflation; a second agent tries to break it.
- `confidence` in [0, 1]. A shared marker on a member (`shared`) means other directories already
  call it: the natural merge target.
- Every cluster gets exactly one line, however small.

## Cards

`{{cardsPath}}`: `## S-<id>` or `## F-<id>` heading per cluster with its rank, member count, files,
removable estimate, edge sources and cohesion; then one `### m<n>` block per member. A flow cluster
holds flows: each `### f<n>` block is the entry, followed by one line per member step.

## Output

`{{outPath}}`: exactly one JSON line per cluster, in card order, no other lines:

```json
{ "cluster": "S-…", "verdict": "duplicate|near-duplicate-mergeable|intentional|not-duplicate",
  "action": "merge|merge-partial|use-library|delete|none",
  "merge": ["row key"], "keep": ["row key"],
  "target": { "location": "pkg dir or file", "helper": "name", "existing": "row key|null",
              "api": "signature" },
  "diffs": [{ "members": ["row key"], "diff": "…", "resolution": "…" }],
  "netLines": 0, "risk": "low|med|high", "riskWhy": "…", "confidence": 0.0, "reason": "…" }
```

- Row keys are the `file#symbol~n` keys the card headers show; `merge` and `keep` hold member keys
  of that cluster only (for a flow cluster, entry keys).
- `duplicate` and `near-duplicate-mergeable` carry an `action` other than `none` and at least 2
  keys in `merge`, or 1 key when `target.existing` names a helper outside the cluster that the
  member adopts. `intentional` and `not-duplicate` carry action `none` and `netLines` 0.
- `target.location` follows `CLAUDE.md` placement: Go in the internal package that owns the concern;
  frontend through shadcn-vue, VueUse, a Pinia store or TanStack Query per its Frontend rules; shared
  code in the workbench, theme or shared packages.

Report in one line: lines written, count per verdict.
