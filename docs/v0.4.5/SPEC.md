# v0.4.5

Chapter v0.4.5 (patch), branch `chapter/v0.4.5`, tag `v0.4.5`. First phase `P948` (highest phase: `P947`, chapter
v0.4.4 close). Cut from `chapter/v0.4.4`; rebases onto `main` before its PR opens, and the PR is held until the v0.4.4
PR (#78) merges.

Owner requests 2026-12-20, after the contracts analysis (scratchpad `analysis-contracts.md`):
- Contracts (`apps/kira-space/tests/contract/*.json`, 305 files, 47.9k lines) shrink only with a typed loader: the
  loader cannot restore omitted zero values without a schema. Order: standardise keys, placeholders and ids, add the
  staleness and reader guard, infer loader types from the Wails bindings, then omit zero values.
- Generated filler instead of recorded values only where no spec or component reads the field for behaviour. Recorded
  values stay for every behavioural field: they are what ties the flow test and the UI spec to one scenario.
- Chapter end: one code review round, no non-UI full run unless the owner asks, then close.

Streams, review and close follow `docs/WORKING_AGREEMENT.md`. Chapter end: last implementation phase, review round 1,
close phase, PR. Owner rule 2026-12-11 (standing): after a chapter PR opens, also watch the post-merge workflows. Only a
failed release is fixed, in a new chapter with its own PR. Any other failing workflow goes to
`docs/architecture/known-open-items.md` for the next chapter.
Owner 2026-12-12 (standing): keep it simple; every plan weighs the simpler, more flexible solution first. Every
user-visible change ships on desktop and mobile; each plan names its phone surface and spec or says why none.
Owner 2026-12-17 (standing): continue without stopping to ask; report defaults at the end.

| # | Phase | Status |
|---|-------|--------|
| P948: Typed contract loader, then omit zero values | Contracts become consistent and typed, then smaller. In order inside the phase: (1) key grammar enforced inside `flowtest.Contract` (451 of 1,438 keys break `docs/architecture/testing.md`; new `view:` form for values that are not bridge returns); (2) one placeholder table checked against the TS loader (Go writes 34 placeholder kinds, the loader translates 12; the loader throws on an untranslatable one) and numbered ids `<id:n>` in place of the 813 masked ids the loader turns into `""`; (3) staleness and reader guard (fail on keys no test compared in the complete CI flow run, `KIRA_CONTRACT=rewrite` refused under `-run`, every key needs a UI reader, then delete the stale keys, about 224 by heuristic); (4) typed loader: `contract(...)` infers its return type from the Wails bindings through a generated key-to-binding map, removing about 650 `contract<T>` casts, `view:` keeps an explicit type; (5) omit zero values in the stored JSON and restore them in the loader from the binding types. Step 5 ships only after a diff of the restored contracts against today's files for all 305 is empty. Plan checks that CI typecheck runs after bindings generation, that no UI spec relies on masked ids being `""`, adds a `primitives.md` row for the contract seam, and sizes the work as parts (`Part 1` to `Part n`) if one pass is too large. Expected: contracts about 47.9k lines to 33k or less. Desktop and phone UI specs keep reading the same scenarios; no behaviour change. | Open |
| P949: Generated filler for the biggest contract service | Measure-first. Take `ApprovalsService.List` (17% of contract bytes) and split each recorded value into behavioural fields (kept recorded: states, flags, relationships, counts that a spec asserts or a component branches on) and filler (timestamps, descriptions, paths, padding), generate the filler from the binding types, keep the flow test comparing the full real value. The staleness and reader guard flags a field a UI spec or component starts reading that is now generated. Plan measures the saving and what the specs stop proving; if the saving is small or any behavioural field cannot be told apart from filler, the phase records that and changes nothing, and extends to no other service. Depends on P948. | Open |
| P950: Close the chapter | Per root `CLAUDE.md` "Closing a chapter": mark this row Done and write its Result, append the `<!-- chapter v0.4.5 -->` history block, `git rm -r docs/v0.4.5/`, push, open the PR. Done by one Sonnet implementer, no plan. | Open |

## Results
