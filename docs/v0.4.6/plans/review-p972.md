# P972 review

- This file is P972's own review, together with the P971 delta first pass (`review-p971-wire.md`,
  `09858c8f91..4a5d98e4df`).
- Base: `4a5d98e4df`, tip of that first pass.
- Tip: `d5cc1d02d1`.
- Commits read: `86bd45c2c4`, `9079ede893`, `82f7cce56b`, `e8ce700f0c`, `81793a1914`, `b08e216f5c` (brought in by merge
  `16a0e1345f`), `501c9bf35f`, `dd2a8945a2`, `6ab55792c7`, `ee89343545`, `c5e1211438`.
- Method: read diff and source, `codegraph_explore` for callers and reuse. No build, lint or test run, so no finding is
  reproduced by a run.
- Counts: High 0, Medium 2, Low 4.
- Judged by owner rule: table list, masks and column review cover browsing only. Unmasked `run_query` results and writes
  under allow or ask are not findings.

## Medium

### M1. Browse passes an unreviewed column when the forced check does not see it either

- Dimension: security, correctness. Rest of P971 M1.
- Where: `apps/kira-space/internal/dbmcp/review_gate.go:46-50`; `apps/kira-space/internal/maskreview/service.go:200-202`,
  `:211-217`, `:250-256`, `:528`.
- Fact: `coverColumns` finds a column the review never saw, calls `MarkStale` and returns the new mask state. It does not
  test `Covers` on that state. An uncovered column is in no withheld list, so its values pass raw.
- Scenario 1: column review on, no table list. Schema `s2` is created after Kira connected. The check walks containers
  from the tree cache (`Children(..., w.o.containers)`, false from `For`), which has no expiry. Agent browses
  `database:app/schema:s2/table:t`. Browse lists `s2` itself, finds `t`, and forces a check. Check never visits `s2`.
  Page holds every unreviewed column of `t`.
- Scenario 2: a background check has read table `t`, then `ALTER TABLE t ADD ssn` commits, then a browse calls
  `MarkStale`. The background check then stores its entry with `stale` unset, since `MarkStale` does not move `gen`.
  `For` accepts that entry at `:200`. `ssn` passes.
- Fix: test `Covers` again after the check. Still uncovered: check once more with containers refreshed, then refuse or
  withhold the uncovered columns. Let `MarkStale` move a counter that `store` compares, so a check started earlier is
  stored as stale.
- Fixed. `coverColumns` tests coverage after the check, rechecks past the container listing (`Recheck`), then refuses.
  Refusal, not withholding: the release recheck compares whole mask states. A `marks` counter makes a check started
  before `MarkStale` stale, `FileChanged` included. Tests: `TestCoverColumnsUnseenColumns`, `TestMarkStaleDuringCheck`.
  A PostgreSQL foreign table is in no column listing, so under column review it now refuses instead of passing raw.

### M2. Masked MongoDB browse still reads system databases that copy other collections' values

- Dimension: security.
- Where: `apps/kira-space/internal/dbmcp/browse.go:243-246`; `apps/kira-space/internal/adapters/mongo/catalog.go:14-30`.
- Fact: `ee89343545` refuses collection names that start with `system.`. `local.oplog.rs`, `config.transactions` and
  `config.image_collection` do not start so. Database listing hides `admin`, `local` and `config`, but listing one by
  path works, so `describeRelation` accepts it.
- Scenario: replica set, database user may read `local`, mask rule on `profile.email`, no table list. Agent browses
  `database:local/collection:oplog.rs`. An insert entry holds the document under `o`, so the field is `o.profile.email`.
  Dotted rules match from the root, so the value is raw. Update entries spell nested fields in diff form, which a rule
  can miss too. Column review never lists these collections.
- Fix: on a connection with masking or withheld fields, refuse databases `admin`, `local` and `config` too. Use one shared
  list with `catalog.go`.
- Fixed. Masked browse refuses `admin`, `local` and `config` (`adapters.MongoSystemDatabase`, shared with the tree
  listing). Test: `TestPlanBrowseMongoSystemDatabasesUnderMasking`.

## Low

