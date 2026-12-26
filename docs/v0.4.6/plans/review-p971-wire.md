# P971 delta review, first pass

- Base: `09858c8f91`, pinned tip of last review session (`review-since-mid.md`, removed in `a1ae54b1cc`).
- Tip: `4a5d98e4df`.
- Method: read diff and source, `codegraph_explore` for callers and reuse. No build, lint or test run, so no finding is
  reproduced by a run.
- Counts: High 0, Medium 3, Low 8.
- Judged by owner rule of P972: table list, masks and column review cover `browse_table` and `list`/`describe` only.
  Unmasked `run_query` results, plans and errors are not findings.

## Medium

### M1. Browse shows a new column that column review has not seen

- Dimension: security, correctness.
- Where: `apps/kira-space/internal/dbmcp/browse.go:577,713`; `apps/kira-space/internal/maskreview/service.go:151,174`;
  `apps/kira-space/internal/dbmcp/tools.go:263`.
- Fact: browse reads columns live (`describeRelation` with refresh) when connection has a mask or a withheld column.
  `ColumnReview.For` serves a check up to 30 s old (`MaxAge`). `Withheld.Names` lists known unreviewed names, so a column
  the check never saw is in no list and passes.
- Scenario: review on, one mask rule. Migration outside Kira adds `ssn`. Within 30 s of the last check an agent calls
  `browse_table` without `columns`. Result holds raw `ssn`, neither masked nor reviewed.
- Second way in: `MarkStale` runs only after success. Agent's `ddl` call sends `ALTER TABLE t ADD ssn text; SELECT bad`.
  Engine commits the first statement, second fails, early return skips `MarkStale`. Next browse trusts the old check.
  This order predates the base.
- Fix: keep checked column set per table in review entry. In browse, a described column missing from it forces one new
  check, or is withheld. Call `MarkStale` for every executed non-read call, before the error return.
- Status: fixed in 86bd45c2c4. A browse checks again when the table holds a column the last check never saw; `MarkStale`
  runs before the error return. Tests: `TestDbMcpColumnReviewNewColumnWithinFreshness`,
  `TestRunQueryMarksColumnCheckStaleAfterFailedWrite`.

### M2. Order by `_id` leaks order of a masked field inside a compound `_id`

- Dimension: security.
- Where: `apps/kira-space/internal/dbmcp/browse_mongo.go:81,94`; `apps/kira-space/internal/mask/document.go:73`.
- Fact: `Holds("_id")` sees a rule on `_id` or `_id.<path>` only. Plain rule `email` masks that field at any depth, so it
  also masks `_id.email`.
- Scenario: collection with `_id: {email, day}`, rule `email`. `browse_table` sorts by `_id` by default, and on request
  ascending or descending. Values come back masked but in `email` order; paging shows each row's rank.
- Fix: with any plain rule, treat `_id` as masked for order unless known scalar. Simplest: use existing
  `noImplicitOrder` path and paging note, and refuse explicit `_id` order.
- Status: fixed in 82f7cce56b. A plain mask rule treats `_id` as masked for order. Test:
  `TestPlanBrowseMongoIDOrderUnderPlainRule`.

### M3. No client shows the `mcp-held` prompt

- Dimension: correctness. Planned work, open: `P972-plan.md` 4.8. Must land before release.
- Where: `apps/kira-space/internal/connections/notices.go:39`;
  `apps/kira-space-gpui/crates/kira-connect/src/lib.rs:91`; `apps/kira-space-gpui/crates/kira-shell/src/prompts/mod.rs:44`.
- Fact: backend opens prompt kind `mcp-held`. GPUI registers only `Kind::MASKING` for connections; `supported()` drops
  unknown kinds.
- Scenario: user updates with a restricted Postgres connection or a masked Redis one. Upgrade sets query modes to deny
  or turns MCP off. Agent calls start to fail. App shows no reason and no buttons to keep closed or reopen.
- Fix: land `held_prompt.rs` and both banners. Do not ship upgrade hold without them.
- Status: fixed in b08e216f5c. GPUI shows the `mcp-held` prompt. Spec: `connection-mcp-held.spec.ts`.

## Low

### L1. "Keep closed" does nothing while query hold is pending

- Dimension: correctness.
- Where: `apps/kira-space/internal/connfiles/upgrade.go:128`; `apps/kira-space/internal/connections/notices.go:33`.
- Fact: update matches `mcp_queries_hold = holdNotice` only. `McpQueriesHeld` is also true for `holdPending`.
- Scenario: connection file is invalid or read-only, so hold stays pending. User presses keep closed. Call returns
  success, no row changes, next `syncNotices` opens the notice again.
- Fix: return an error that names the file problem when row is pending, or store dismissal beside pending state.
- Status: fixed. Keep closed writes a pending hold to the file first and returns the file error.

### L2. Masked browse describes the table twice

- Dimension: performance.
- Where: `apps/kira-space/internal/dbmcp/browse.go:577,713`.
- Scenario: each masked `browse_table` does two live catalog reads, for MongoDB two `listCollections`. On a slow or
  remote server every page pays both.
- Fix: refresh only in `executeBrowse`; planning call takes cached entry. Preview comparison there already catches a
  difference. Alternatively skip second read when no approval wait took place.
- Status: fixed in dd2a8945a2. Only a browse that waited for an approval reads the catalog again.

### L3. Review commit list builds one row per loaded commit on each render

