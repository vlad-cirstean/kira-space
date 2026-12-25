# P965 Part 2: Closing the share gap to 80 %

Ask: about 80 % of GPUI styling comes from shared components and tokens. Extends `P965-part2.md`; its rules hold but where section 6 says so.

Read at `87ef223a46` (chapter tip) and `f2a3fd7e6b` (`stream/p965p2-share75`, not landed, 7 commits). All figures count from the
second, since these packets start after it lands. Site groups come from a scratch run of the counter's own parser.
Gains are estimates: call chains sorted by script, group E read by hand. No code was built.

## 0. Goal changed (owner, 2026-12-25)

The 80 % figure and the 75 % floor are dropped. Goals: look share at least 90 %; no hand-typed sizes or colours in any screen;
every list, dialog and form screen built from shared blocks with shared behaviour. Of sections 3 and 8, step A (renaming to
`row`/`column`) is no goal of its own. Screen packets wait for the study of repeated screen patterns.

## 1. Verdict

- **80 % is reachable, with no room to spare: 78 to 82 % expected.** 82 if every site found converts, 78 if 30 % of the component work turns out one-off.
- **About 9 of the 17 to 20 points are no reuse.** They come from writing `div().flex()` as `row` or `column`, which the counter leaves out. Section 1 of
  `P965-part2.md` chose that rule and called it renaming. It buys one spelling and token gaps. Report it as that.
- With `row` and `column` counted as layout, share is 54 % today and 60 to 63 % after this plan. No honest work brings that to 80 %: a screen needs its own
  arrangement.
- On look alone (colour, font, border, fill), share is **83.5 % now**, and 91 to 94 % after. For "styling comes from shared parts" this is the better figure.
- Tokens are near done outside one crate. `kira-ade` holds 93 of 122 raw `px` in screens, all 260 numeric steps, 38 of 48 other typed numbers.
- 75 % per crate does not hold everywhere. `kira-data` ends at 72 to 74 %, `kira-ade` at 71 to 79 %, `kira-api` at 74 to 81 %. `kira-app` has 8 sites, no meaning.

Advice for the owner: keep 80 % overall as goal, drop the 75 % floor for `kira-data` and `kira-app`, and gate on own-look count (456 now, at most 250 after).
If the total stops at 78 %, stop there. The last points would come from wrapping one-off drawings in `kira-ui`, which is the counter gamed.

## 2. What remains

| Crate | Shared | Layout only | Own look | Share | Look share | Expected |
|---|---|---|---|---|---|---|
| `kira-ade` | 340 | 305 | 202 | 40.1 % | 62.7 % | 71 to 79 % |
| `kira-api` | 249 | 163 | 101 | 48.5 % | 71.1 % | 74 to 81 % |
| `kira-connect` | 245 | 123 | 43 | 59.6 % | 85.1 % | 83 to 86 % |
| `kira-data` | 296 | 106 | 33 | 68.0 % | 90.0 % | 72 to 74 % |
| `kira-shell` | 425 | 106 | 32 | 75.5 % | 93.0 % | 84 to 85 % |
| `kira-git` | 291 | 76 | 18 | 75.6 % | 94.2 % | 85 to 87 % |
| `kira-review-window` | 81 | 21 | 3 | 77.1 % | 96.4 % | 81 to 82 % |
| `kira-ops` | 378 | 87 | 24 | 77.3 % | 94.0 % | 81 to 82 % |
| `kira-app` | 6 | 2 | 0 | 75.0 % | 100 % | same |
| **Total** | **2311** | **989** | **456** | **61.5 %** | **83.5 %** | **78 to 82 %** |

Chapter tip alone: 2282, 999, 484, so 60.6 %. `kira-ade` never had its M1 migration: it holds 34 % of all hand-styled sites, 44 % of own look.

Layout-only, 989 sites:

| Shape | Sites | Where | Way out |
|---|---|---|---|
| Flex row or column | 451 | `ade` 200, `api` 81, `connect` 81, `shell` 59 | `row`, `column` |
| Box around one child (fill, fixed width, padding) | 326 | all; `data` 72, `ops` 65, `ade` 61 | 59 hold a shared component and go by `fit`; most others hold an entity or a marked view and stay |
| Box around one text | 86 | `ade` 22, `git` 14, `api` 13 | 49 truncate: `clipped`; the rest stay |
| Childless box | 56 | `git` 13, `api` 12, `ade` 10 | 30 are `spacer`; graph tracks and grid gaps stay |
| Scroll box, layer, canvas, block of many | 70 | all | Stay |

