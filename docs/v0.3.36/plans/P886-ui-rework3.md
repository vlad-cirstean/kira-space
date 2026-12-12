# P886 UI rework 3: step rail as a compact vertical stepper (design D)

Third owner rework pass on P886. Pass 1 (`plans/P886-ui-rework.md`) and pass 2
(`plans/P886-ui-rework2.md`, commits `aabc82197`, `cd95e5ec0`, `53c8323ff`) are on this branch: task
events live in the Details chain, the rail is pass 2's icon-only auto-fill grid. Frontend only:
backend, wire, contract `ade-timeline.json`, `tests/support/stepsText.ts` untouched.

Owner ask: replace the rail with mockup D ("it looks great, maybe a little bit more compact").
Mockup sources (session scratchpad `mock/`): `D.html`, `base.css`, `data.js`, `D-wide.png`,
`D-narrow.png`, `D-phone.png`, `D-stress-wide.png`, `D-stress-phone.png`.

Design D: vertical stepper. One full-width row per step on a continuous rail line; round marker
carries state (icon + tone, no state word); `n  Name` title with goal or reason under it. A step's
substeps are wrapping tiles (icon, `n.m`, name, reason second line; failed tile red-tinted,
skipped/pending dashed), right of the title column when the rail is wide, under the title when
narrow. The current step is a blue-tinted band: goal, progress `2/5`, `Run 2 times`, `If it fails,
back to 1 Plan`. Layout follows the rail's own width (container query).

## Current state (worktree, base `53c8323ff`)

- `details/AdeStepRail.vue` (131 lines): recursive, props `steps`, `depth`, `path`, `total`.
  Depth 0: `SectionHeading` (total text `ade-step-rail-total`, `Progress w-24`, `#actions` slot),
  `<ol data-testid="ade-step-rail">` as auto-fill grid `minmax(min(16rem,100%),1fr)`. Each `<li>`
  (`ade-step-rail-item`, `data-depth/path/mark/n/repeats/on-fail/reason/progress`,
  `aria-current="step"`) is a 3-col grid: icon (+ sr-only `ade-step-rail-state`), number, name cell
  (`ade-step-rail-name` in `TextTooltip` of goal, `ade-step-rail-progress`, repeats `Badge`, onFail
  marker `ade-step-rail-on-fail` with tooltip + sr-only sentence). Reason and current goal as muted
  lines. Substeps: same component, depth 1, `<ol data-testid="ade-step-rail-sub">`, `border-l`
  column in the name cell.
- `details/AdeTaskSteps.vue`: `useTaskTimeline`, wraps the rail, needs-you `Badge` in `#actions`.
  Hosts: `panel/AdeMainTab.vue:56` (`class="px-1.5"`), `mobile/screens/TaskScreen.vue:145`
  (`class="px-3 py-2"`).
- `details/stepMarks.ts`: `STEP_MARKS[mark] = {text, icon, tone, label, dim}`; also read by
  `AdeTimelineEntry.vue` (icon only).
- Spec readers: `tests/ui/ade-v2-timeline.spec.ts` (tests 1, 2, 5, rail placement 4),
  `tests/mobile/timeline.spec.ts` (tests 1, 2, 4), `tests/support/stepsText.ts` (`renderedSteps`
  reads the li data attributes and the first `ade-step-rail-name` inside each li).

## Reuse search

Lookups: `docs/architecture/primitives.md` (no UI layout, stepper or progress row; row `Task
timeline (append, derive)` owns the data, unchanged), `scripts/dedup/families.ts` (`resize-observe`:
relevant only as the thing not to do, the layout uses CSS container queries, no JS width
observation; `truncate`: no truncation helper added), `docs/architecture/ui-conventions.md`,
`docs/architecture/overview.md` type-scale bullet, `scripts/check-ui-primitives.sh`,
`scripts/check-theme-classes.sh`. `codegraph_explore` (projectPath worktree) with
`AdeStepRail AdeTaskSteps TimelineStep StepMark TaskScreen Progress`: index serves the main
checkout, the rail symbols are missing ("Not in the index"); it returned theme `Progress.vue`
(`ProgressRoot` h-1, `bg-progress-fill`, class on root only), `TaskScreen.vue` (main-checkout
version), `AdeProgressTip`, `AdeSetupProgress`. Rail files read from the worktree directly.