- Dimension: performance.
- Where: `apps/kira-space-gpui/crates/kira-git/src/review_commits.rs:280`.
- Fact: `(0..count)` allocates a sha `String` and a `ListRow` each. Removed code built rows for keys only when needed and
  said so in a comment.
- Scenario: review of a branch with thousands of loaded commits. Every hover, focus move or push that renders the view
  allocates all rows again.
- Fix: hold rows in `Rc<Vec<ListRow>>`; rebuild when store or expansion changes.
- Status: fixed. Rows are held until the review notifies.

### L4. Kept row of a list with uneven heights uses the wrong height

- Dimension: correctness.
- Where: `apps/kira-space-gpui/crates/kira-ui/src/list/virtual_list.rs:938`.
- Fact: vendored list draws one extra row, the first that starts at or past viewport end
  (`vendor/gpui-base/src/virtual_list.rs`, `visible_range`). So a row is undrawn once the row before it starts past the
  end. `scrolled_out` tests held row's own height instead of the previous row's.
- Scenario A: focused commit is expanded (300 px), rows above are 28 px. User scrolls up until it starts 100 px below
  viewport. List does not draw it, `scrolled_out` returns `None`: row unmounts, focus and keys are lost.
- Scenario B: focused row is 28 px, row before it is 300 px and partly visible. Both list and `kept` draw the row: two
  elements with one id and one focus handle.
- Same test stood in `review_commits.rs` before; now every uneven list has it.
- Fix: compare `top - heights[index - 1]` with view height (first row: 0).
- Status: fixed, with a unit test of `scrolled_out`.

### L5. Doc comments sit on the wrong item

- Dimension: maintainability.
- Where: `apps/kira-space-gpui/crates/kira-ui/src/style.rs:247`: text for `medium()` now heads new `regular()`.
  `apps/kira-space-gpui/crates/kira-data/src/grid/sql.rs:10`: "Path kinds that are part of a table's name" now heads
  `struct Writer`; list moved to `kira-studio/src/path.rs`.
- Fix: move first comment back to `medium()`, delete second.
- Status: fixed.

### L6. Primitives row names a function that does not exist

- Dimension: maintainability, duplication.
- Where: `docs/architecture/primitives.md:292` cites `Clock::date_of`. Code has `Clock::iso_date` and `Clock::today`
  (`kira-core/src/clock.rs:83,89`).
- Scenario: reuse search for the cited name finds nothing, so next writer adds a second date helper.
- Fix: name `Clock::iso_date` and `Clock::today` in the row.
- Status: fixed.

### L7. Release of a held result does not check the query mode

- Dimension: correctness, plan deviation.
- Where: `apps/kira-space/internal/dbmcp/tools.go:317` (`recheckHeld`).
- Fact: `P972-plan.md:83` says held results are re-checked for exposure and mode. Code checks exposure, and masks for a
  browse; for query modes it returns "" after that.
- Scenario: result of a `read` query waits for review. User sets `read` to deny, then releases the older card. Result
  goes to the agent. Release is explicit, so impact is small.
- Fix: withhold when the mode is deny now, or correct the plan line.
- Status: fixed in dd2a8945a2. A held result is withheld once its mode is deny. Test:
  `TestHeldResultWithheldOnceModeDenies`.

### L8. MongoDB browse preview is not what a reader expects

- Dimension: correctness of approval card.
- Where: `mongoClausePreview` in `apps/kira-space/internal/dbmcp/browse_mongo.go`.
- Fact: `like` filter shows as `$like`, no MongoDB operator. JSON encoder escapes `<`, `>` and `&`.
- Scenario: agent filters `name like a<b%`. Card shows `$like` and `a\u003cb%`; approver sees neither real operator nor
  real text.
- Fix: show the regular expression that runs, or label it `like`; encode with `SetEscapeHTML(false)`.
- Status: fixed in dd2a8945a2. The preview labels the filter `like` and keeps `<`, `>`, `&`. Test:
  `TestMongoPreviewLikeAsTyped`.

## Duplication

No new duplicate feature or helper found in read code. Range mostly merges copies: `committed`, `Flight`, `field_spec`,
`Shared::get_or_new`, `in_window`, `folder`, `ConfigSecrets`, `NamePrompt`, `walk_reader`. Each has a real caller and a
`primitives.md` row. Rows and guards were compared with new code; `check-docs` was not run.

## Checked, nothing found

- Go: table allow list on `list`, `describe`, `browse_table`, also after approval wait; path and filter shape refusals;
  MongoDB operator injection; view refusal under masking; masking walk over nested and extended JSON; nested column
  detection and `NoImplicitOrder` per SQL adapter; foreign key names outside the list; browse timeouts; migrations 0152 and
  0153 against `heldModes`; error text under masking.
- GPUI: write seam drops page cache before other tabs reload; key write reloads its listing through the tree, not the
  page cache; per-window op log filters and Clear; config review pull and deactivate no longer cancel each other; API send
  and stop; unused-secret delete; file dialogs; terminal move and adopt; diff split; log drag select; reduced motion.

## Known and recorded, not reported

- Restricted file first seen after upgrade keeps its query modes (`docs/architecture/known-open-items.md`).
- `like` scans, stored order with a masked key, JSON in plain text columns.

## Not covered

- Test files, spec-lock baselines, site shots, generated code, component gallery: listed, not read.
- `scripts/checks/gpuiBlocks.ts` and changes in `packages/workbench/src/testing`: skimmed or not read.
- GPUI visual fidelity: spacing and widths read as code, no pixels compared.
- `P972-findings.md` decision text; removed SQL parser code beyond a check that callers are gone.