### L1. An approved count is always withheld when masking applies

- Dimension: correctness. Predates the base, fails closed.
- Where: `apps/kira-space/internal/dbmcp/browse.go:763`; `apps/kira-space/internal/dbmcp/tools.go:330-336`.
- Fact: a count returns an empty `maskset`. `recheckHeld` compares it with the current one.
- Scenario: one mask rule or one withheld column, result review on. Agent browses with `count: true`, user approves the
  result. Agent gets "masking rules or column review changed". Each retry ends the same.
- Fix: return `set` for a count.
- Fixed. A count returns the mask state. Test: `TestDbMcpBrowseReviewCount`.

### L2. Release of a held browse result rechecks against old settings

- Dimension: security.
- Where: `apps/kira-space/internal/dbmcp/tools.go:320-334`.
- Fact: `recheckHeld` resolves the current `summary` but passes the old `rv.summary` to `maskStateFor`. It does not check
  the table list.
- Scenario: a browse result waits for the user. User turns column review on, or takes that table off the list, then
  approves. Result goes out as if nothing changed. User saw the text, so harm is small.
- Fix: pass the new `summary` and check the path against its table list before release.
- Fixed. Release checks the current table list, mask state and column coverage (`heldMaskState`). Test:
  `TestDbMcpBrowseReviewSettingsChanged`.

### L3. SQL "base tables only" refusal trusts a cached kind

- Dimension: security.
- Where: `apps/kira-space/internal/dbmcp/browse.go:685`, `:236`.
- Fact: relation kind comes from the tree cache. Only MongoDB refreshes it. The cache has no expiry.
- Scenario: mask rule on `email`. After Kira listed the schema, a migration outside Kira replaces table `users` with view
  `users` that selects `email AS contact`. Browse still sees a table, so the view refusal does not fire and `contact`
  shows raw. With column review on, `contact` is withheld as new; mask rules alone do not catch it.
- Fix: refresh the listing for SQL as well when masking applies, or take the kind from the live describe.
- Fixed. The relation kind is listed afresh under mask rules or column review, SQL included. Test:
  `TestDbMcpBrowseTableBecameView`.

### L4. Connection dialog contradicts the closed modes while the file cannot be written

- Dimension: correctness.
- Where: `apps/kira-space-gpui/crates/kira-connect/src/held.rs:28`, `:40-50`.
- Fact: both notes read query modes from the file form. While an upgrade hold is pending, the file still says allow or
  ask, but the stored modes are deny.
- Scenario: restricted connection with `read: allow` in a file Kira cannot write. After the upgrade the dialog hides "query
  access is off" and shows that queries are not checked or masked. Access is denied, so nothing leaks.
- Fix: when the record has `mcp_queries_held` and the form is unedited, show the held note and not the unrestricted note.
- Fixed. With `mcp_queries_held` and an unedited form, the held note shows and the unrestricted note does not.
  Compiled with clippy; no UI spec added or run.

## Duplication

None found. Held prompt shares `routed_prompt::show` with the masking prompt, and `CheckFieldPath` is shared. Both have
rows in `primitives.md`.

## Checked, nothing found

- `82f7cce56b`: masked MongoDB browse sends no default `_id` sort and no keyset.
- `dd2a8945a2`: mode recheck on release, `like` shown as typed, one describe without a wait.
- `MarkStale` runs before the error return of a failed write or DDL call.
- MongoDB conditions bind values as BSON; field paths are checked, so neither is read as an operator.
- Upgrade: modes go to deny on restricted SQL and MongoDB connections, in store first and in file after. Keep closed on
  an unwritable file reports the error and leaves the hold.
- GPUI: Keep off error stays in the prompt; Remove all leaves MCP off.
- Release note names the breaking change.

## Known and recorded, not counted

- Restricted file first seen after the upgrade keeps its query modes (`known-open-items.md`).
- Masking by name misses a renamed copy inside a base table, and JSON in a text column.

## Not covered

- `fa1023d257` and `723a28039e` (spec locks) were listed, not read.
- Translations other than English.
- Other rows' commits in the range (P965, P968, P970, P971).