Hits and verdicts:

- `AdeStepRail.vue`: the one rail owner. Fits. Rewrite its template in place; stays recursive
  (depth 0 rows, depth 1 tiles), props-only, shared by desktop and phone through `AdeTaskSteps`.
  No new component.
- `stepMarks.ts` `STEP_MARKS`: owner of per-mark icon, tone, label, dim. Extend with one field
  `marker` (marker circle classes per mark). Declined a second map in the component: mark styling
  stays in one table.
- `@theme/components/ui/progress` `Progress`: exists (reka-ui). Reused for the current step bar
  (`w-24`, as the header). Declined restyling its fill to info blue: the indicator class is fixed
  in the primitive and every Progress is `bg-progress-fill`; a one-off fill override needs an
  arbitrary child selector. Grey fill kept.
- `Badge` (default variant): `Run N times`. Unchanged use.
- `CodiconIcon`: marker and tile icons, `reply` for onFail.
- `CatalogText` (`@theme/i18n/CatalogText.vue`): slot interpolation for the onFail sentence with a
  styled step reference. Fits; no string concatenation (ui-conventions line 28).
- `SectionHeading`: rail header, unchanged.
- `TextTooltip`: no longer needed in the rail (goal, reason and onFail are visible text). Removed
  from the rail, not from the repo.
- `rowMeta` (`@theme/lib/rowVariants`): muted meta text for numbers and counts. Reused.
  `rowIndent` (U153): not used; tiles are not indented rows.
- Container queries: Tailwind 4 `@container` with named variants, precedent `AdeMainTab.vue:58`,
  `AdeWorkflowBlock.vue`, `ExecNote.vue` (`@xl:`/`@max-xl:`), `AdeTaskCard.vue` (`@lg:`). Use
  named `@2xl` (42rem = 672px, mockup's 680px). Declined arbitrary `@[680px]`: a named step exists
  within 8px.
- Coarse-pointer sizing: `pointer-coarse:` variant and `min-h-touch` exist (`DialogHeader.vue`,
  `PhoneTaskActions.vue`). Not used: see Decision 6.
- Type token: see Decision 1. No token added.

No new shared seam: no `primitives.md` row, no `families.ts` entry. No repeated pattern removed,
no guard.

## Design

### Compaction against the mockup

Owner: "a little bit more compact". Numbers are CSS px at the 12px default font.

| Item | Mockup D | Plan | Class |
|---|---|---|---|
| Marker | 32, border 2, halo 5 | 24, border 1, no halo | `size-6 border rounded-full` |
| Marker icon | 16 | 13 | `CodiconIcon :size="13"` |
| Marker to text gap | 14 | 8 | `gap-x-2` |
| Row vertical pad | 12 | 4 (band 6) | connector `h-1` / `h-1.5`, body `py-1` / `py-1.5` |
| Gap between rows | 6 | 0 | rows touch; rhythm from pads |
| Step name | 15 / 600 | 13 / 500 | `text-kira-lg font-medium` |
| Step number | 15 muted | 13 muted | `text-kira-lg text-muted-foreground tabular-nums` |
| Goal / reason line | 11 (current goal 13) | 11 (current goal 12) | `text-kira-sm` / `text-kira-md` |
| Progress | own line, 200 x 5 | inline in meta line, 96 x 4 | `Progress class="w-24"` |
| Run N times, onFail | two lines (wide) | one wrapping line with progress | `flex flex-wrap gap-x-3 gap-y-0.5` |
| Run N times on other steps | own line | on the name line | name line `flex-wrap` |
| Title column (wide) | 234 | 208 | `@2xl:grid-cols-[13rem_minmax(0,1fr)]` |
| Title to tiles gap | 20 wide / 12 stacked | 12 wide / 4 stacked | `gap-x-3 gap-y-1` |
| Tile min height | 40 (44 touch) | content (~27 one line) | none |
| Tile pad | 9 x 12 | 4 x 8 | `px-2 py-1` |
| Tile gap | 8 | 4 | `gap-1` |
| Tile name | 13 | 12 | `text-kira-md` |
| Tile width | 132 to 300 | 128 to 288, full row below `@2xl` | `min-w-32 max-w-72 @max-2xl:max-w-none flex-auto` |
| Tile icon | 14 | 12 | `:size="12"` |
| Band | 8% tint, 1px inset ring 22%, radius 10 | 5% tint, inset ring 25%, `rounded-kira` | `bg-info/5 ring-1 ring-inset ring-info/25` |

Cut versus mockup: marker halo, 2px marker borders (U132 allows `border-2` only on the plan board
and glyph outlines), semibold weight (U11), separate progress line, separate meta lines, fixed
tile min-height and touch heights, the empty icon area of non-current tiles' smaller variant (all
tiles share one size; non-current ones only lose the fill), reason line clamp (reasons wrap in
full; nothing hides text, so no tooltip). Kept: rail line, marker states, number + name, goal or
reason line, tiles right/under by width, failed/dashed tile looks, current band, progress, repeat
badge, onFail sentence with reply icon.

