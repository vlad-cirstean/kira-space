# P965 review: packet L0 (look harness)

Commits `0552aa8868`, `e83c78b26c`, `e2831e95cd`, `082cd04e5b`, `3a530d30a5`, `b9bcde410d`, `dc5cfb00b8`, `8cf17d88e5` of the range
`75396fb01b..8cf17d88e5`; the P962 commits between them are not covered. Tip read `a055f2b4f2`. All findings state: open.

Counts: critical 0, important 14, minor 10.

Verdict: do not start area packets on this compare. It passes real differences (L-2 to L-8, L-11 to L-13), and most of its
report today is its own noise (L-1, L-9, L-10).

Method: diff and source read against plan and SPEC row. Nothing built, no test run. Two kinds of evidence beside the source:

- "Dumps": the writer's last run in `/home/user/wt-1/node_modules/.cache/kira-look` (97 web states, 72 GPUI, 20,687 values
  differ), read only.
- "Seeded": small hand-made trees through `reduce` and `compareTrees`, from a scratch script.

A finding with neither mark is derived from source only.

Short paths: `SL` = `apps/kira-space-gpui/specs/look`, `UT` = `packages/workbench/src/testing/ui`,
`G` = `apps/kira-space-gpui/crates`.

Reuse: `primitives.md`, `families.ts` and `codegraph_explore` (`look lookTree ... dump`; `parse css colour ... installCaptureFonts`). No
parallel compare exists; the old grid and console scripts are gone. One small overlap: L-24.

## Important

- **L-1** `SL/pairs.ts:41-67`. A wrapper only one side has destroys the pair below it. `open` treats every id missing among the other
  side's direct children as lone, also when it sits one level deeper there. Web `p > row`, GPUI `p > wrap > row`: `row` is opened on
  web while `wrap` is opened on GPUI; next pass opens GPUI's `row` too. Seeded: 3 findings (`row` yes/no, `wrap` no/yes, `row` no/yes),
  and the different backgrounds of the two `row` are never compared. Dumps: 3,574 of 5,903 `present` findings name an id that is
  reported missing on both sides of the same state (`console-result-cell` 189 each way, `tree-row` 89, `tree-label` 89). Boxes and
  colours of those nodes are unmeasured, and accepting the `present` rows would hide that for good. Fix: look for an id in the other
  side's whole subtree before calling it lone; open only the wrapper above it.
- **L-2** `UT/lookTree.ts:274-281` with `SL/tree.ts:97`. Missing background of the region itself is never found. `base` search starts at the
  region, so an opaque region is its own base, and `own === under` turns its web background into `null`. A GPUI region that paints
  nothing is `null` too. Seeded: `#202020` against none gives no finding. Dumps: 11 of 72 states have a web region background and none
  on GPUI; in 10 of them it equals `base`, so nothing is reported. Fix: start `base` at the parent, and keep the painted
  colour beside the blended one. GPUI's own colour behind the region is also not known: the web's is used for both.
- **L-3** `UT/lookTree.ts:248-259`, `SL/tree.ts:81-98`. Text in input fields is not compared. The web walk reads text nodes only, never
  `value` or `placeholder` of `input` and `textarea`. GPUI records them on the mark (`value`, `placeholder`), without font, colour or
  place, and `reduce` drops them. Dumps: new state `data-grid-filtered` exists to show a typed filter; its `filter-where-input` has no text in
  either tree. Its picture shows web in mono with a visible `WHERE` before the text, GPUI in the UI font without it. Every form,
  dialog, URL bar and filter has this hole. Fix: web emits the shown string of an input with font, colour and content box; the GPUI
  field records a `TextNode` for what it draws.
- **L-4** `SL/pairs.ts:69-83`. Leftover texts pair by order with anything. Lone nodes hand their texts up (L-1), so the root pools
  strings of unrelated places. Dumps, `data-grid-filtered`: web `WHERE` pairs with GPUI `table`, web `<=` with GPUI's `PK` badge. One missing
  text becomes 5 to 7 false values, and a truly missing string is not named as missing. Fix: pair leftovers only inside one paired mark
  whose own texts they are, and near each other; else report `text` missing.
- **L-5** `SL/accepted.ts:4-20`, `SL/report.ts:6-11`. Accepted rows do not state the GPUI value, a bound or the exact web value, so they hide
  later faults. The one row present accepts any GPUI colour when the web's sorted colour list contains `#778899` or `#ff1bff`. For an
  editor line that covers all its other tokens as well. Dumps: its single match is the false pair of L-4 (`<=` against `PK`, GPUI
  `#d5b449`), so the row is alive only by accident. The plan asks for "one accepted rule with a measured bound" for text width; the type
  cannot hold one. Fix: add `gpui` and `within`, require `testid` or `text`, compare colour lists per colour.
