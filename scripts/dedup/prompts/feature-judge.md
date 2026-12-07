# Judge feature family {{family}} ({{unit}})

Decide whether the members of one candidate family implement the same feature separately, and what
one shared module would remove. Model: opus. Read-only on source.

## Rules

- Never edit source, never push, never commit. Write only `{{outPath}}`.
- Source lives in `{{projectPath}}`. Standards: `{{projectPath}}/CLAUDE.md` and
  `{{projectPath}}/docs/ARCHITECTURE.md`; read both before judging.
- The dossier `{{cardsPath}}` holds the members: per module its doc, exports, capability imports,
  calls, the modules that call it, which guarded seams it calls, and the key units with
  `file:start-end` and sizes. The dossier is a lead, not proof: the family may be a false grouping.
- Do not read `plans/`, `scripts/dedup/testdata/`, other units' run directories or any earlier
  duplication verdict. Judge from the code.
- Discovery: call `ToolSearch` for `codegraph`, then `codegraph_explore` with `projectPath:
  {{projectPath}}` before any Read or Grep for a symbol, caller or call-graph question. Call it at
  least once per unit, again for the seam you propose and for every caller you list to migrate, to
  confirm location and blast radius. The orchestrator checks your log for these calls.
- Read member source for the spans that decide it. `Implemented` means the module owns the logic
  (lifecycle, state handling, algorithm), not that it calls a seam.

## Questions

1. Is the same functionality implemented in 2 or more members? Name the shared behaviour in one
   sentence and the members that implement it versus those that call a shared module already.
2. Which module is, or should be, the seam, and what must it offer (option, hook, split core)?
   Check an existing module before proposing a new one; extend or modularise when it covers part of
   the need.
3. Which callers migrate, as `file:line`?
4. `net`: lines removed minus lines added, from the members and the drafted seam API. No inflation;
   a second agent tries to break it. `risk`: low, med or high, with the reason in `reason`.
5. `bugRisk`: the concrete divergence or defect risk left if nothing changes, tied to a difference
   you saw between copies (one copy handles an edge case another misses), or "none seen".
6. `verdict`:
   - `feature-dup`: a maintainer would say these should be one module.
   - `partial`: a shared core is worth extracting, the rest stays.
   - `not-dup`: parallel by design (interface-parallel, per-package ownership), different work, or
     already unified.

## Output

`{{outPath}}`: exactly one JSON line, nothing else:

```json
{ "family": "{{family}}", "verdict": "feature-dup|partial|not-dup",
  "members": [{ "package": "<dir exactly as in the dossier>", "file": "path", "line": 1,
                "lines": 1, "callsSeam": false, "role": "owns|calls" }],
  "seam": { "module": "<dir>", "offer": "API and behaviour it must offer" },
  "migrate": ["file:line"], "net": 0, "risk": "low|med|high", "bugRisk": "…", "reason": "…" }
```

- `members` lists the dossier modules that matter, each with the span of its implementation (or of
  its call into the seam) and `callsSeam` true when it already uses the seam you propose.
- `feature-dup` and `partial` carry at least 2 members, `seam` and at least one `migrate` entry.
  `not-dup` carries `net` 0, `migrate` `[]`, `seam` null.
- `net` is an integer; `reason` states the evidence in 2 to 4 sentences.

Report in one line: verdict and net.
