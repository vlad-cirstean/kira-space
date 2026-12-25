# P965 Part 2 review: M4 and M6

- Scope: M4 (`kira-ops`, `kira-markdown`) and M6 (`kira-git`, `kira-review`, `kira-review-window`, `kira-graph`).
- Base: M4 `1594bd728b`, M6 `0f3095b4f1`. Tip: `b47594a4f8`.
- M4 commits: `ab97f50561` to `7817405574`. M6 commits: `1ab5de0e39` to `d0b44b1d4b`.
- Not covered: M2 (`kira-shell`), still being edited.
- Method: diff, source, web twins, `primitives.md`, `families.ts`, `codegraph_explore`. Nothing built, linted or tested.
- Counts: 4 important, 8 minor.

Paths: `G` is `apps/kira-space-gpui/crates`. `ops` is `G/kira-ops/src`, `git` is `G/kira-git/src`.

## Verdict on the share

- Adoption is partly real. `query_state`, `detail_header`, `field`, `tool_button`, `toned` and `muted` replaced hand-built copies with
  true callers. Several local helpers are gone. No near-duplicate component was added to `kira-ui`.
- `gpuiShare.ts` and `gpuiStyle.ts` were not loosened by these packets. Their blind spots flatter the result.
- `kira-ops` claims 76.9 %. Findings 1 and 4 lower it to about 70 %, or about 66 % with the content boxes of finding 5.
  Estimate, not a run of the script: 355 shared, 39 own and 68 layout sites follow from the packet's two shares and own count.
  Then 23 restyled `muted`, 12 hidden rows and 3 `medium` move to own look; 24 `spacer` boxes move to layout.
- Target is 75 % per crate, so `kira-ops` is not there yet.

## Important

### 1. Own look is invisible to the share counter

- Where: `scripts/checks/gpuiShare.ts:26`, `:75`, `:142`, `:166`, `:178`.
- Three gaps hide styled boxes from share, own rate and `ownSites`:
  - `h_flex` and `v_flex` of `gpui_component` are neither raw nor layout helpers. The packets now use them at over 100 sites.
  - `localNames` takes every `fn`, methods included. `LiveRuns::row`, `SearchBox::row` and others make a bare `row(..)` of `kira-ui`
    count as local. `layout::row(..)` is skipped as well.
  - `medium` and `semibold` are absent from `LOOK`, while `font_weight` is present.
- Hidden rows with a look:
  - `ops/automations/preview.rs:126`, `:212`, `strip.rs:82`, `confirm.rs:436`, `file_tabs.rs:43`, `run_dialog.rs:460`;
  - `ops/docker/common.rs:272`, `detail.rs:162`, `:421`, `:477`, `exec.rs:235`, `panel.rs:241`;
  - `G/kira-markdown/src/view.rs:332`, `git/badges.rs:78`, `G/kira-review/src/multi_diff.rs:103`.
- The method shadow also undercounts: `toolbar()` of `kira-ui` in `git/detail_pane.rs:242` and `local_pane.rs:98` earns nothing,
  because `ReviewView::toolbar` exists.
- Fix: treat `h_flex` and `v_flex` as `row` and `column`. Collect free functions only, and resolve a name by the file's imports.
  Add `medium` and `semibold` to `LOOK`. Rerun and record the true figures before J sets floors.

### 2. `gpui-card` guard fell from 7 to 5 with no card adopted

- Where: `scripts/dedup/families.ts:332`; baseline lowered in `d0b44b1d4b` and `3e9296d95a`.
- Both dropped units are still hand-built: `git/badges.rs:78` (`pill`) and `ops/automations/preview.rs:125` (`outlined`).
- They left the count because the pattern needs `div()`, `.border_1()` and `.rounded(..)`. The new code writes `row(..)`, `.round(..)`
  and, in `outlined`, `.border(px(HAIRLINE))`.
- Every migrated crate uses that vocabulary, so the guard no longer catches a new copy. `gpui-quiet-text` also needs a literal `div()`.
- Fix: match `div|row|column|h_flex|v_flex`, `border_1|border(px(HAIRLINE))|edge`, `rounded*|round|radius*` and `p*|pad*`. Then draw the
  two chips with `badge` or a chip of `kira-ui`, and set the baseline to the measured count.

### 3. Bars of the git and review crates stay hand-built

- The web draws all of these with one `ViewToolbar`. `kira-ui` has its twin, `toolbar()`. M6 deleted `pane_head` and kept these copies:
  - `G/kira-review/src/parts.rs:10`: a local `toolbar()`, equal to `ToolbarKind::Plain`; callers `diff_view.rs:506`, `file_view.rs:830`;
  - `git/review.rs:823` (`bar`, three callers), `git/toolbar.rs:155`, `git/review_files_pane.rs:202`,
    `git/review_comments_pane.rs:53`, `G/kira-review/src/multi_diff.rs:103`.
- Visible drift: the git bars use a 4 px gap, `multi_diff.rs` 8 px. The web and `toolbar()` use 6 px. The comments, files and multi-diff
  bars also miss the bar height.
- The panel bars of the Files window (web `PanelBar`) are by hand too: `G/kira-review-window/src/files/pane.rs:515`,
  `files/search.rs:418`.
- The local copy's name also satisfies the `lib` side of the `gpui-bar` guard, `/\btoolbar\(\)/`.
- Fix: use `toolbar()` with its kinds and delete `parts::toolbar` and `review::bar`. Add a wrapping option to `Toolbar` for the
  Files pane and for `ops/docker/logs.rs:351`, whose web twin is `ViewToolbar class="h-auto min-h-bar flex-wrap py-1"`.