Own look, 456 sites:

| Shape | Sites | Where | Way out |
|---|---|---|---|
| Text with colour, size or font only | 215 | `ade` 122, `api` 55, `connect` 16 | 200 are words `quiet.rs` already has; 15 set line height, italic or clamp |
| Row or column that sets ink or font for its children | 56 | `ade` 14, `shell` 10 | `glyph_line` 8; rest stay |
| Fill or border | 52 | `ade` 20, `data` 9 | `pane_root`, `ruled_row`, `card` |
| Pressed by hand | 41 | `ade` 19, `api` 6 | `list_row`, Link button |
| Box with ink or font around a view | 33 | `api` 10, `ade` 7 | `data_of`, `hint_of` 9 |
| Dot, bar, line | 30 | `ade` 14, `api` 6 | `colour_dot`, `drag_ghost`, `drop_line`, `ruled_row` |
| Coloured icon | 28 | `api` 9, `ade` 6 | `icon(..).ink(..)`, exists |
| Custom drawing | 1 | `shell` | Stays |

## 3. Steps and gain

Running totals over all screens, if every site converts. The low end of section 1 takes 70 % of steps B to E.

| Step | Work | Shared | Layout | Own | Share | Points | Look share |
|---|---|---|---|---|---|---|---|
| Start | stream `share75` landed | 2311 | 989 | 456 | 61.5 | | 83.5 |
| 0 | Close counter hole (section 5) | 2311 | 1013 | 456 | 61.1 | -0.4 | 83.5 |
| A | 451 flex boxes to `row`/`column`, 30 spacers. Renaming | 2311 | 546 | 456 | 69.8 | +8.6 | 83.5 |
| B | 200 texts to `quiet.rs` words, 28 icons to `ink`. No new component | 2501 | 546 | 238 | 76.1 | +6.4 | 91.3 |
| C | 49 truncated texts to `clipped` | 2550 | 497 | 238 | 77.6 | +1.5 | 91.5 |
| D | 59 wrappers gone by `fit` | 2550 | 438 | 238 | 79.1 | +1.4 | 91.5 |
| E | 80 sites on the components of section 4 | 2608 | 427 | 158 | 81.7 | +2.6 | 94.3 |

B is the best step: real reuse, components exist, low risk. A must come with it, or 80 % is out of reach. E gives least share but most consistency.
`list_row` takes in texts that count as shared today, so 11 rows add fewer than 11 shared sites. The table allows for that.

## 4. Components

Reuse search: `primitives.md` rows of spacing scales, bars, ruled block, quiet text, list row, controls, inputs, table, overlay, drag edge; families `gpui-quiet-text`,
`gpui-card`, `gpui-bar`, `gpui-tool-button`, `gpui-table-head`, `gpui-query-state`; `codegraph_explore` on "kira-ui shared components panel row column grow
surface card list_row", "truncated text one_line pressable hover_actions list_row tool_button inked data_line ruled", "FormInput SearchField NumberStepper EmptyState
Alert fill width colour_dot drop_slot drag". Its index lagged behind `wt-1` for three files; those were read directly.

Use as is, no change: `muted`, `muted_sm`, `hint`, `note`, `toned` (`Tone::Muted` is the subtle colour), `inked`, `data_text`, `data_of`, `hint_of`, `icon().ink()`,
`tipped`, `status_dot`, `card`, `alert`, `table_head`, `ButtonVariant::Link`.

