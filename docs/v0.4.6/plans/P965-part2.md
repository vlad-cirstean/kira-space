# P965 Part 2: Shared components and design tokens

Owner, 2026-12-25: "I want everything to be consistent and have as much reusable stuff as possible. If 80% of all pages
can be reusable components would be ideal. And design tokens or primitives or whatever can be done in gpui."

Owner update, same day: look work of Part 1 waits for guard and shared components. Functional work goes on beside this phase.

Short paths: `G` = `apps/kira-space-gpui/crates`, `UI` = `G/kira-ui/src`, `VC` = `apps/kira-space-gpui/vendor/gpui-component/src`,
`SP` = `apps/kira-space-gpui/specs/look`.

Done when:

- Guard is in `lint:rules`. Screen crates hold 0 raw pixel values, 0 pixel constants, 0 numeric style steps, 0 typed font names.
- Component share of the screens is at least 80 % overall and 75 % in each crate (section 1).
- Every row of the inventory (section 5) marked add or extend exists, has a gallery entry, and has a caller in each crate it names.
- No state differs from the web in more values than at phase start. Look differences listed in `requests-P965.md` for the
  migrated areas are fixed or accepted with a reason.
- `bun run check:phase` green.

## 1. Metric

Measured at `5ffc0e54ad` by a scratch counter, non-test code. Packet G turns it into a repo script; its first run is the
official number and may differ by a few sites. `px(0.)` is no design value: the script skips it (40 of the raw values below).

Screens are crates of layer `slice` and `app` (`[package.metadata.kira] layer`, read by `scripts/checks/crates.ts`). Shared owners are
`kira-ui` and layers `core` and `widget`.