Estimated height, sample data (5 steps, current with 5 substeps): mockup wide ~470, plan ~230;
mockup phone ~660, plan ~380. Rows: plain step 32 (4 + 24 + 4), step with goal line 47, current
band wide ~75 (6 + name 24 + goal 17 + meta 20 + 6; tiles fit beside it), phone band ~200 (tiles
under: 3 rows).

### Structure (ASCII, wide `>= @2xl`)

```
STEPS                                   Substeps 2/5 [====----]  [Needs you]
(✓)  1  Plan  [Run 2 times]
 |
+--------------------------------------------------------------------------------+
|(→)  2  Build                 [✓ 2.1 unit tests] [◔ 2.2 e2e] [⊘ 2.3 lint      ]  |
| |   Make the e2e suite gr…   [+ 2.4 docs] [✗ 2.5 types   ]     no linter…   ]  |
| |   [====--] 2/5  [Run 2 times]  ↩ If it fails, back to 1 Plan   tests red     |
+--------------------------------------------------------------------------------+
 |
( )  3  Review
 |   Human review of the diff
(⊘)  4  Docs
 |   no docs change
( )  5  Merge
```

Narrow (`< @2xl`, phone): same row, tiles move under the meta line, two per line at ~330px body
width, a long tile takes the full line.

### Rail root (depth 0)

- Root `div`: `@container flex min-w-0 flex-col gap-1` (the container is the rail itself, so
  desktop pane width and phone width both drive it).
- `SectionHeading` unchanged (total, `Progress w-24`, `#actions`).
- `<ol data-testid="ade-step-rail" :aria-label>`: `m-0 flex list-none flex-col p-0`.

### Step row (depth 0 `<li>`)

- Attributes unchanged: `ade-step-rail-item`, `data-depth/path/mark/n/repeats/on-fail/reason/
  progress`, `aria-current`.
- Classes: `grid grid-cols-[1.5rem_minmax(0,1fr)] gap-x-2 px-1.5`; current adds
  `rounded-kira bg-info/5 ring-1 ring-inset ring-info/25`. No left border (ui-conventions
  Radii: `border-l-2` only for quotes).
- Column 1, marker stack `flex flex-col items-center` (aria-hidden parts marked):
  1. top connector `w-px` height = row top pad (`h-1`, current `h-1.5`); `invisible` on the first
     row; tone `bg-ok/50` when the previous step is `done`, else `bg-border`.
  2. marker `flex size-6 shrink-0 items-center justify-center rounded-full border` +
     `STEP_MARKS[mark].marker`; icon `CodiconIcon :size="13"` except `pending` (empty circle);
     sr-only `ade-step-rail-state` label inside the marker span.
  3. bottom connector `w-px flex-1`, `invisible` on the last row; tone by this step (`done` ok).
  Connectors meet across rows because rows have no vertical padding or gap; pads live in the
  connector heights and the body column. No absolute positioning, no arbitrary offsets.