| Need | Existing | Verdict | Sites |
|---|---|---|---|
| One line of text cut with an ellipsis | `KiraStyle::truncated` is a setter; `one_line` only joins lines | Add `clipped(text)` in `controls/quiet.rs`, web twin `TruncatedText`. Family `gpui-clipped-text` on `div()` + `truncate` + one `text(..)` | 49: `ade` 14, `git` 13, `api` 4, `connect` 6, `ops` 6, `shell` 3, `data` 2, `review-window` 1 |
| Input, stepper, search, select, alert or empty state that fills or has a scale width | `fill` on `EmptyState` and `FormTextarea` only | Widen: typed `fit(Fit::Grow)` or `fit(Fit::Wide(Width))` in `setters.rs`. No free style | 59: `api` 15, `ade` 12, `connect` 10, `ops` 10, `git` 5, `shell` 4, `data` 3 |
| Root of a view: full-size column on a ground colour, key context | none in `kira-ui`; `workbench_frame` and `settings_frame` are whole layouts | Add `pane_root(Ground)` in `layout.rs`, ground base, chrome or elevated | 17 in 6 crates |
| Row with a hairline side | `ruled` is a column only | Widen: `ruled_row(side, gap, fill)` over one body with `ruled` | 13: `api` 6, `data` 6, `connect` 1 |
| Pressed row by hand | `list_row` has leading, meta, actions, note | Widen: ink of the title, free row height from the `Height` scale | 11: `ade` 5, `api` 3, `git` 2, `connect` 1 |
| Icon and words in one colour | none; `inline_state` has states and padding, `toned_icon` no words | Add `glyph_line(icon, words, colour)` in `quiet.rs` | 8 in 4 crates |
| Dragged row's label, line at the drop place | `DragPreview` (`list/virtual_list.rs`), `Ghost` (`panel/tab_strip.rs`), each private | Split out `drag_ghost` and `drop_line` in `list/edge.rs`; the two private copies call it where their look matches | 4: `connect` 2, `api` 1, `ade` 1 |
| 8 px dot in a hue | `colour_dot(size, fill)` | Use; add ring and letter if two callers need them | 7 in `ade` |
| Box, error strip | `card(CardVariant::Inset)`, `alert` | Use | 7: `ade` 5, `data` 2 |
| Link in text | `ButtonVariant::Link` | Use | 4: `ade` 3, `git` 1 |

Not proposed: a coloured row, a padded box, a fill box as component. Each only renames a `div` and its style call.

## 5. Counter

- Hole: `row(Space::S0)` or `column(Space::S0)` around one child is a plain box but counts as nothing. 24 today: `data` 14, `shell` 10. Count it as layout.
  Without this, step D can be faked in an hour.
- Print the neutral `row` and `column` count (560 today) and the share with them as layout. Then renaming shows.
- Copy of a `kira-ui` word under a local name (`muted` in `activity.rs:293` and `port.rs:971`, `data_line`, `error_line`) hides its callers. `gpui-quiet-text` finds the muted
  ones; extend its colours to error and warn.
- `own` in `gpui-style.json` stays the ratchet that binds. Do not ratchet the share itself.

Held in S1, to add in the packet that removes the last copy. Each finds copies only a screen packet may edit, and a
new hit would raise `scripts/dedup/baseline.json`:

- `gpui-quiet-text` colours `ERROR` and `WARN`: `kira-ade/src/port.rs` `error_line`, `kira-connect/src/file_form.rs`
  `failure`, `kira-core/src/restore/dialog.rs` `failure`. Change `colours::FG_(?:MUTED|SUBTLE)` in the family's body
  pattern to `colours::(?:FG_MUTED|FG_SUBTLE|ERROR|WARN)`.
- New family `gpui-clipped-text`: `kira-ade/src/plan/drag.rs` `Dragged::render`, `kira-ade/src/plan/row.rs` `name_line`,
  `kira-git/src/review.rs` `branch_name`. Body pattern: the `gpui-quiet-text` one, with its colour lookahead replaced by
  `(?=[^;]*\.truncate(?:d\(Truncate::End\)|\(\)))`; `lib` `(?<!fn )\bclipped\(`. Add it to the Quiet text row of
  `primitives.md`.

## 6. Change to a standing rule

`P965-part2.md` 4.3 says extra layout goes on a wrapper. The counter counts each such wrapper, the web twin has none (`<Input class="flex-1">`). New rule: width and growth of a
component by `fit`, everything else on a wrapper. `Fit` takes scale values only.

## 7. Widget crates

Not in the 80 %. The counter leaves them out, and they draw their own surface. Same parser, for the record:

