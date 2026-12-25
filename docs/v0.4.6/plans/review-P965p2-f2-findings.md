# Review: P965 Part 2 packet F2 and the port-g commits

- Tip reviewed: `1b0a230189`.
- Scope 1, F2 since `d1b0d4721e`: `c30e63744d`, `430ae5d53d`, `f6e3a0c22a`, `85964fd6f0`, against
  plan sections 4.3 and 5.
- Scope 2: port commits `56604c3a44` to `31d069243f` (merges included), then the review-fix commits
  up to `1b0a230189`.
- F1 had not landed and is not reviewed.
- Source reading only. No build, no test. Runtime effects below come from reading the code and the
  gpui 0.3.0 source. The guard probes in finding 8 were run against `styleSites`.

Counts: 8 important, 12 nits. All important findings are in scope 1. Scope 2 has no important
finding.

Paths: `UI` is `apps/kira-space-gpui/crates/kira-ui/src`, `G` is `apps/kira-space-gpui/crates`.

## Important

### 1. `query_state` covers less than the web `QueryState`

`G/kira-core/src/view/query_state.rs:21-34,46-104`; web
`packages/workbench/src/components/QueryState.vue`.

- Web takes `loadingLabel`, `errorLabel`, `errorTestid` and slots for loading, error and empty. The
  GPUI helper fixes the loading text, the failed title and the marks `query-error` and
  `query-loading`.
- Web call sites that need the missing parts: `errorTestid` 6 (StudioMcpKeptPane,
  ConnectionMcpTables, ConnectionMaskReview, ConfigFileDialog, ScheduleConfirmDialog,
  RunScriptDialog), `loadingLabel` 3 (AdePlanView, ConnectionMcpTables, ConnectionMaskReview),
  `errorLabel` 2.
- Inline `Empty` drops `glyph` and `hint` without a word (`..` at line 100). `Empty` has no action.
- Web hides Retry when the error is not retryable. Here each caller must remember it, although
  `kira_query::error::is_retryable` exists (`G/kira-query/src/error.rs:17`).

Failure: a packet moves `G/kira-shell/src/settings/mcp_kept.rs:166-180` or
`G/kira-ops/src/automations/file_dialog.rs:420-437` to `query_state`. The marks
`settings-kept-error` and `run-file-error` vanish and specs that look them up fail. The writer then
wraps the helper or keeps the hand-built block. A writer who passes `retry` always shows Retry on an
error that cannot succeed.

Direction: optional label and mark setters, an action for `Empty`, and an error input that decides
Retry itself.

### 2. `query_state` has no caller and no gallery entry

`G/kira-core/src/view/query_state.rs:46`. Only `view/mod.rs` names it. Plan 4.3 asks for a gallery
entry and a web twin per item. The copies it was made from stay in
`G/kira-ops/src/docker/panel.rs:661-691`.

Failure: nothing has drawn it or compared it with the web, so the first M packet finds its defects.
The gallery coverage test reads only kira-ui, so it stays green.

### 3. `table` cannot carry the tables the M packets must move

`UI/table.rs:49-114,182-252`. Missing, with a site that needs each:

- Row mark, data attributes, role and name. Rows are always `table-row`. Definition rows are
  `definition-row` with role and name (`G/kira-data/src/definition/sections.rs`); web hosts rows are
  `host-row-<id>`.
- Cell mark and cell text colour: `definition-column-name`, `definition-data`, `host-state`.
  `Cell::Element` works, but each screen then styles text by hand again.
- Row context menu: definition columns, web `ColumnsSection.vue:73`.
- Wrapping cells and rows as tall as their content. Rows have a fixed height; header compare uses
  wrapped cells (`G/kira-api/src/http/compare.rs:231`, web `ResponseDiffDialog.vue`).
- Right alignment: web `EngineDiskSection.vue:66,74`, `HostsPane.vue`.
- Maximum column width: web `max-w-60`, `max-w-80`.
- A head that stays while rows scroll. Web `TableHeader` is sticky. Here head and rows are one
  column, so a scrolling wrapper moves the head out of view.
- Hover fill shows on rows with no press.

Failure: M writers keep hand-built rows, or widen `table.rs` in six packets at once.

### 4. Pressable table rows work by mouse only

`UI/table.rs:224-232`. The row uses `.id().on_click()`: no focus handle, role, focus ring, Enter or
Space. `docs/architecture/primitives.md` sends presses through `press::pressable`.

Failure: a keyboard user cannot reach or open a row in any table moved to this component.

### 5. A content-sized column panics in a debug build on text with a newline

`UI/table.rs:116-133`. The width measure calls `shape_line`, which has
`debug_assert!(text.find('\n').is_none())` (gpui `text_system.rs:793`).

Failure: a column comment, default expression or header value with a line break stops a debug build
and any UI spec run on one. The measure also shapes every row's text on every draw.
`widest_key` (`UI/controls/surface.rs:864`) has the same call and predates F2.

### 6. Element ids come from text that repeats

- `UI/forms/field.rs:133-138`: the changed dot's id is its label, the same word for every field.
- `UI/controls/badge.rs:297-300`: `tip` uses the testid as id.
- `UI/controls/badge.rs:222-223`: `removable` keys its id and focus handle on `<testid>-remove`.

Repeated chips and fields under one parent id then share state. Existing code already works around
this: `G/kira-ade/src/activity.rs` gives each entry its own parent id.

