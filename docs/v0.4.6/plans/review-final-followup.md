# Final follow-up review: fix commits after the final and parity reviews

- Base: `0b01b41b99`. Tip: `619d227e94`.
- Method: raw diff and source, `codegraph_explore` for callers and reuse, `primitives.md`, `families.ts`. Nothing was
  built, linted or run, so no finding is reproduced by a run.
- Counts: High 0, Medium 1, Low 2. No security, performance or duplication finding.

## Commits

Reviewed:

- `0df20c7693`, `384d10cabf`, `f6dba1bfac`: editor marks, whole words and every caret, gutter drag.
- `09b7692e9f`, `126042af0a`, `7e9579524a`: masking copy, relation kind from Describe, entry point environment scan.
- `7883be67da`, `7a7a08e37d`, `61648e47f5`, `18880a7615`: parity review fixes L1, L2, L3, L5 and M1.
- `e183489efa`, `75f1429c45`: comment rewraps, no behaviour.
- `59f0c5e4a3`, `a3d77b1e3c`: terminal shader cache for specs, commit-in-flight spec.
- `eab8fbb196`: the one merge with a hand-resolved conflict, resolution only.

Excluded, duplication fixes: `e4fa63fcb9`, `2fdcbd1915`, `39869961dd`, `303231d4f8` (also closes parity L4),
`0baa4baad9`, `b272315c39`, `9cc2eb3601`, `ffa7341fc1`, `633a83df5a`, `6e1db1ee62`, `2bb5b42947`, `af95d3a03d`,
`2bac0a80a9`, `7eb03e578b`, `f72345a445`, `e280f84316`, `a40542b849`. Docs-only commits skipped.

## Medium

### M1. Foreign-table partition can no longer be opened

- Dimension: correctness. From `126042af0a`.
- Where: `apps/kira-space/internal/adapters/postgres/catalog.go:259` (`getRelationInfo`), map at `:115`.
- Fact: `getRelationInfo` now answers not found when `relkindToNodeKind` lacks the relkind. The map has no `f`.
  `listPartitions` (`:190`) has no relkind filter and lists every partition as `table`, foreign ones included. The
  check is not limited to Describe: `getReadTarget` (`:415`) and `buildDefinition` (`definition.go:306`) use the same
  lookup, so read, count, mutate and definition fail too.
- Scenario: partitioned table with a `postgres_fdw` partition. Expand it, open that partition. Grid shows
  `relation "app"."orders_2019" not found` instead of rows. Before the commit it opened.
- Fix: map `f` to `table`, as `listPartitions` does. Keep the refusal of unlisted kinds in `Describe` only, so reads do
  not depend on it. Add a foreign partition to the Postgres adapter test.

## Low

### L1. Add Next Occurrence after Select All Occurrences picks parts of other words

- Dimension: correctness. Rest of final review M1, from `384d10cabf`.
- Where: `apps/kira-space-gpui/crates/kira-editor/src/view.rs:771` (`select_all_occurrences`).
- Fact: whole-word matching carries on only while `word_run` equals the current selections. `add_next` sets it,
  `select_all_occurrences` reads it and never sets it. After it the selection is not empty and the run does not match,
  so `whole` is false. Monaco keeps the session, whole word included, after either action.
- Scenario: text `id idx id`, caret in `id`, Ctrl+Shift+L selects both `id`. Ctrl+D, or Ctrl+Shift+L again, also selects
  the `id` in `idx`. Typing then rewrites `idx`.
- Fix: set `word_run` from the new selections when `whole`, as `add_next` does. Extend `keys_act_at_every_caret`.

### L2. Masking copy names one of the two allowed filters

- Dimension: correctness (UI text). From `09b7692e9f`.
- Where: `packages/theme/src/i18n/en.json:13823` (`limitsBestEffort`).
- Fact: copy says a browse refuses any filter on a masked column "except is-empty". `browse_table` allows `isNull` and
  `notNull` (`apps/kira-space/internal/dbmcp/browse.go:281,361`). Both test for null, not for an empty string.
- Scenario: a person reads that only one test is allowed and that it covers empty text. An agent's `notNull` filter
  runs, and an `eq ""` filter is refused.
- Fix: "except whether it is null".

## Checked, nothing found

- Multi-caret delete and copy: last line, empty last line, whole text, two selections on one line, neighbouring lines,
  selection order, one undo step, offsets past the end (library clips them).
- Kind now read from the catalog: MySQL and MariaDB, SQLite and ClickHouse list and describe the same kinds. A cached
  kind is not used under masking: that read still passes refresh.
- Shelf anchor, toolbar menus, file view menu key, locked review: each review fix does what its finding asked.
- Grid row drag: no sideways scroll, and the timer no longer runs over the gutter.
