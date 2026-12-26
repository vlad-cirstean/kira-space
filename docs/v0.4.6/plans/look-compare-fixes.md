# Look compare: what to fix

Rule: "mostly like the old app", judged by eye. A clear difference, about 4px or more, gets fixed. The rest is
accepted. Input: `specs/look/compare.ts --pictures` at 4610b96673, web over GPUI, gallery states excluded.
195 states, 14,110 unaccepted values, 1,483 accepted, 1 dead accepted row.

## Fix

| # | screen | difference |
|---|---|---|
| 1 | ADE task Main tab (every ADE state) | session row: larger bolder text, no indent; sections below sit 6 to 10px high |
| 2 | ADE task Main tab | estimate clear and "Spans" 10 to 18px right; step value 4px above its label |
| 3 | ADE sessions menu | 13px wider and shifted left; rows lack indent and the action column; time at the edge |
| 4 | ADE archived find | popover 15px off; first item lacks the highlight |
| 5 | ADE history column | rows lack the 12px indent |
| 6 | ADE archived task | badge to title gap 9px short |
| 7 | ADE agent settings | editor far shorter; environment rows 8px looser |
| 8 | ADE repos page | fact label column 29px wide, rows 1.5px tall |
| 9 | ADE review, orchestrator idle | text to Start gap 6px short |
| 10 | data view toolbars | row count text brighter and larger than the web's |
| 11 | data grid, staged rows | pending count and apply buttons sit left, web right-aligns them |
| 12 | S3 object view | download button missing |
| 13 | document editor | Save and Cancel in the mono face |
| 14 | console explain | "Raw" and its icon 15px right |
| 15 | git sidebar | Repositories and Review segments 10px wider each |
| 16 | git refs popover | filter full width (web 225px), tab icons up to 28px off, rows 5px high |
| 17 | git diff toolbar | previous and next arrows up to 25px closer to the edge |
| 18 | git repository settings | number input 32px wider |
| 19 | capture, change request | hint larger than the web's |
| 20 | settings, prompts | list 5px wide, detail column 13px left |
| 21 | settings, shared config | table columns up to 58px off; button gaps 5 to 6px short |
| 22 | DataGrip import | rows padded 6px less |
| 23 | docker terminal | session tab 17px wider |
| 24 | agent usage tip | no rule under the title |

## Accepted by eye

- Shortcut glyphs: GPUI prints `Ctrl+Enter` and `Delete` where the web prints mac glyphs; buttons and menus widen.
- Countdowns: the web picture masks them.
- Web number inputs draw spinners.
- Editor library: overview ruler, highlight shade, markdown heading colour, split position (15px), hidden-lines row text.
- Data grid headers show `product_id` whole; the web cuts it.
- Terminal cursor: the web terminal is a canvas.
- Scroll positions the drivers set differently: plan list, exec rules, sessions menu, docker section strip.
- Web scrollbars take 12px of a scrolling list; GPUI's overlay it. The repos page header band reads 12px longer for this.
- Text wraps at another word by a few pixels (measure differs).
- Focus highlight on a disclosure row in two dialogs.
- Proof, operations, approvals, automations, browse, console, docker lists, git graph and dialogs, settings panes not
  named above, start screens, variables: 1 to 3px only.

## Not looked at for polish

Data masking review and table list UI, both being dropped. Gallery states: fixture difference
(`look-compare-triage.md`).

## Result

All 24 rows fixed. Parts of rows 5, 7, 8, 12, 14, 18, 20 and 23 that stay under 4px are accepted.

Seen by eye after that, fixed too:

- ADE task Activity tab: the add button sat 8px left of the web's (text button size on an icon button).
- Create worktree dialog: the gap under "Start from" was 5px more than the web's (gap under a legend; body gap
  is now the web's 12px).
- Settings prompts: a sentence wrapped one word earlier (second frame around the editor, wider right padding in
  every code editor, see `vendor/gpui-component/KIRA-PATCH.md`).