- Column 2, body: `grid min-w-0 items-start gap-x-3 gap-y-1 py-1` (current `py-1.5`); with
  substeps add `@2xl:grid-cols-[13rem_minmax(0,1fr)]`.
  - Title cell `flex min-w-0 flex-col gap-0.5`:
    - name line `flex min-h-6 flex-wrap items-center gap-x-1.5 gap-y-0.5`: number
      (`text-kira-lg text-muted-foreground tabular-nums`; current `text-info`), name
      (`ade-step-rail-name`, `text-kira-lg font-medium break-words`; `text-fg`, dim marks
      `text-muted-foreground`, current `text-info`), then on non-current steps: `closed/total`
      (`ade-step-rail-progress`, `rowMeta`) when substeps, `Badge` `Run N times` when repeats > 1,
      onFail sentence when set. **P887 Part 2 slot**: `Off playbook` and `Divergence` Badges go at
      the end of this name line (flex-wrap), on both depths.
    - second line, `text-kira-sm text-muted-foreground break-words`: current shows `goal` as
      `text-kira-md`; others show `reason` if set, else `goal`.
    - current only, meta line `flex flex-wrap items-center gap-x-3 gap-y-0.5 text-kira-sm`:
      `Progress class="w-24"` + `closed/total` (`ade-step-rail-progress`, `rowMeta`) when
      substeps; `Badge` `Run N times` when repeats > 1; onFail sentence.
  - Substeps: `<AdeStepRail :steps :depth="1" :path>` as the body's second grid cell.
- onFail sentence (`ade-step-rail-on-fail`): `inline-flex items-center gap-1 text-kira-sm
  text-muted-foreground`, `CodiconIcon name="reply" :size="12"`, `CatalogText
  k="space.ade.timeline.onFail.label"` with `#step` slot `<span class="font-medium text-fg">{{ n
  }} {{ name }}</span>` where `n` is the 1-based index of the sibling named `onFail` (omit the
  number when no sibling matches). Visible text replaces the pass-2 tooltip and sr-only copy.
  Catalog value changes from `If it fails: {step}` to `If it fails, back to {step}`.

### Substep tiles (depth 1)

- `<ol data-testid="ade-step-rail-sub" :aria-label>`: `m-0 flex list-none flex-wrap content-start
  gap-1 p-0`.
- `<li>` keeps every data attribute and testid. Classes: `grid grid-cols-[auto_auto_minmax(0,1fr)]
  items-baseline gap-x-1.5 rounded-kira-sm border px-2 py-1 min-w-32 max-w-72 flex-auto
  @max-2xl:max-w-none`; tone:
  - current parent, not dim, not failed: `border-border bg-elevated`;
  - other parents: `border-border` (no fill);
  - dim (`skipped`, `pending`): `border-dashed border-border`, name `text-muted-foreground`;
  - failed: `border-error/50 bg-error/10`, reason `text-error`.
- Content: icon span (`STEP_MARKS[mark].tone`, `CodiconIcon :size="12"`, sr-only state), number
  `n.m` (`rowMeta`), name (`ade-step-rail-name`, `text-kira-md break-words`), reason
  (`col-start-3 text-kira-sm text-muted-foreground break-words`) when set. No progress count on
  tiles (spec asserts none).
- Tiles never recurse further (one substep level, `ade.md`).

### stepMarks.ts

Add `marker: string` per mark (border + fill + icon colour of the 24px circle):

| Mark | `marker` |
|---|---|
| current | `border-info bg-info text-bg` |
| done | `border-ok/60 bg-ok/15 text-ok` |
| partial | `border-warn/60 bg-warn/15 text-warn` |
| failed | `border-error/60 bg-error/15 text-error` |
| added | `border-info/60 text-info` |
| skipped | `border-dashed border-control-edge text-muted-foreground` |
| pending | `border-control-edge` |

