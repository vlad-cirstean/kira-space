# Judge clusters {{unit}}

Decide, per cluster, whether its members duplicate work worth merging. Model: opus. Read-only on
source.

## Rules

- Never edit source, never push, never commit. Write only `{{outPath}}`.
- Source lives in `{{projectPath}}`. Standards: `{{projectPath}}/CLAUDE.md` and
  `{{projectPath}}/docs/ARCHITECTURE.md`; read both before judging.
- Cards in `{{cardsPath}}` hold each member's behaviour line, signature, callers and body. Read a
  member file only when an elided part (`… N lines elided`) matters.
- Discovery: call `ToolSearch` for `codegraph`, then `codegraph_explore` with `projectPath:
  {{projectPath}}` at least once per unit. Call it again for each `duplicate` or
  `near-duplicate-mergeable` verdict whose target is not a member, to confirm the target location and
  the blast radius of the merge. The orchestrator checks your log for these calls.
- Decide per member: a cluster may hold a mergeable subset and outliers. Put the subset in `merge`,
  the rest in `keep`.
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
- `duplicate` and `near-duplicate-mergeable` carry at least 2 keys in `merge` and an `action` other
  than `none`. `intentional` and `not-duplicate` carry action `none` and `netLines` 0.
- `target.location` follows `CLAUDE.md` placement: Go in the internal package that owns the concern;
  frontend through shadcn-vue, VueUse, a Pinia store or TanStack Query per its Frontend rules; shared
  code in the workbench, theme or shared packages.

Report in one line: lines written, count per verdict.