| Crate | Shared | Layout | Own look | Note |
|---|---|---|---|---|
| `kira-grid` | 8 | 14 | 14 | Cells and heads per frame. A component per cell costs draw time |
| `kira-editor` | 6 | 23 | 6 | Gutter, zones, text. Own metrics |
| `kira-terminal` | 2 | 7 | 4 | Cell painter |
| `kira-graph` | 0 | 4 | 0 | Paths on canvas |
| `kira-markdown` | 5 | 11 | 5 | Prose blocks are its component set |
| `kira-review` | 49 | 15 | 11 | Built from views: fits steps A to C, 65 % today |
| `kira-core` views | 73 | 44 | 25 | Shared owner; its own look is where look belongs |

Target for the first five: tokens, not components. Raw values left: `kira-terminal` 8 `px`, 5 steps, 2 presets; the others 0. Packet S2 takes that and `kira-review`.

## 8. Packets

`G` = `apps/kira-space-gpui/crates`. Files are disjoint between packets of one wave.

| Wave | Packet | Files | Content | Points |
|---|---|---|---|---|
| 0 | **S0** | none new | Land `stream/p965p2-share75` | +0.9 |
| 1 | **S1** | `G/kira-ui/**`, `G/kira-gallery/**`, `scripts/checks/gpuiShare.ts`, `gpuiStyle.spec.ts`, `scripts/dedup/families.ts`, `primitives.md` | Section 4 components, section 5 counter | -0.4 |
| 1 | **S2** | `G/kira-review/**`, `G/kira-terminal/**` | Steps A to B in `kira-review`; terminal raw values | 0, not in total |
| 2 | **S3** | `G/kira-ade/src/plan/**`, `plan.rs` | Steps A to E and raw values, steps, typed fonts | S3 and S4: +8 |
| 2 | **S4** | rest of `G/kira-ade/src` | Same | |
| 2 | **S5** | `G/kira-api/**` | Steps A to E | +4 |
| 3 | **S6** | `G/kira-connect/**`, `G/kira-shell/**` | Steps A to E | +4 |
| 3 | **S7** | `G/kira-git/**`, `G/kira-review-window/**`, `G/kira-data/**`, `G/kira-ops/**` | Steps A to E; `data` and `ops` have little step A | +3 |

- Points: total share when only that packet converts, in full. They do not add up exactly.
- S1 may start before S0 lands only if it leaves `list/row.rs`, `scale.rs`, `controls/badge.rs` and `controls/surface.rs` for after: `share75` edits them.
- S3 and S4 share the crate, not a file. `activity.rs::muted` and `entry_card` are used across it: S4 owns both and leaves them until S3 has landed.
- S5 and S6 wait for `fix/p965-eyecheck-medium`, S6 also for shell eye-check work: they edit `kira-api`, `kira-ui`, `kira-shell` now.
- One order inside a crate: B, then A, C, D, E. B alone is safe to stop after.
- A wave 2 or 3 writer needing a `kira-ui` change sends a line in `requests-P965.md`. No local stand-in.
- Shared by all, additive: `gpui-style.json`, `scripts/dedup/baseline.json`. Lower value wins, join runs `--update`.
- Review the crate commits for step A by picture only, for step E by picture and keys: hand-pressed rows gain focus and Enter.

Risks:

| Risk | Answer |
|---|---|
| `row` centres children, `div().flex()` stretches them | Keep `items_stretch` or `items_start` where the old box had no `items_center`. 144 of the 451 have neither that nor `flex_col` |
| `clipped` sets `min_w_0`, `truncate()` does not | Picture check of narrow panels |
| `ink` on an icon moves the colour from wrapper to icon mark | Dumps change the mark, not the look; compare against the web side |
| Drag, resize and focus keys lost on a converted row | Own specs of the crate, on GPUI |

Checks per packet and proof of unchanged look: `P965-part2.md` sections 7 and 9.

## 9. For the owner

1. Which figure is the goal: 80 % by today's rule (reachable, thin), or look share (83.5 % now, 91 % or more after)? Default: today's rule, with look share beside it.
2. Per-crate floor of 75 %: drop for `kira-data` and `kira-app`? Default: yes.