Solid current fill: the marker is an indicator (ui-conventions: fills allowed on indicators).
Implementer checks `text-bg` reads on `bg-info` in both themes; fallback `bg-info/15 text-info`
with `border-info`.

## File-by-file

1. `apps/kira-space/frontend/src/ade/v2/details/AdeStepRail.vue`: rewrite template per Design;
   script adds `onFailIndex(s)` (sibling lookup) and drops the `TextTooltip` import; imports
   `CatalogText`. Header block unchanged. Comment: one line on the container switch.
2. `apps/kira-space/frontend/src/ade/v2/details/stepMarks.ts`: `marker` field (type and seven
   entries). `AdeTimelineEntry.vue` untouched.
3. `packages/theme/src/i18n/en.json`: `space.ade.timeline.onFail.label` = `If it fails, back to
   {step}`. No key added or removed.
4. `apps/kira-space/tests/ui/ade-v2-timeline.spec.ts`: no assertion change expected (testids,
   data attributes, `Run 2 times`, sr-only `Partly done`, `ade-step-rail-progress` on every parent,
   none in subs, onFail text contains the step name all hold). Update the file comment only if it
   names the grid. No width-dependent layout assertion on desktop: the fixture pane width is not
   pinned, so a side-by-side check would be flaky; the phone spec covers the stacked case.
5. `apps/kira-space/tests/mobile/timeline.spec.ts`: test 2 adds: the first `ade-step-rail-sub`
   item's `y` is below its parent's `ade-step-rail-name` (stacked layout at phone width).
6. `docs/architecture/ade.md:307` rail sentence: "the step rail (`details/AdeTaskSteps.vue`,
   `details/AdeStepRail.vue`: a vertical stepper on one rail line, 24px state markers with an
   sr-only name, goal or reason under each step, the current step a tinted band with progress,
   repeat count and its `onFail` target; substeps as wrapping tiles beside the title once the rail
   is `@2xl` wide, under it below) tops the Main tab and the phone task screen."
7. `docs/architecture/mobile.md:62`: "the step rail (`AdeTaskSteps`, shared with the desktop Main
   tab; tiles stack under each step title at phone width)".

Not touched: `AdeTaskSteps.vue`, `AdeMainTab.vue`, `TaskScreen.vue` (host paddings already right),
`stepsText.ts`, wire, backend, contract, `tokens.css`, `tailwind-core.css`, guard scripts, `SPEC.md`.

## Deleted

- Pass-2 auto-fill grid (`minmax(min(16rem,100%),1fr)`), nested `border-l` substep column.
- Goal `TextTooltip` on the name, onFail tooltip and sr-only duplicate sentence (text now visible).
- Pass-2 `bg-field` current highlight.

## Testids

