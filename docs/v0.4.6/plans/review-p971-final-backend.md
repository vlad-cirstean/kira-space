# P971 final delta review, part A: all but the GPUI app

- Base: `71cf99906e` (added `review-p971-wire.md`). Tip: `1ab2aca7c1`.
- Scope: 107 files outside `apps/kira-space-gpui`, +3424/-761. Part B covers the GPUI crates.
- Method: raw diff and source, `codegraph_explore` for callers and reuse, `primitives.md`, `families.ts`. No build, lint
  or test run, so no finding is reproduced by a run.
- Counts: High 0, Medium 0, Low 3.
- Judged by owner rule of P972: unmasked `run_query` results are not findings.

## Low

### L1. Privacy and review copy states old masking rules

- Dimension: correctness (UI text).
- Where: `packages/theme/src/i18n/en.json:13823` (`limitsBestEffort`), `:13826` (`limitsCheck`), `:14715` (`preview`
  description).
- Fact: `limitsBestEffort` says a filter on a masked column can show matches and a renaming view can slip through.
  `browse_table` refuses both. `limitsCheck` says a column added in last 30 seconds can slip through. `coverColumns` in
  `apps/kira-space/internal/dbmcp` now rechecks or refuses. `known-open-items.md` was updated, copy was not.
- Failure: `preview` says "Masking is already applied to what you see". `run_query` results are not masked. A person
  holding results can send raw values on, believing them masked.
- Fix: say masks cover table browsing only and query results are raw. Drop the two stale limits.

### L2. Masked SQL browse lists the whole schema to learn one table's kind

- Dimension: performance.
- Where: `apps/kira-space/internal/dbmcp/browse.go:688`; refresh passed at `:583`, in `executeBrowse` after a wait, and in
  `tools.go` `heldMaskState`.
- Fact: with a mask rule or column review on, `describeRelation` calls `Tree.Children` on the parent with refresh.
  `apps/kira-space/internal/tree/service.go:173` then always runs a backend operation and stores the full listing.
- Failure: schema with thousands of tables. Each page an agent browses lists all of them, and an approved or held call
  lists them again. Each listing takes an operation slot on the connection.
- Fix: read kind of the one relation live, for example from `Describe`. Keep the live read: a cached kind can call a view
  a table.

### L3. Two environment-read checks for entry points, older one weaker

- Dimension: duplication.
- Where: `scripts/verify-packaging.sh:100-109` against `entry_env_hits` at `:117`.
- Fact: `entry_env_hits` matches `os.Getenv`, `os.LookupEnv` and `os.Environ` in two entry points. The separate check of
  `apps/kira-space/main.go` matches `os.Getenv` only.
- Failure: `os.LookupEnv("KIRA_X")` added to `apps/kira-space/main.go` passes. No such read exists today.
- Fix: add `apps/kira-space/main.go` to `entry_env_hits`, delete the older check.

## Read, nothing found

- `dbmcp` cover, recheck and held-release order; `maskreview` generations and stale marks; `connfiles` `DismissHold`.
- Describe against listed columns per SQL adapter: no table stays refused for good.
- Fixes of `review-p971-wire.md` and `review-p972.md` in this part.
- Vue: config and connection dialogs, privacy tab, repo file view, port dialogs.
- `internal/shell` Wails split, `internal/boundmethods`, release workflow, check scripts, dedup families.
- Test, contract and spec edits: removed asserts match the P972 owner rule.