### 4. `muted(..).text_scale(TextSize::Sm)` written 23 times

- Where: `ops/docker/overview.rs` (8 sites, first `:315`), `panel.rs:465`, `:469`, `:476`, `stats.rs:88`, `:94`, `:130`,
  `detail.rs:353`, `:383`, `edit_view.rs:384`, `:387`, `common.rs:555`, `resource.rs:195`, `unavailable.rs:88`,
  `ops/automations/live.rs:109`, `side.rs:1224`. `detail.rs:394` and `:483` do the same with `Md`.
- M4 removed the local small-muted helper and inlined its body. Each call restyles a shared component. The counter calls it shared,
  because `RESTYLE` (`gpuiShare.ts:57`) leaves out `text_scale`.
- Fix: add one small muted word to `kira-ui/src/controls/quiet.rs` and use it at these sites. Where the web class is `text-subtle`, use
  the existing `hint`. Then count `text_scale` on a quiet word as an override.

## Minor

### 5. `spacer()` used as a content box

- 24 sites in `kira-ops`, such as `ops/docker/overview.rs:584`, `:624`, `ops/automations/file_smart.rs:305`,
  `ops/repo_file/form.rs:403`, `ops/docker/edit_recreate.rs:378`.
- `spacer` means "takes the free space". Here it is `div().flex_1()` renamed, and neutral in the count.
- Fix: add a named grow box to `layout.rs`, with `min_w_0` built in, and its `primitives.md` mention. Keep `spacer` childless.

### 6. Forms use half of `Field`

- Descriptions are appended as `muted(..)`: `ops/repo_file/form.rs:295`, `:406`, `:461`, `ops/automations/file_tabs.rs:345`, `:514`,
  `:533`, `:572`, `:580`, `file_schedule.rs:295`, `:337`.
- The web's `FieldDescription` is small and subtle, as `Field::description` draws it. These lines are normal size and muted, so forms of
  one app differ.
- `labelled` (`ops/repo_file/form.rs:55`) is a second field: same label weight and column, without the muted label colour.
- `error_line` exists in `ops/automations/form_parts.rs:190` and `G/kira-review-window/src/review/mod.rs:51`, and twice more in
  `kira-ade` and `kira-shell`.
- Fix: use `description` and delete `labelled`. Give `Field::error` a test id, which is why the callers avoid it, then drop
  `error_line` under a field.

### 7. Run command is not the shared code block

- Where: `ops/automations/run_view.rs:157` (`code`).
- The web draws `CodeBlock`. The local box has another fill and no radius. Its comment says selectable, but it draws plain `text`;
  `code_block` draws selectable text.
- `code_block` has no caller outside `kira-ui`, so the component is unproven.
- Fix: call `code_block` and delete `code`.

### 8. Disk table is hand-built

- Where: `ops/docker/overview.rs:620` (`disk_table`): local row closure, head cells and fixed widths.
- The web uses `Table`, with end-aligned columns, data font and a medium total. `kira_ui::table` has `align_end`, `Cell::data` and
  `Cell::element` for the marks. The container table virtualizes and stays out.
- Fix: draw the four columns with `table`. Keep the volume list under it.

### 9. `list_row` has no screen caller

- Where: `G/kira-ui/src/list/row.rs:31`; hand-built twin at `ops/docker/panel.rs:438`.
- The resource row has the same leading, title, meta and selected fill. It cannot use `list_row`, which makes its own focus handle, while a
  `virtual_list` row needs the list's.
- Fix: let `list_row` take a focus handle, as `ActionButton::focus_handle` does. Then move the Docker resource rows onto it.

### 10. One-screen constants fill the shared scale

- Where: `G/kira-ui/src/scale.rs`. It gained 76 constants since the M4 base; M4 added the "Operations screens" block and below.
- Most name one box of one screen (`SCRIPT_ROW_EXTRA`, `EXEC_CHIP_MAX_W`, `CONTAINER_MEM_W`, `RUNS_MAX_SHARE`). Several repeat a value:
  `BODY_MAX_H` and `EDITOR_PANE_H` 288, `LIST_MAX_H` and `PROMPT_EDITOR_H` 320, `SPARK_TALL_H` and `Width::W24` 96.
- `TABLE_HEAD_WEIGHT` (`:207`) is a font weight in a length scale, used once by `kira-markdown/src/view.rs:241`.
- The plan allows named values, so raw values are 0 as asked. Reuse did not grow with it.
- Fix: extend `Width` where the web class is a `w-<step>`, merge equal pairs, and give the weight a `KiraStyle` setter.

### 11. Gap set twice

- Where: `ops/repo_file/form.rs:56`, `:538`, `:678`: `column(Space::S3).gap_by(Space::S1)` and the like.
- Fix: pass the wanted step to `column`.

### 12. Orphan comments

- Where: `ops/docker/overview.rs:493` and `:494`. Their constants moved to `scale.rs`; both lines now float above `table_row`.
- Fix: put the second on the name cell at `:584`. Put the first on its `max_w`.

## Checked and clean

- Handlers, focus keys, test ids and tooltips survive in the converted bars, headers, dialogs and rows.
- `query_state` keeps Retry absent where the old view had none.
- Run and container headers match the web's `DetailHeader`: state, time and model are meta on the title row.
- Multi-diff editors now take 60 % of the window, as the web's `h-[60vh]`; the path is subtle on the web too.
- `separator(Gap)` adds the web's `mx-0.5`. Icon sizes 12 and 13 equal the removed constants.
- `DATA_FONT` replaces the theme's mono family; `primitives.md` asks for `font_data`, and the theme names the same font.
- `kira-graph` is unchanged in the range.
- Performance: no new work per frame worth a finding.