- **L-6** `UT/lookTree.ts:209`, `SL/pairs.ts:102-115`. A wrong icon passes. Both sides record `data-icon`; no code compares it. Seeded: `add`
  against `trash` gives no finding. Lucide icons carry no name on web at all. The plan leaves icon shape to the eye, but the
  name is already in both dumps. Fix: compare it, with a name map where the sets differ.
- **L-7** `UT/lookTree.ts:129-147`. `text-transform` is ignored: the DOM string is compared, not the shown one. Dumps and picture: web shows
  `CONNECTIONS`, GPUI shows `Connections`; both dumps say `Connections`, and no `text string` finding exists. `PanelHeader.vue`, `SectionHeading.vue`,
  `FieldLegend.vue`, `DropdownMenuLabel.vue` and `CardTitle.vue` match a search for the class. A GPUI view that draws upper case correctly
  would be reported as wrong. Fix: apply the computed transform in `joined`.
- **L-8** `SL/tree.ts:89`, `SL/pairs.ts:119-143`. Clipping is recorded on both sides and used only as "nothing left". A node or text cut to
  a sliver on one side is equal. Seeded: clip height 20 against 3 gives no finding. This is the usual fault of a wrong fixed height or
  `overflow_hidden`. Fix: compare the visible box, relative to the paired parent, when either side is cut.
- **L-9** `UT/look.ts:44-56`. Web dump can be taken before a fade-in starts. Two equal reads 100 ms apart count as rest, and animations are
  not disabled, while the picture beside it is taken with `animations: 'disabled'`. Dumps: `colour-band--ade-branch-tip` has root opacity 0,
  background `#21212501` and text `#d4d4d801`, so the whole tooltip is compared as invisible. The loop also ends silently after 2 s
  without rest. Fix: finish or disable animations before the walk (`document.getAnimations()`), and mark or fail an unsettled dump.
- **L-10** `G/kira-testhost/src/tree.rs:124-190`. Rounded fills are reported as borders. Dumps: 476 of 2,618 GPUI border sides are wider than
  4 px, for example `ade-branch-repo` with a `bottom` border of 16.6 px, the colour of its fill, and no radius where web has 4. That makes
  133 false `border bottom width` findings, a matching colour finding each, and many of the 1,012 `radius` findings (188 on
  `ade-branch-repo` alone). The closing rule for a fill drawn as borders covers boxes up to 4 px wide only and needs `fill` unset. Radius
  is thus unusable for small chips, and a real wrong radius cannot be told from this. Fix: recognise the band form at any width, before
  sides are recorded, and take the radius from it.
- **L-11** `SL/compare.ts:38-73`, `UT/look.ts:63-72`. Old dumps count as current. Nothing clears the directory, and a dump carries no run,
  commit or time. A GPUI spec that now fails before `look` leaves its earlier dump, which still compares, maybe green. The same holds
  for pictures. A state missing on both sides is not noticed either, since the state list is made from the files. Fix: stamp each
  run, refuse mixed stamps or remove a state's files at test start, and check against the states the specs name.
- **L-12** `SL/pairs.ts:105-109`. Border width has the 1 px tolerance, so a 1 px border equals a 2 px one. Seeded: no finding. Same for a 1 px
  against a 2 px separator (`h`). These are visible weights in a UI made of hairlines. Fix: tolerance below 0.5 for border widths, and for
  boxes at most 4 px thick.
- **L-13** `UT/lookTree.ts:248-259`, `SL/report.ts:55-58`. What an element without a test id paints is dropped, and the report does not say how much was
  measured. A web `div` with a background, border or radius and no id leaves no trace, and alpha colours inside it blend over the wrong
  colour. Not recorded on either side: `box-shadow` (Tailwind `ring` included), `outline`, gradients, `::before` and `::after`. Marks that
  `genericMarks` looks through (`text-mark`, `truncated-text`, `filter-label`) lose their own background as well. The report counts states and
  differences only, so a state with two paired nodes looks as good as one with 500. The plan asks for "states, values, fixed, accepted".
  Fix: list painted web elements without an id per state, and print paired nodes and compared values per state.
- **L-14** SPEC row P965, plan "Screenshot read by eye". Only part of the owner's requirement is served.
  - Served: board and task panel (`ade-plan-board`, `task-tint-plan`), data grid with filter (new state), API request
    editor at rest, review window (`task-tint-review`, `review-uncommitted-only`). Pictures show the whole window; the joined one is readable.
  - Not served: git graph and diff. All six `git-module` states and `review-diff-gutter` have no GPUI dump, so no picture. There is no
    state for split or inline diff; the plan gives those to area 2.
  - 25 of 97 states lack the GPUI side. `--pictures` skips a missing one without a word (`compare.ts:79`). A failing spec gives no
    picture at all, though a wrong screen is when one is needed.
  - Nothing records which pairs were read, though the plan's join must check that each was.

  Fix: name missing pairs in the output, add the listed screens as a fixed set that must have both pictures, and keep a read list in the plan.