Kept, same element roles: `ade-step-rail`, `ade-step-rail-item` (both depths),
`ade-step-rail-state` (sr-only, inside the li, before any tile), `ade-step-rail-name` (first in
each li's DOM), `ade-step-rail-progress` (every parent, never tiles), `ade-step-rail-on-fail`,
`ade-step-rail-sub`, `ade-step-rail-total`, `ade-task-steps`, `ade-needs-you`; all `data-*`
attributes. None added or removed.

## Tests

IPC split exists: backend `flows/adeflow TestTaskTimeline`, frontend halves `ade-v2-timeline` and
`mobile/timeline` on contract `ade-timeline`. Presentation only: no backend or flow change, no unit
test (nothing complex). Implementer runs `ade-v2-timeline`, `mobile/timeline`, plus regression
runs of `ade-tracked-updates` and `ade-v2-row-actions` (Main tab layout above them shrinks) and
`mobile/task-detail`; typecheck, lint, `bun scripts/check-class-conflicts.ts`,
`scripts/check-ui-primitives.sh`, `scripts/check-theme-classes.sh`, catalog checks through
pre-commit. Screenshots change and are re-recorded in PR CI: `screenshots/phone.shot.ts` (`phone
task`), `screenshots/space.shot.ts` task panel shots, and any `visual/` capture whose locator
includes the Main tab (`ade-task-tint` crops the panel head, `ade-links` crops the strip: expected
unchanged).

## Commits

Path-scoped (`git commit -- <paths>`); never stage files outside this list.

1. `refactor: step rail as a vertical stepper`: files 1-5.
2. `docs: step rail stepper in ade and mobile docs`: files 6-7.

Each passes pre-commit alone; never `--no-verify`.

## Risks

- Connector continuity: depends on rows having zero vertical padding and gap; a later `gap-y` on
  the `ol` breaks the line. Comment the constraint in one line.
- `ring-inset` on the band draws inside the li; the marker column sits inside it, so the line runs
  through the band (as mockup). Intended.
- `@container` on the rail root: an ancestor `@container` (`AdeMainTab` fields block is a sibling,
  not an ancestor) does not interfere; nearest container wins.
- Arbitrary grid templates (`grid-cols-[1.5rem_minmax(0,1fr)]`, `@2xl:grid-cols-[13rem_minmax(0,1fr)]`,
  `grid-cols-[auto_auto_minmax(0,1fr)]`) must parse in Tailwind 4 and pass
  `check-class-conflicts` (precedent `ExecRawLines.vue`).
- U88 density scale (0.5, 1, 1.5, 2, 3, 4): every pad and gap above is on it. U38: no `h-5..h-12`
  (`size-6`, `min-h-6` are not matched; `min-h-6` is a min, not `h-6`). If a guard flags
  `min-h-6`, use `min-h-control-lg` (26px) instead.
- `text-bg` on solid `bg-info` contrast in the light theme; fallback named above.
- P887 Part 2 (held) adds `offPlaybook`/`divergence` Badges and `data-off-playbook`,
  `data-divergence`: they go at the end of the name line (both depths; tiles: after the name,
  before the reason). Its "Tooltip on desktop, muted line on phone" split collapses to the
  visible reason line already under the name: divergence reason goes in the second line when no
  step reason exists. Orchestrator passes this to that implementer.

## Decisions (recommended default, proceed without approval)

1. Step-name size: existing `text-kira-lg` (13px), `font-medium`. No new token. Reason: the chrome
   type scale is four values by rule (`overview.md` type-scale bullet; ui-conventions "lg detail
   and dialog titles"), enforced by U38 (`text-[Npx]`), U128 (`xl` only on heroes) and
   `check-theme-classes.sh` `check_font_scale` (host `font-size` only `var(--kira-t-sm|md|lg|xl)`).
   A 14-15px step would change that rule, `tokens.css`, `tailwind-core.css` and two guards for one
   surface, and the owner asked for smaller names anyway. Hierarchy comes from weight, colour and
   the 24px marker; tiles drop to `text-kira-md`. Alternative: add `--kira-t-title`
   (`calc(var(--kira-font-size) + 2px)`) with `--text-kira-title` and guard updates. Default: no
   token.
2. Marker 24px (`size-6`). Alternative 28px (`size-7`). Default 24.
3. Container breakpoint: named `@2xl` (672px). Default yes.
4. Progress bar grey (`bg-progress-fill`), not info blue. Default grey.
5. Band: `bg-info/5 ring-1 ring-inset ring-info/25 rounded-kira`. Alternative pass-2 `bg-field`
   with `ring-select-edge` (no new alpha values). Default the tinted band (owner-approved look).
6. Touch heights: none. The rail is read-only (no link, button or tooltip trigger left), so it has
   no tap targets; forcing 40-44px tiles would undo the compaction the owner asked for.
   Alternative `pointer-coarse:min-h-touch` on tiles. Default none.
7. onFail: visible sentence `If it fails, back to {n} {name}` via `CatalogText` slot, catalog text
   changed in place. Default yes.
8. `Run N times` stays (spec and catalog); mockup's "Ran" wording not adopted. Default keep.
9. Goal visible under every step (not only current), reason wins over goal. Default yes.
