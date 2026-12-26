# P971 review: duplication fix commits

- Base: `619d227e94`. Tip: `f7b62f7982`.
- Method: raw diff against the code before each commit, `codegraph_explore` for callers and reuse, `primitives.md`,
  `families.ts`. Nothing was built, linted or run, so no finding is reproduced by a run.
- Counts: High 0, Medium 0, Low 2. No security, correctness or performance finding.

## Commits

In range:

- `686f0dfea5`, `2b3fb91bde`: settings number field and switch (finding 6), gallery coverage.
- `7918e28c4d`: connection file dialog boxes on `sync_value` (finding 3, rest).
- `8ac03b4c35`: `code_language` (finding 16).
- `6c3a91e444`, `64a3e84610`: masking copy in specs, spec lock row.
- Not duplication, read for safety only: `f493b31e27`, `15169910d6`, `31b4bd621d`, `0acd999354`.

Before the base, but reviewed here too. They close the same findings document, and `review-final-followup.md` excluded
them, so no review had covered them: `e4fa63fcb9`, `2fdcbd1915`, `39869961dd`, `303231d4f8`, `0baa4baad9`, `b272315c39`,
`9cc2eb3601`, `ffa7341fc1`, `633a83df5a`, `6e1db1ee62`, `2bb5b42947`, `af95d3a03d`, `2bac0a80a9`, `7eb03e578b`,
`f72345a445`, `e280f84316`, `a40542b849`.

## Low

### L1. Finding 8 is marked fixed, but 12 checkboxes still bind to their view by hand

- Dimension: duplication. From `0baa4baad9`.
- Where, all under `apps/kira-space-gpui/crates/`:
  - `kira-git/src/force_push.rs:163`. Same body as `flag_box` in `kira-git/src/dialogs.rs:48`.
  - `kira-connect/src/mcp_tab.rs:181`, `privacy_tab.rs:549`, `privacy_tab.rs:564`, `datagrip.rs:323`,
    `mcp_settings/rule_dialog.rs:309`.
  - `kira-ops/src/automations/file_schedule.rs:338`, `docker/edit_recreate.rs:363`, `docker/edit_in_place.rs:292`.
  - `kira-ade/src/plan/ask.rs:429`, `plan/ask.rs:588`.
  - `kira-api/src/environments/dialog.rs:648`.
- Fact: each is `form_checkbox`, `checked`, and an `on_change` that only updates the view. `view_checkbox`
  (`kira-core/src/view/choice.rs:34`) returns `FormCheckbox`, so `disabled`, `field_label`, `description` and `bare`
  still chain. The findings document listed 5 sites, the commit moved those 5, and the state line reads as complete.
  The `primitives.md` row tells writers to use `view_checkbox` for this case.
- Scenario: no wrong behaviour today. A change to the binding must be made in 13 places, and the row misstates the tree.
- Fix: move the 12 sites to `view_checkbox`, `force_push.rs` to `flag_box`. A checkbox that writes another entity
  (`docker/panel.rs:247`) stays.

### L2. `primitives.md` still names `refresh_button` in `data/paged.rs`

- Dimension: duplication. From `6e1db1ee62`.
- Where: `docs/architecture/primitives.md:218`, row "Refresh, Stop and count buttons of a data view".
- Fact: the commit deleted `refresh_button` from `kira-data/src/paged.rs`. The button is now `view_refresh_button` in
  `kira-core/src/view/refresh.rs`, row at `:250`. Row `:218` still lists it under the old owner. The docs check reads
  owner paths, not names, so it stays green.
- Scenario: reuse search for a data toolbar reads row `:218`, finds no such function in the named file, and the two
  rows disagree on the owner.
- Fix: drop `refresh_button` and "Refresh" from row `:218`, point to row `:250`. Guard `gpui-data-read-buttons` still
  catches a hand-made one in `kira-data`.

## Checked, nothing found

- Finding 1, `ConfigPane` for connections: `load` reads a cached file through `defer_in`. A form edit reaches the editor
  through the self observer, and the editor's own echo equals the draft, so it makes no edit. A save leaves the draft
  clean on the new hash. A failed reload now shows from `error` instead of `lifecycle`. Reload no longer sets a pending
  flag, as in the other config panes. A second Overwrite press is refused while the write runs.
- Finding 2: `Query::open` conversions are equal. Finding 3: `sync_value` conversions are equal, and `Boxes` ignores the
  change event of its own write.
- Finding 4: toggles survive close and reopen of the find bar, since `discard` hands them back. No caller opens an open
  bar.
- Finding 5: `ColumnSizes` measures from the chevron width, which the header lays out. Bounds, key steps, End and double
  click reset are kept.
- Finding 6: bounds, the Git font size `0`, reset and message text are kept.
- Findings 7, 9, 10, 11, 13, 14, 17: equal before and after. The setup log ticks only while it runs.
- Finding 12: the pending-change tooltip of the Git button still replaces the chord tooltip.
- Finding 15: the reread caches the answer before the draft takes it. `follow` skips a dirty draft, so Overwrite keeps
  the typed text.
- Finding 16: the raw editor keeps its narrower table.
- Finding 18: each host follows the overlay stack, so the top dialog stays current. Section handover runs after the file
  dialog exists. Changing the file key rebuilds the dialog.
- Guards named by the findings all exist, each with a row: `gpui-value-sync`, `gpui-find-option`, `gpui-column-drag`,
  `gpui-framed-pick`, `gpui-second-tick`, `gpui-error-line`, `gpui-dialog-layer`, `gpui-config-error`,
  `gpui-query-open`, `gpui-whole-number-check`.

## Not covered

- `review-duplication.md`: no commit reviewed here targets its findings directly. Their state was not checked again,
  beyond the seven that `review-p971-duplication-gpui.md` lists.
- Runtime behaviour. UI suites run in CI.