Failure: web `EditInPlaceSection.vue` marks about ten fields as changed in one form. With two
changed, both dots share one tooltip state, and the dot not hovered cancels the other's tooltip. In
a list of removable chips, all share one focus handle: the ring shows on each, and Tab reaches one.

Direction: take a key, as `Button::focus_key` does (`UI/controls/button.rs:308`).

### 7. `Card::base(gpui::Div)` is a free style override

`UI/controls/surface.rs:83-88`, used by `G/kira-core/src/view/approval.rs:26`. Plan 4.3 says "No free
style override. Extra layout goes on a wrapper".

- `key_value_row` (`surface.rs:799`) and `detail_row` (`approval.rs:20`) return a bare `Div`, so
  callers can restyle them. Older `section_heading` and `field_legend` do the same.
- Badge still takes raw colours through `fill`, `ink` and `edge` (10 `BadgeVariant::Chip` uses, all
  older than F2). The plan asked for method and status look variants; none was added, so method chips
  keep passing colours.

Failure: a screen passes `card(..).base(div().p(..).bg(..))`. The share report counts it as reuse,
and cards drift apart again.

### 8. Guard hole: yes, screen styling escapes `gpuiStyle.ts`

`scripts/checks/gpuiStyle.ts`, `scripts/checks/gpuiShare.ts:135`. Each form below returned 0 sites in
a probe; `px(240.)` returned 1.

| Form that escapes | Seen in screen crates |
| --- | --- |
| `icon(..).size(13.)`, bare number to a setter | 83 sites |
| Number inside an expression: `px(if a { 3. } else { 2. })`, `px(2.0 * T + 6.0)` | about 11, e.g. `G/kira-ade/src/plan/day.rs:54`, `plan/branches.rs:243`, `plan/card.rs:182`, `G/kira-data/src/stream/rows.rs:172` |
| `.width(480.0)` on a component | `G/kira-ade/src/plan/family.rs:193`, `plan/sandbox.rs:224`, `G/kira-api/src/request/popover.rs:431`, `G/kira-git/src/toolbar.rs:134` |
| Library presets: `rounded_sm()`, `border_2()`, `shadow_md()`, `text_xs()` | 23 to 35 sites |
| `cx.theme().mono_font_family.clone()` as a font | 14 lines |
| Local binding: `let w = 240.0; .. px(w)` | probe only |
| Tuple constant | `G/kira-api/src/request/chrome.rs:37` `PANE_RANGE` |

`gpuiShare.ts` counts a call to a shared component as shared without reading its chain, so
`section_heading(..).bg(..).rounded(..)` counts as reuse.

Failure: an M packet reaches "0 raw values" while the sizes above stay, or a writer moves a literal
into a `let` and the count falls.

Direction, before M starts: count any number literal inside a length call's arguments, list
component length setters, ban the presets by name, and flag style setters chained on a shared call.

## Nits

1. `UI/controls/surface.rs:169-211`: `detail_section` draws the section card by hand instead of
   using `card(CardVariant::Section)`. It lacks web `flush`, which three docker-ui sites use
   (`ResourceDetail.vue:127`, `EngineOverview.vue:266,291`). M4 needs it.
2. `UI/controls/surface.rs:143-154`: `selected` and `tone` add a 1 px border only when set, so
   content moves by 1 px on selection. `tone` is not on the mark. A card has no press, so a pick
   card stays hand-built.
3. `UI/controls/surface.rs:799-815`: `key_value_row` has no density, mark or baseline alignment.
   With `KeyValueColumns::Auto` each row sizes its own key, so columns are ragged. Web `annotated`
   columns (`ExecFields.vue`) have no counterpart.
4. `value_chip`, `branch_chip` and `path_chip` return `impl IntoElement`, so `tip` and `removable`
   cannot be used on them. `named_colour_chip` returns `Badge`.
5. `alert` has the fixed mark `alert`. Callers wrap it to add their own name.
6. `UI/table.rs`: `column(title)` will read the same as F1's planned layout `column(gap)`, and
   several crates have a local `column`. Rename before callers exist, e.g. `table_column`.
7. `ColumnWidth::Fixed(Pixels)` and `KeyValueColumns` take raw numbers. Move to F1's width scale
   after the join.
8. Plan section 6 names a `gpui-card` family. It was not added, and no commit says why.
   `gpui-table-head` matches only helpers named `cell` or `head_cell` (baseline 3, plan counted 13
   heads). It misses `G/kira-api/src/http/compare.rs:270`.
9. An `icon_only` toggle group has no tooltip unless the caller adds one per item, so a mouse user
   sees a bare glyph.
10. `query_state.rs:48-79`: pane loading marks through `.testid(..)`, failed and empty through a
    wrapping `mark(..)`. One shape is enough.
11. `G/kira-ade/src/plan/later.rs:197-204` repeats `kira_ui::controls::focus_for`, which the crate
    already uses in `plan/fold.rs`.
12. `G/kira-ade/src/activity.rs:269-283`: web's open-review button shows a pending state, this one
    does not. `activity.rs:1124-1133` builds a tooltip wrapper that `Badge::tip` now covers.

## Scope 2

No important defect in architecture, correctness, performance or duplication. Nits 11 and 12 are the
only findings. Read closely and found sound: Later row Alt+Up and Alt+Down order, search text
tooltip, `DiffPane.failed` clearing on success, wrapped log list at the 5,000-line cap, tab strip
keyboard use, per-window blame state, disabled params form, copied state, folder picker helper.
