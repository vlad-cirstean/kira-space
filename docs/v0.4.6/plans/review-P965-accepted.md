# P965: review of the accepted look differences

Base `ff56fc2fad`. File reviewed: `apps/kira-space-gpui/specs/look/accepted.ts`, 29 rows. Method: own
GPUI look run at the base against the web dumps, every hit of every row listed per state, then the
pictures of both sides stacked and read by eye.

At the base: 128 states, 16,914 values differ, 2,341 accepted, 0 dead rows.

Rows are numbered in file order from 1. "Hits" counts all states.

## Rows that go: they hide a real difference

| Row | Hits | Why it goes |
| --- | --- | --- |
| 3 `editor-list(-row)` size and text | 12 | Completion rows are 8px taller, menu 316px narrower, kind icons missing. All visible. |
| 14 `proof-markdown` text places and weight | 23 | Prose stands 4px too far left and up: pane padding is 8px, web 12px. Tables fill the pane with a filled head, web draws a content-wide table without fill. |
| 19 `console-result-(cell\|gutter-cell)` borders | 1267 | Reason is false. GPUI marks carry borders and they differ: web rules four sides of every cell in `#4a4a52`, GPUI two sides, and the gutter in the dimmer `#323237`. |
| 20 `console-result-row` place and width | 53 | Place: compare pairs recycled rows by DOM order, so row 3 is held against row 40. Pair by `data-row`. Width: GPUI row runs past its last column to the pane edge. |
| 21 `editor*` in the proof window | 92 | From statement line 2 on, keywords and numbers have other colours than web, JSON keys too; editor box is 7px short. |
| 22 `proof-diagram` | 118 | Labels are stated in one stack at the top left, so a wrong picture cannot show. Drawn picture stands 4px left and 2px up. |
| 26 `docker-(group\|row...)` height | 11 | Compose group row is 16px too tall. Visible. |
| 29 `op-row`, `op-detail` width | 6 | Web keeps 12px for the scrollbar. GPUI rows run under it and the thumb covers the copy icons. |

## Rows that are narrowed

| Row | Hits | What it let through, and the new bound |
| --- | --- | --- |
| 7, 10, 11, 18 unnamed hooks | 211 | Kind is right (`present` no on web, yes in GPUI) but generic names (`badge`, `card`, `status-dot`, `input-group-addon`, `script-row-name`) held in every state. Each is bound to the states it was checked in. `script-row-name` stood in two rows. |
| 9, 12 shortcut glyphs | 12 | Any text and any width passed. Now the exact pair of chords. |
| 13 unseen prose copy colour | 7 | Kept for the unseen colour alone. |
| 15, 16 diagram bars and slices | 18 | 1px stubs. Real boxes come from the SVG, the rows go if they then match. |
| 17 `docker-row-(name\|image)` width | 8 | Any width. Now only a wider GPUI cell. |
| 23 proof title parts | 114 | Hid the missing "Save screenshots" button and folder buttons 4px out of place. Now y, height and text centre within the bar inset, no `text`, no `x`. |
| 24 `proof-step-description` | 20 | Unbounded. Now within the row padding. |
| 25 `docker-show-stopped` | 18 | Unbounded, and hid a box 2px left and 4px high. |
| 27 `op-detail-line` | 2 | Any line. Now the line with the stderr box. |
| 28 `op-connection-cell` | 27 | Unbounded. Now within the chip padding. |

## Rows that stay as they are

1 Monaco layers, 2 line numbers, 4 grid header hooks, 5 `definition-data`, 6 `virtual-list`, 8
`grid-canvas`. Each speaks of `present` only, of element trees that cannot be alike, and draws nothing.

## Outcome

Of the 29 rows: 6 kept, 15 narrowed, 8 removed. In place of the removed 20, 21 and 22 stand exact
rows for what is truly structural; 3, 14, 19, 26 and 29 have no successor. Narrowing splits rows by
state, value or bound, so the file now holds 41 smaller ones.

Same web dumps, own GPUI run: accepted values 2,341 to 855, differing values 16,914 to 16,986, 0
dead rows. Fixes took about as many real differences away as the narrower rows brought to light.

Fixed in GPUI, pictures read:

- `kira-grid`: result grids rule all four sides of every cell and gutter cell in the grid line
  colour; header 1px taller with its rules; rows end at their last column; NULL
  italic. Staged, masked, deleted and inserted rows follow the web's CSS; no look state shows them,
  so no picture was read.
- `kira-markdown`: proof prose at the web's 12px padding and line height; tables as wide as their
  words, without fill, at 12px; diagram labels, bars and slices stated where the picture has them.

Fixed in the comparison: rows pair by `data-row`, not by order; a border the scroller cuts away and
the part of a text box past its words no longer count on either side.

## Limits that remain

- Diagram slices are not measured: the mark is one point. Diagram labels and proof prose have a
  position but no compared colour. Pictures only.
- Text selection in a proof no longer runs across a table, since each table is its own text view.
- GPUI prose has no 65ch cap; tables outside proofs still fill their pane (vendored `render_table`).
- Second proof table column stands 1.5px right of the web's (web shares the rule between cells).
- One finding left on a gutter cell cut to its last pixels at the bottom edge: its fill is not
  recorded.
- Fails before these fixes too, seen while running the specs: `cell-editor.spec.ts` "the dock opens
  at the stored height" (341, expects 340); `console-large-result.spec.ts` frame gaps over 500 ms on
  a loaded machine.

## Rows wt-2 adds after this base

Read in its branch at `a8064d7534`, not edited. To settle when the streams join:

- Drop, the reason is not a limit: compose group icons ("one `uniform_list`" row height) and
  `op-copy|icon|op-detail-line` (scrollbar 12px; the thumb covers the icons).
- Drop, `data-row` pairing makes them dead or wrong: `console-result-gutter-cell` background and
  `console-result-cell` visible x, w.
- Too broad, no bound: `grid-(canvas|host|focus|null)`, `editor-(native-input|lines?|host)`,
  `proof-markdown` text, `script-list|(root)` height, `op-detail-error`, `path-chip` and `runs-empty`
  text right. The editor one hides the statement box height again. Give each a value or a bound.
- `icon`, `(root)` rows keyed on a pixel position hold for any icon at that place. Name the parent.
- `kira-markdown/src/view.rs` table padding and width: same fix on both sides, take this branch's.

## Open items, not mine to edit

wt-2 (kira-ops, kira-data, operations):

- Docker group rows: 28px on web, 44px in GPUI. One `uniform_list` height is no limit: a list of
  varying row heights draws it.
- Operations rows and details: keep 12px at the right for the scrollbar.
- Docker "Show stopped" box: 2px left, 4px high against web.
- Proof title: "Save screenshots" button missing, folder buttons 4px off, date with a plain space
  where web has a narrow no-break space.
- Proof statement box (`proof/step.rs`, query line height): 7px short.

kira-editor (off limits):

- SQL highlight colours change from the second line of a statement; JSON key colour `#93c6e8`, web
  `#9cdcfe`.
- Completion menu: row height, width, kind icons (already in `requests-P965.md`).

## Joined with wt-2

Both wt-2 sections above are done. 132 states, 15,863 values differ, 1,161 accepted, 0 dead rows.
The gpui-base table width patch is gone: the split text views replace it.

- Compose group rows are one line (`virtual_list` `row_heights`); overflowing operations rows keep
  12px for the scrollbar; "Show stopped" sits at the web's 6px; task bar actions have its 4px gap.
- Accepted rows can name the paired parent (`under`).
- Still open here: the "Save screenshots" button (blocked, see `requests-P965.md`); tables outside
  proofs still fill their pane.
