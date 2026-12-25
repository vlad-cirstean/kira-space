# Review: P965 Part 2 packet F2 and the port-g commits

- Tip reviewed: `1b0a230189`.
- Scope 1, F2 since `d1b0d4721e`: `c30e63744d`, `430ae5d53d`, `f6e3a0c22a`, `85964fd6f0`, against
  plan sections 4.3 and 5.
- Scope 2: port commits `56604c3a44` to `31d069243f` (merges included), then the review-fix commits
  up to `1b0a230189`.
- F1 had not landed and is not reviewed.
- Source reading only. No build, no test. Runtime effects below come from reading the code and the
  gpui 0.3.0 source.

Open: 2 important (both partial), 4 nits, all in scope 1 or deferred. Scope 2 has no important
finding.

Paths: `UI` is `apps/kira-space-gpui/crates/kira-ui/src`, `G` is `apps/kira-space-gpui/crates`.

## Important

### 2. `query_state` has no screen caller

`G/kira-core/src/view/query_state.rs`. The gallery and its web twin draw it now. The hand-built
copies stay, for example `G/kira-ops/src/docker/panel.rs`, `G/kira-shell/src/settings/mcp_kept.rs`
and `G/kira-ops/src/automations/file_dialog.rs`. The M packets move them.

### 7. Some seams still hand out a restylable value

`section_heading` and `field_legend` (`UI/forms/field.rs`) return a bare `Div`. Badge still takes
raw colours through `fill`, `ink` and `edge`; `kira_core::view::method::method_badge` covers method
chips, and the other `BadgeVariant::Chip` callers still pass colours.

## Nits

3. `KeyValueColumns` has no counterpart of web `annotated` columns (`ExecFields.vue`). With
   `KeyValueColumns::Auto` each `key_value_row` sizes its own key.
7. `ColumnWidth::Fixed(Pixels)` and `KeyValueColumns` take raw numbers. Move to F1's width scale
   after the join.
11. `G/kira-ade/src/plan/later.rs` repeats `kira_ui::controls::focus_for`, which the crate already
    uses in `plan/fold.rs`.
12. `G/kira-ade/src/activity.rs`: web's open-review button shows a pending state, this one does not.
    A tooltip wrapper there is what `Badge::tip` now covers.

## Scope 2

No important defect in architecture, correctness, performance or duplication. Nits 11 and 12 are the
only findings. Read closely and found sound: Later row Alt+Up and Alt+Down order, search text
tooltip, `DiffPane.failed` clearing on success, wrapped log list at the 5,000-line cap, tab strip
keyboard use, per-window blame state, disabled params form, copied state, folder picker helper.