## Minor

- **L-15** `SL/pairs.ts:126-131`. Tolerance adds up. Each level may be 1 px off its parent. Seeded: six nested levels, 6 px off in total,
  no finding. Fix: also compare against the region with a slightly larger bound, reported once at the first node past it.
- **L-16** `UT/lookTree.ts:195-219`. Invisible web nodes count as shown. `opacity: 0` and `visibility: hidden` marks stay in the tree, with texts for
  the first. Dumps: 71 web marks with opacity near 0, mostly row actions shown on hover. GPUI does not draw them, so each is a false
  `present`; or it draws them visible, and the finding is one `opacity` among many. Fix: drop them, so a visible GPUI one reads `web no, GPUI yes`.
- **L-17** `SL/pairs.ts:21-29`, `:98-104`. Blended colours must match to the last step. Dumps: 38 of 133 `background` findings differ by 1 in a
  channel (`#232327` against `#232326`). Cause is rounding of alpha to a byte and two colour spaces. Fix: allow 1 per channel where either side had alpha.
- **L-18** `SL/report.ts:43-53`. Text findings do not name their text. Dumps: top line is 290 times `(root) | text | web no, GPUI yes`. `Finding.text` and
  `attrs` are kept but never printed; strings with a pipe or a line break also break the table. Fix: print and escape `text`, or write the full list as JSON.
- **L-19** `UT/look.ts:79`. A look run drops `mask`. Calls in `colour-band`, `approvals`, `approvals-prompt`, `exec-review` and `schema-dialog` mask countdowns, expiry
  times or a scrollbar because they change. Web reads them on a real clock, GPUI on a virtual one. Fix: skip masked marks on both sides.
- **L-20** `SL/report.ts:32-34`. `--only` makes good rows look dead. A row with no `state` speaks of all states, so a run over one area fails on
  rows for other areas. Two overlapping rows do it too, since only the first match counts as used. Fix: judge dead rows of stateless rows in a full run only; mark every match.
- **L-21** `UT/lookTree.ts:110`, `G/kira-ui/src/mark/element.rs:85-90`. `ink` is recorded by different rules. Web: ids `icon` and `lucide-icon`. GPUI: any
  mark with `data-icon`. Dumps: 49 false `ade-tag` findings, web `null`. GPUI also gives it without the `faded` alpha, web with it, so a faded icon
  differs falsely. Fix: one rule, and multiply by `record::opacity()`.
- **L-22** `UT/lookTree.ts:174-192`, `SL/tree.ts:56-70`. Text details lost or wrong. Run colours are a sorted set, so swapped colours pass (seeded). Font size,
  weight and family come from the first piece on web and from the base style on GPUI, so a bold part is missed or falsely reported. The right
  edge of an ellipsised text is the border box on web, padding included, and the last glyph on GPUI: falsely off by padding plus up to one letter. Fix: colour
  and font per run; for a truncated text compare `truncated` and the content edge.
- **L-23** `SL/selfCheck.ts`. Self-check proves too little for a tool every packet trusts. It has three seeds on one hand-made tree with equal nesting. No text
  value, border, radius, opacity, accepted or dead row, wrapper or root background is seeded, nor is the DOM walk or the host's record. L-1, L-2, L-5,
  L-6, L-8 and L-12 all pass it. It runs only by hand. Fix: one seed per compared property and per finding here, a small page through `webTree`, and
  a run in the phase check, since it needs no build.
- **L-24** `UT/look.ts:31-42`. `lookFonts` injects the same font rule as `installCaptureFonts` with higher weight. The family names then live in two
  places plus `ROLES` in `tree.ts`. Fix: give `installCaptureFonts` an option for the stronger rule.

## Checked, nothing to report

- Spec moves: locators, assertions and picture names are kept. Web-only checks (`.monaco-editor.focused`, diagram `svg`) stay under `onWeb`.
  Only a console print in `links-redesign` is gone. No test is skipped.
- `gpui-reference.shot.ts` and the example compares are removed as planned. `primitives.md`, `gpui-testing.md`, `knip.json` and lock rows match.
- Speed: the DOM walk repeats at most 21 times per state and compare is linear enough for these trees. No finding.
- Host: `Cx` keeps plain runs on `TestAppContext`; the renderer exists only with `pixels`.