- **Shared site**: a call of a constructor that a shared owner exports (`action_button`, `badge`, `field`, a view's `new`).
- **Hand-styled site**: a `div`, `canvas`, `svg`, `img` or `uniform_list` in a screen with any style call on its chain.
- **Neutral**: a `div` with no style, `mark`, `text`, `tooltip_card`. From packet F1 on also `row` and `column`, as long as the chain
  adds only layout. A chain that adds background, border, radius, shadow, text or font counts as hand-styled again.
- **Component share** = shared / (shared + hand-styled).

| Crate | Raw `px(n)` | Constants (lengths) | Numeric steps | Shared | Layout only | Own look | Share | Share without layout-only |
|---|---|---|---|---|---|---|---|---|
| `kira-ade` | 93 | 13 (5) | 344 | 300 | 240 | 184 | 41.4 % | 62.0 % |
| `kira-shell` | 32 | 27 (13) | 67 | 247 | 220 | 136 | 41.0 % | 64.5 % |
| `kira-api` | 29 | 13 (9) | 71 | 207 | 129 | 103 | 47.2 % | 66.8 % |
| `kira-ops` | 37 | 14 (13) | 43 | 241 | 171 | 66 | 50.4 % | 78.5 % |
| `kira-review-window` | 6 | 9 (0) | 24 | 56 | 34 | 21 | 50.5 % | 72.7 % |
| `kira-git` | 7 | 17 (8) | 59 | 194 | 109 | 55 | 54.2 % | 77.9 % |
| `kira-data` | 46 | 25 (7) | 144 | 234 | 130 | 38 | 58.2 % | 86.0 % |
| `kira-connect` | 25 | 2 (0) | 25 | 185 | 85 | 47 | 58.4 % | 79.7 % |
| `kira-app` | 12 | 4 (4) | 0 | 13 | 0 | 0 | 100 % | 100 % |
| **Total** | **287** | **124 (59)** | **777** | **1677** | **1118** | **650** | **48.7 %** | **72.1 %** |

Web app by the same rule (455 desktop `.vue` files): 74.7 %, or 84.7 % without layout-only tags.

Reading:

- Layout primitives alone lift 48.7 to 72.1. That is renaming, not reuse. The rest needs components: at least 185 of the 650
  own-look sites must become shared calls for 80 %. Reports always give own-look count beside the share.
- Largest own-look debts: `kira-ade` 184, `kira-shell` 136, `kira-api` 103. These three are 65 % of it.
- Target: share 80 % overall, 75 % per crate, own-look sites at most 465. Anything above is taken when cheap, never forced: a one-off
  drawing (graph lane, usage bar, step line) stays in its screen.

First rough counts were off: spacing calls with an argument are 803, size calls 851, tokens 814, numeric steps 777. So half of
all spacing goes by token and half by step: two spellings of one scale.

## 2. What GPUI and its library give

| Offer | Where | Use here |
|---|---|---|
| Tailwind-like builder over `StyleRefinement` | `gpui` 0.3.0 `src/styled.rs` `Styled`; steps generated in `gpui-macros` | Base of the scale methods. Steps are rem, rem is 16 px by the vendored patch (`vendor/gpui-component/KIRA-PATCH.md`), so `gap_1p5` is 6 px as on the web |
| Reusable elements | `RenderOnce` with `IntoElement` | Form of every shared component, as today |
| Style overrides | `Refineable`, `StyledExt::refine_style` (`vendor/gpui-base/src/styled.rs`) | Not on our components: a free override is how screens drift. Variants instead |
| Sizes | `Size`, `Sizable`, `StyleSized` (`VC/sizing.rs:6,190,225`) | Declined as scale: heights are fixed in the library (input steps 20, 24, 32, 44 px). App needs 18, 22, 26 |
| Variants | `ButtonVariants` (`VC/button/button.rs:51`), `Selectable`, `Disableable` | Same idea already in `ButtonVariant`, `BadgeVariant`. Library set has no toolbar, field or approve look |
| Theme | `ActiveTheme`, `Theme` (`VC/theme/mod.rs:44,162`) | Colours, radius, font sizes. It has no spacing or height scale, so tokens stay in `kira-ui` |
| `h_flex`, `v_flex` | `vendor/gpui-base/src/styled.rs` | `row` and `column` build on them. 0 uses in screens today |

No new dependency.

## 3. Reuse search

Order: `primitives.md`, `codegraph_explore`, `scripts/dedup/families.ts`.

`primitives.md` rows read: read of `tokens.css`; colour, row height, text scale, focus ring; buttons, badges, cards, states; text
inputs and fields; builder setters; tab strip, bars and frames; keyboard list and tree; searchable side-panel tree; picker body; overlay;
widget gallery and its web twin; UI parts table; look compare. No row covers a toolbar band, icon tool button, query state, table, or
spacing scale.

`codegraph_explore` queries: `tokens.rs theme.rs style.rs setters.rs builder.rs kira-css build.rs`; `pane_header section_header toolbar empty_state
chip badge row list controls panel`; `ratchet families.ts countFamilies baseline.json`; `Sizable StyleSized ButtonVariants refine_style`;
`row_shell row_surface virtual_list ViewBar status_bar section_heading detail_section`; `toolbar_row pane_head tool_button list_failed
list_loading disconnected_panel view_bar`; `header_button run_state detail_row panel_search DialogHost`; `every_public_widget_has_a_gallery_entry
chip_box plain_bar head_bar icon_button`; `ViewToolbar SectionHeading DetailHeader QueryState PanelHeader PanelBar`; `compareTrees judge ACCEPTED
STATES reduce`.

Families: `library-tooltip`, `tooltip-body`, `library-switch`, `hidden-text`, `virtualization`, `truncate` touch views. None covers spacing,
bars, chips or states.

| Need | Existing | Verdict |
|---|---|---|
| Count of raw values, lower only | `runRatchet` (`scripts/checks/ratchet.ts`): strict on new keys, `--update` refuses a raise, prints sites | Use. No second ratchet |
| Colour literals outside `kira-ui` | `scripts/check-tokens.sh`, GPUI section | Stays. New guard covers lengths, fonts and share only |
| Repeats of one component | `families.ts` with `rs` body match, counted repo-wide | Use: one family per component, added with it |
| Token read | `kira-ui/build.rs` over `kira_css::length` | Use as is. Scale enums name its constants |
| Style helpers | `KiraStyle`, `Density`, `TextSize`, `radius_sm`, `edge` (`UI/style.rs`) | Extend: `Space`, `Height`, `Width`, `Radius` beside `TextSize` |
| Row and column | `h_flex`, `v_flex`; `column()` copies in `kira-ade/port`, `kira-connect/mcp_settings`, `privacy_tab` | Thin wrapper with a typed gap; copies go |
| Icon tool button | `tool_button` in `kira-data/src/paged.rs:346` and `kira-api/src/request/chrome.rs:123`; `icon_button` in `kira-ops/src/docker/common.rs:72`; `header_button` in `kira-core/src/view/tree_panel.rs:307` | Four copies of one. Move to `kira-ui`; the four go |
| Toolbar band | `toolbar_row` (`kira-data/src/view.rs:384`), `pane_head` (`kira-git/src/pane.rs:114`), `plain_bar` (`kira-api/src/request/chrome.rs:104`), `head_bar` (`kira-git/src/chrome.rs:112`), Docker log and config review bars; `view_bar` (`UI/panel/frames.rs:105`) has no screen caller | First three are the same 34 px band. Rework `view_bar` into the band, delete the unused shape |
| Loading, failed, empty | `list_loading`, `list_failed`, `list_empty` (`kira-ops/src/docker/panel.rs:661`), `disconnected_panel` (`kira-data/src/view.rs:323`) | Generalise into `kira-core`, over `empty_state` and `inline_state` |
| Chip | `badge`, `value_chip`, `path_chip` exist; `chip_box`, `tone_chip`, `status_chip` (`kira-api`), `pill` (`kira-git`, `kira-shell`), `chip` (`exec_value.rs`) | Extend `badge` with `data` and tone; copies go |
| Table | `sections.rs` and `keyvalue/rows.rs` (`kira-data`), `http/compare.rs:236` (`kira-api`), Docker detail, run view | No owner. `kira-grid` is a virtual data grid, `FieldTable` an editor. Add a plain `table` |
| Quiet text | `muted` in 6 files, `hint` or `note` in 5 | No owner. Add |
| Proof of unchanged look | `compareTrees`, `reduce`, `judge` (`SP`) | Extend `compare.ts` with `--before <dir>`: left side is a GPUI dump instead of web |
| Named wrapper needs `t` and `chord` | `kira-core/src/view` | Components with catalog text live there, pure ones in `kira-ui` |

## 4. Design

### 4.1 Guard

- `scripts/checks/gpuiStyle.ts` on `runRatchet`, baseline `scripts/checks/baselines/gpui-style.json`, script `lint:gpui-style`, member `gpui-style`
  in `scripts/lint-rules.ts`. It runs in stream-end `lint:rules`, `check:phase` and CI. No git hook.
- It parses Rust by masking comments, strings and `#[cfg(test)]` items, then walks call chains. No regex per line.
- Keys are `<kind>/<crate>`:

| Kind | Counts | From |
|---|---|---|
| `px` | `px(<number>)` and `rems(<number>)`, zero skipped | G |
| `const` | module constants of `f32` or `Pixels` that reach a `px(..)` or a size call | G |
| `step` | numeric style steps (`p_2`, `gap_1p5`, `w_40`); `_0`, `_full`, `_auto` allowed | G |
| `font` | `font_family("..")` | G (38 today, 31 in `kira-shell`) |
| `num` | any other typed number that reaches a style: in a length expression, bare to a setter, in a `let` or a constant a style reads | G |
| `preset` | `rounded_sm`, `border_1`, `shadow_md`, `text_xs`, font weights | G |
| `mono` | the theme font read in place of a named one | G |
| `override` | a shared component restyled on its chain; the share counts it as own look | G |
| `own` | own-look sites, in parts per thousand of own plus shared | G reports it, F1 turns it on |
| `token` | `px(lengths::..)` in a screen | F1, once the scale methods exist |

- `own` is a share, so a new screen built from components passes. A new hand-drawn one fails.
- Scope: screens, `core`, `widget`, `kira-ui`. `kira-ui` may hold numbers only in `UI/scale.rs`; the rest of it starts at today's count and falls.
- Only escape: a named value in `UI/scale.rs`. Additive, any writer may add one with its web class beside it. No comment escape.
- Failure prints each site and its token, for example `px(6.)` with `lengths::S_3`.
- Known hole: removing one value and adding another in the same crate passes. Per-file keys would break on each file split. Review covers it.
- Test `gpuiStyle.spec.ts`: one seeded break per kind, a masked string and test module that must not count.
- `compare.ts --before` lands with it, with its own row in the self-check.

### 4.2 Scales, in `UI/scale.rs`

Values come from `tokens.css` through the build script. No second list of numbers.

| Scale | Steps | Source |
|---|---|---|
| `Space` | `S1` to `S6`: 2, 4, 6, 8, 12, 16 | `--kira-s-*` |
| `Height` | `ControlSm` 18, `Control` 22, `ControlLg` 26, `Row` 28, `Bar` 34, `BoardRow` 44, `Inline` 14, `Status` 22, title and tab bar | existing height tokens |
| `Radius` | `Sm` 4, `Md` 6, `Full` | `--kira-radius*` |
| `TextSize` | exists: 10, 11, 12, 13, 20 | `--kira-t-*` |
| `IconSize` | 12, 14, 16, 24 | the web's `CodiconIcon` sizes |
| `Width` | 96, 160, 200, 224, 240, 288, 320 and what else recurs | Tailwind steps `w-24` to `w-80`: default scale, no token. Test asserts step times 4 px |

- Methods on `Styled`, next to `KiraStyle`: `pad`, `pad_x`, `pad_y`, `gap_by`, `tall`, `wide`, `min_wide`, `max_wide`, `square`, `round`. They take a scale value, never a
  number. Typed scales are chosen over the library's numeric steps, since those are cut loose from `tokens.css` and allow `p_5`.
- `row(gap)` and `column(gap)` return `Div`; `row` centres its children. `bar` and `spacer` build on them.
- Fonts: `font_data()` in place of typed names, on `DATA_FONT` (`UI/controls/tone.rs`).
- `tokens.css` does not change: phone and site read it too.

### 4.3 Rules for a component

- Plain data in, callbacks out, marks set inside. Variants are enums. No free style override. Extra layout goes on a wrapper.
- Values come from the web twin's classes. Setters by `setters!`, states from the element.
- Each has: gallery entry (`every_public_widget_has_a_gallery_entry`), web twin on the gallery page where the web has one, `primitives.md` row, and a family in
  `families.ts` where a hand-rolled copy can be matched. All in the same commit.
- A component with no caller at the end of wave 3 is deleted.

## 5. Component inventory

Web count is tags in desktop `.vue` files. Verdict: E exists, X extend, A add.

### Controls

| Web | Uses | GPUI today | Verdict and variants | Packet |
|---|---|---|---|---|
| `Button` | 405 | `action_button`, 452 uses | E | |
| `TooltipIconButton` | 235 | four copies; 48 hand-built sites in 9 crates | A `tool_button`: shortcut, pressed, tone, pending | F1 |
| `CodiconIcon` | 337 | `icon` | X `IconSize` | F1 |
| `Badge`, `ValueChip`, `BranchChip`, `PathChip`, `ColourChip` | 177 | `badge`, chips | X data font, tone, method and status look, remove button | F2 |
| `Alert` | 235 | `alert` | E | |
| `EmptyState` | 105 | `empty_state` | X `module` size: xl title, 24 px icon | F2 |
| `InlineState`, `Spinner`, `StatusDot`, `Skeleton`, `ProgressBar`, `ShortcutKbd` | 143 | same names | E | |
| `QueryState` | 27 | 17 hand-built sites in 4 crates, 14 retry buttons in 7 | A `query_state` in `kira-core`: pane, inline; loading, failed with Retry, empty | F2 |
| `ResetToDefaultButton`, `CopyIconButton`, `ShowMoreButton`, close button | 61 | each by hand; close button 29 sites in 9 crates | A `reset_button`, `copy_button`, `show_more`, `close_button`, all on `tool_button` or Link | F1 |
| `SplitButton` | few | none | A only with "Save screenshots", owner decision | |
| `ToolbarSeparator` | 24 | by hand | A `separator` | F1 |
| `TextTooltip`, `TruncatedText`, `HighlightedText` | 213 | `tooltip`, `truncated`, `mark::text` highlights | E; tooltip side above | F2 |
| `VarText`, `CodeBlock` | 35 | `SuggestField` colours, `op_log_code_block` | X `code_block` out of the log module | F2 |
| Muted, hint and note text | by class | 19 helpers in 7 crates | A `muted`, `hint`, `note(tone)` | F1 |

### Layout, bars, rows

| Web | Uses | GPUI today | Verdict and variants | Packet |
|---|---|---|---|---|
| flex row, flex column | by class | 415 gap-only sites | A `row`, `column`, `spacer` | F1 |
| `ViewToolbar`, `PanelBar`, `PopoverBar` | 62 | 14 sites in 6 crates; `view_bar` unused | X `view_bar` into `toolbar`: plain, bordered, panel, popover, colour band; start and end slots | F1 |
| `PanelHeader`, `ViewHead` | 22 | `panel` in `kira-ui` | X uppercase title, start slot; share the band | F1 |
| `DetailHeader` | 10 | by hand | A `detail_header`: icon, eyebrow, meta, actions, wrap, data | F1 |
| `SectionHeading`, `FieldLegend` | 94 | `section_heading` 4 uses, `field_legend` 19 | X uppercase by `caps`, count, collapsible, actions, flush | F1 |
| `DetailSection`, `Card`, `ApprovalBox` | 57 | `detail_section`, `card` 2 uses, `boxed`; 12 bordered boxes in 7 crates | X `card`: plain, inset, list, selected, tone | F2 |
| `KeyValueList`, `ApprovalDetailItem` | 37 | `key_value_list`, `detail_row` | X one label width scale; `detail_row` on top of it | F2 |
| `Table*` | 130 | 13 hand-built heads in 7 crates | A `table`: head, row, cell; fixed, grow and content width; hover, selected | F2 |
| list row | by class | `row_shell`, 3 uses; hover fill in 3 crates | X `row_shell` without tree parts: `list_row` with leading, title, meta, actions; leaf without twisty column | F1 |
| `StatusBarItem`, `StaleDataStrip` | 14 | `status_bar`, by hand | X item; A `strip(tone)` for stale, offline and error lines | F2 |
| `Disclosure`, `TreeTwisty`, `RelativeTime`, `RunState` | 44 | same names | E | |

### Forms

| Web | Uses | GPUI today | Verdict and variants | Packet |
|---|---|---|---|---|
| `Field`, label, description, error, set, content | 720 | `field` 79 uses, `field_legend` | X responsive orientation, muted label, changed dot (`EditField`) | F2 |
| `Input`, `Textarea`, `SearchField` | 141 | `form_input`, `form_textarea`, `search_field` | X placeholder size and inset, data font, textarea padding | F2 |
| `Checkbox`, `Switch`, radio | 99 | same | X 14 px radio | F2 |
| `NumberStepperInput` | 17 | `number_stepper` | X visible value, spin arrows | F2 |
| `SecondaryTabs`, `ToggleGroup` | 75 | `tabs`, `toggle_group` | X bordered group, icon-only toggle | F2 |
| `Select`, `Popover`, picker trigger | 37 | `form_select`, `picker_popover`, `point_popover` | X trigger look, fitted height, option marks hidden | F2 |
| `Dialog`, confirm, menus, toast | 45 | `overlay` | E; disabled opacity | F2 |

Editor, grid, graph, terminal and Markdown keep their crates. They take scales, not components.

## 6. Packets

| Wave | Packet | Content | Writer |
|---|---|---|---|
| 0 | **G** | Guard, baseline, spec, `compare.ts --before`. TypeScript only | 1 |
| 1 | **F1** | `scale.rs`, layout, buttons, bars, headers, list row, quiet text. Turns on `own` and `token` keys | 1 |
| 1 | **F2** | Chips, states, table, cards, form look items | 2 |
| 2 | **M1** | `kira-ade`, `kira-ade-task` | 1 |
| 2 | **M2** | `kira-shell`, `kira-app` | 2 |
| 2 | **M3** | `kira-api`, `kira-connect` | 3 |
| 3 | **M4** | `kira-ops`, `kira-markdown` | 1 |
| 3 | **M5** | `kira-data`, `kira-grid`, `kira-editor` | 2 |
| 3 | **M6** | `kira-git`, `kira-review`, `kira-review-window`, `kira-graph` | 3 |
| 4 | **J** | Join, all states again, floors set, docs | 1 |

- G lands alone and at once: it changes no Rust file. Join runner writes the baseline on the merged tip right before the push.
- F1 and F2 run beside functional work. Migration of a crate waits until no functional stream has it checked out.
- Wave 2 takes the three crates with 65 % of the own-look debt first.
- Wave 2 needs F1 joined. It needs F2 only for F2 components; a writer starts with bars, rows and headers.
- Each M packet, per crate: replace hand-built bars, chips, rows, states and heads; then values and steps; then local copies go. It then fixes the crate's
  open look lines. Last commit lowers the baseline.
- One screen per commit, so a regression is one revert.

Look lines each packet takes from `requests-P965.md` and the read list of `P965.md`:

| Packet | Lines |
|---|---|
| F1 | uppercase headings, tree leaf twisty column, `icon` sizes |
| F2 | input font and placeholder, bordered segmented group, `FieldTable` marks, matrix radio, tooltip side, disabled opacity, picker trigger and height, icon-only toggle, doubled select value, textarea padding, number stepper, module start size |
| M1 | all `ade-*` states, still unread; `ade-task` radius and border |
| M2 | tab pin and underline, status bar, title bar, restore dialog, module start view, approvals engine mark |
| M3 | gRPC metadata pane, variables target picker, history rows, compare dialog; privacy tab cards and labels |
| M4 | Docker log toolbar widths, operations filter height, Markdown table width |
| M5 | result pane height and chip, find input, definition table widths, "0 loaded" label, stream cells, editor colours, suggest rows, `<=` ligature if still open, diff filler |
| M6 | detail pane empty state, compare section height |

Not taken: "Save screenshots" (owner decision), comment gutter and other missing features (P966), compose row height (accepted).

### File ownership

| Files | Owner |
|---|---|
| `scripts/checks/gpuiStyle*`, its baseline, `SP/compare.ts`, `SP/selfCheck.ts` | G, then J |
| `UI/scale.rs`, `UI/layout.rs`, `UI/style.rs`, `UI/controls/{button,tool_button,quiet}.rs`, `UI/panel/**`, `UI/list/row.rs`, `UI/tree/row.rs`, `UI/icon.rs`, `UI/forms/field.rs` headings only | F1 |
| `UI/controls/{badge,surface,status,code_block}.rs`, `UI/table.rs`, `UI/forms/**` but the headings, `UI/picker/**`, `UI/overlay/**`, `UI/theme.rs`, `G/kira-core/src/view/**` but `tree_panel.rs` | F2 |
| `G/kira-core/src/view/tree_panel.rs` | F1 |
| `UI/**` and `G/kira-core/src/view/**` in waves 2 and 3 | writer of M1, then of M4; others send a line in `requests-P965.md` |
| Each screen or widget crate | its M packet |
| `tests/visual/**`, widget specs | packet that changes the state |

Shared files, additive hunks only: `UI/lib.rs`, `UI/controls/mod.rs`, gallery pages and their web twin, `primitives.md`, `families.ts`, `scripts/dedup/baseline.json`,
`SP/accepted.ts` (one section per area), `UI/scale.rs` new values, `gpui-style.json`. Baseline conflict: take the lower value, then the join runner runs
`--update`.

No ordering dependency inside a wave. F1 and F2: `query_state` calls `action_button`, not `tool_button`; F2 adopts F1 scales only after the join.
A move of the four `tool_button` copies touches callers in screens: F1 leaves the old functions, M packets delete them.

### Families

One per component, body match, `notIn` its owner, added with the component. Counts below are today's units outside `kira-ui`; the packet
writes the measured count by hand, since the baseline refuses a new key.

| Family | Match | Today |
|---|---|---|
| `gpui-tool-button` | `ButtonVariant::Toolbar` with `ButtonSize::KiraIcon` | 48 |
| `gpui-bar` | height `BAR_H` or `TABBAR_H` on a `div` | 14 |
| `gpui-quiet-text` | helper that returns a muted text `div` | 19 |
| `gpui-query-state` | `empty_state` or `inline_state` with loading text or `query-retry` | 17 |
| `gpui-table-head` | head row with `BG_CHROME` and cells | 13 |
| `gpui-card` | border, radius and padding on one `div` | 12 |

A family that gives false hits on real code is dropped, and the packet's report says so.

## 7. No unwanted visual change

For each packet:

1. GPUI dump of all look states of its areas before the first edit, on its start commit. For F1 and F2: all states and gallery pages.
2. Same dump after. `compare.ts --before <dir>` lists each changed value.
3. Each changed value is either a listed look line above or a move toward the web. Anything else is a bug. Report gives the count of each.
4. Web compare on the same states: differing values per state do not rise. `accepted.ts` gains no row without a reason.
5. Picture pair of each state read once by the writer.
6. Changed widget specs on both drivers. Own UI specs on GPUI.

- A dump run empties its side of `$KIRA_LOOK`, so all states of a side run in one call. Copy the "before" side out first.
- Dump holds marks only. An unmarked box shows through its children's boxes, not through its own background or border. Step 5 covers it.
- Known states without a GPUI dump (`git-module--git-graph`, `git-module--git-graph-detail`, `ade-review-diff--review-diff-gutter`): M6 and M1 get the dump first or say why not.
- Once P968 packet A2 has landed, its committed text dumps replace steps 1 and 2: the diff of `tests/visual/__gpui__` in the commit is the proof.

## 8. Start gate and order

| Phase | Relation |
|---|---|
| P965 Part 1 | Paused by the owner. Runs again per area with its M packet, then closes. Part 2 is Done before Part 1 is |
| P962, P963, P966 functional work | Goes on. Only the guard binds it: new values use tokens. A stream that started earlier fixes its own hits when it joins |
| P966 look differences | Only after the M packet of that crate |
| P968 packet A2 | Starts after J and after P966's look differences. A baseline made earlier would be rewritten |
| P968 packets B to E | After Part 2: the web side of the compare is gone from packet C on |
| P970 | `primitives.md` rows and families are written here. P970 reviews them |

G needs nothing. F1 and F2 need G on the chapter branch. `kira-ui` freeze is lifted for F1 and F2, then for the named owner.

## 9. Checks

| Packet | Own crates | Own tests |
|---|---|---|
| G | none | `gpuiStyle.spec.ts`, compare self-check, `lint:rules` |
| F1, F2 | `kira-ui`, `kira-core`, `kira-gallery` | `coverage.rs`, scale test, gallery specs on both drivers |
| M1 to M6 | crates of the packet | their crate tests, UI specs of their areas on GPUI, look states |
| J | workspace | all look states on both sides, benches of grid, graph, terminal and start |

Extra wave-gate items: `lint:gpui-style` and `lint:dup` after `--update`; `lint:crates` (no layer change is planned); waves 2 and 3 run the look compare for all states.

J also sets floors: `px`, `const`, `step`, `font` and `token` at 0 in screens, `own` at the measured value.
Review: one round per wave, duplication and look as own dimensions.

## 10. Risks

| Risk | Answer |
|---|---|
| Merge pain with functional streams | One crate per writer, one screen per commit, crate free of other streams before its packet |
| Share rises by renaming only | `row` and `column` are neutral, not shared. Own-look count reported beside |
| Component with twenty flags | A variant needs two callers. One-off looks stay in the screen |
| Build and disk load | `check` only while writing; one dump run per packet before, one after |
| Guard blocks a functional writer | Message names the token. New width: one line in `scale.rs` |
| Two waves of baseline conflicts | Lower value wins, runner rewrites |

## 11. For the owner

Defaults hold unless the owner says otherwise.

1. Share counts call sites of components against hand-styled elements, layout rows and columns left out. Default: 80 % by this rule. The Vue app has 84.7 %.
2. Appearance font size appears to do nothing on GPUI: only its settings page reads `appearance.font_size`, and text sizes are compile-time constants. The web applies it live. `TextSize` becomes
   the one place to change. Default: fix it as functional work in P966, after F1.
