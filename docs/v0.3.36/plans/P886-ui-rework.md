# P886 UI rework: step rail redesign, timeline collapsed by default

Rework pass on P886 per owner feedback 2026-12-12 (SPEC row, last paragraph). Frontend only:
backend, wire, contract `ade-timeline.json` untouched (rail already gets everything it needs:
`TimelineStep {name, goal?, onFail?, reason?, mark, repeats, closed, steps?}`, `TaskTimeline
{closed, total, needsYou}`).

Owner asks:

1. Timeline hidden by default on Main tab and phone TaskScreen, opened on demand, like the Details
   panel timeline.
2. Step rail unreadable: redesign as vertical list, one clear row per step, substeps indented, same
   recursive component on desktop and phone.

## Current state (read from worktree, base `8383c95fe`)

- `src/ade/v2/details/AdeStepRail.vue`: recursive, props only. Depth 0 desktop is `horizontal`
  (`flex-wrap gap-x-4`), so steps flow side by side and substep columns hang under each (screenshot
  `desktop-task-main-rich.png`: Plan, Build, Review, Docs in one wrapped line, substeps dangling
  under Build). Name takes the mark tone (green, red, blue names). `onFail`, reason, goal render as
  bare spans under the name, no indent. Total `Substeps 2/5` floats under the rail. `Added` is a
  Badge beside the sr-only mark label.
- `src/ade/v2/panel/AdeMainTimeline.vue`: rail + needs-you Badge in one flex row, then
  `SectionHeading` "Timeline" with Mark all seen, then every event row (`AdeRow`), always rendered.
- `mobile/components/PhoneTimeline.vue`: one `SectionHeading` "Timeline" over rail (vertical) and the
  whole event list, always rendered (`phone-task-top.png`: events push facts off screen).
- `stepMarks.ts`: mark to canonical text, icon, tone, label (`Step done`, …). `partial` tone is
  `text-info`.
- `timelineLine.ts`: `eventLine`, `actorLabel`, shared desktop and phone.

## Which Details timeline the owner means

Details tab (`AdeDetailsTab` > `AdeTaskChain`) has two filter Toggles in its heading:

- `Timeline` (`ade-details-timeline-toggle`): `useAdeDetailsListStore().showTimeline`, backed by
  `usePersistedState('kira.ade.details.timeline', false)`. Off by default, opened on demand,
  remembered per device.
- `Kira Studio (n)` (`ade-details-dbaudit-toggle`): agent MCP tool calls (DB, kube, exec audit),
  `usePersistedState('kira.ade.details.dbAudit', true)`: on by default.

Owner says "collapsed until the owner opens it", so the match is the `Timeline` toggle: default
closed, persisted per device through `usePersistedState`. The Kira Studio toggle carries the MCP calls
but defaults on, so it does not match "hidden by default". `AdeProofEntry` (Collapsible per proof,
in-memory `isExpanded`) and `AdeAuditEntry` (`ClampedContent`) collapse single entries, not a list.

Shape on Main tab: the Details toggle filters a mixed list; on Main the timeline is its own section,
so the section-level collapse is `Collapsible` + `SectionHeading collapsible` + `CollapsibleContent`
with `usePersistedState(key, false)`, exactly `workflows/inspector/AdeInspectorSection.vue` (the one
existing persisted collapsible section). Behaviour matches the Details timeline (closed by default,
remembered per device); mechanism matches the existing collapsible section.

## Reuse search

Lookups: `docs/architecture/primitives.md`, `scripts/dedup/families.ts`, `codegraph_explore` (2
calls, projectPath worktree; index serves the main checkout, so `AdeStepRail`, `AdeMainTimeline`,
`stepMarks`, `timelineLine` were missing and read from worktree files directly), `docs/architecture/
ui-conventions.md`.

Collapse (timeline section):

- `@theme/components/ui/collapsible` (shadcn-vue on reka `CollapsibleRoot`; `CollapsibleContent`
  unmounts when closed, so closed costs only the header row). Use.
- `SectionHeading` `collapsible`/`expanded`/`count`/`@toggle` (theme, 106 callers): renders the
  chevron header as a `<button aria-expanded>`. Use. Its default slot sits inside that button, so no
  interactive child goes there (Mark all seen moves beside it).
- `AdeInspectorSection.vue` (2 callers, `AdeStepInspector`): `Collapsible` + `SectionHeading
  collapsible` + `usePersistedState`. Copy its wiring, not the component: it hardcodes key prefix
  `ade.wf.inspector.`, has no `count`, no side action slot, and lives under `workflows/inspector/`,
  which P889 deletes with the step editors. Generalising it now would move a file P889 then has to
  untangle; the wiring is 6 template lines.
- `Disclosure.vue` (theme): Collapsible with chevron trigger in body type (`text-kira-md` or `meta`),
  no section-heading look, no count, U154 forbids trigger/content classes. Declined: owner wants a
  section header like the Details one, with count.
- `Toggle` as in `AdeTaskChain`: declined; Main tab timeline is a section of its own, not a filter
  over a mixed list.

Persisted open state:

- primitives row `storage-sync` (`lib:@vueuse/core`, `useStorage` or `usePersistedState`); family
  `storage-sync` in `families.ts` (guard on raw `localStorage.`). `usePersistedState`
  (`packages/workbench/src/behaviour/persisted.ts`) keeps one shared ref per key, so desktop and
  phone components reading the same key share state without a store. Use, key
  `kira.ade.timeline.open`, default `false`.
- Pinia: no store. One boolean read by two components through one helper; `adeDetailsList` is the
  Details list's concern (one store, one concern), `adeBoardUi` the board's. A new store for one
  persisted boolean adds nothing `usePersistedState` does not give.
- Helper: `useTimelineOpen()` in `details/timelineLine.ts`, the module both timeline surfaces
  already share. No new file.

Rail rows:

- `rowVariants` (`@theme/lib/rowVariants`): `double` layout is `whitespace-nowrap`, `hover:bg-field`,
  `select-none`. Declined for the rail: rows are read-only (hover tint promises an action), must
  wrap long names and reasons (nowrap), and text should stay selectable. `rowMeta` used for numbers
  and counts.
- `rowIndent` (U153): for tree rows indented by depth. Substeps here nest inside the parent row's
  name column (structural, no depth padding), so no hand `paddingLeft` and U153 does not apply.
- `Progress` (`@theme/components/ui/progress`, reka; one caller `PhoneTaskRow`): use for the total
  only.
- `Badge` default variant for repeats; `CodiconIcon` for marks (U156: no text glyphs); `TextTooltip`
  for goal; `SectionHeading` for the rail header; `InlineState` for the empty timeline.
- i18n: `scripts/copy/catalogRules.ts` C3 fails a key whose text equals another key's. Visible
  state words reuse existing `common.*` keys (below) instead of new ones.
- primitives row `Task timeline (append, derive)` (backend `timeline.go`): unchanged; UI keeps the 1:1
  mark mapping in `stepMarks.ts`.
- `PhoneStepList.vue`: old run-engine step block (P889 deletes), different data. Not reused.

No new shared seam, so no `primitives.md` row and no `families.ts` entry. No repeated pattern
removed, so no new guard.

## Design

### Section order (desktop Main tab and phone TaskScreen)

```
STEPS                          Substeps 2/5 ▬▬▬▭▭  [Needs you]
  <rail rows>
▸ TIMELINE                                          14   [✓ Mark all seen]
```

- Rail: always visible when the task has steps or needs-you. Header is `SectionHeading` (label
  `space.ade.workflows.tabs.steps.label` "Steps", already the rail's aria-label key) with the total
  and needs-you in its right slot. Needs-you moves from beside the rail into this slot (both
  surfaces, testids `ade-needs-you` and `task-needs-you` kept; parent passes the Badge through a
  `#actions` slot on `AdeStepRail`).
- Timeline: `SectionHeading collapsible`, `count` = number of entries (events plus tracked updates on
  desktop, events on phone). Default closed; closed renders the header row only (content unmounted).
  Desktop Mark all seen stays visible next to the header when there are unseen updates, closed or
  open, so unseen updates are never hidden silently (card dot and popover also list them).
- Timeline header always renders on desktop (count 0 opens to the `InlineState` empty hint); on
  phone only when events exist (current phone rule).

### Rail layout

One `<li>` per step, CSS grid, four columns; second lines and substeps sit in the name column:

```
grid-cols-[auto_auto_minmax(0,1fr)_auto]  gap-x-1.5
 col 1   col 2   col 3                              col 4
 icon    n       name  [Run 2 times]               state · 2/5
                 If it fails: Plan                  (muted, wraps under name)
                 reason text                        (muted, wraps under name)
                 goal (current step only)           (muted)
                 │ <nested ol: substep rows, same grid, smaller>
```

Desktop, Main tab (~1000px; rail capped at `max-w-2xl` so state stays near the name):

```
STEPS                                   Substeps 2/5 ▬▬▬▭▭
 ✓  1  Plan   [Run 2 times]                        Done
┃→  2  Build  [Run 2 times]                  Current · 2/5   ← bg-field tint, rounded
         If it fails: Plan
         Make the e2e suite green before review      (goal, current only)
       │ ✓ 1 unit tests                             Done
       │ ◔ 2 e2e                                    Partly done
       │ ⊘ 3 lint                                   Skipped
       │     no linter in this repo
       │ + 4 docs                                   Added
       │ ⊗ 5 types                                  Failed
       │     tests red
 ○  3  Review                                       Pending
 ⊘  4  Docs                                         Skipped
         no docs change
▸ TIMELINE                                     14   [✓ Mark all seen]
```

Narrow side panel (~320px) and phone (390px, rail in `px-3`): same grid. Name column shrinks and
wraps; icon, number, state stay one line each:

```
STEPS              Substeps 2/5 ▬▬▭
 ✓ 1 Plan [Run 2 times]       Done
 → 2 Build [Run    Current · 2/5
     2 times]
     If it fails: Plan
   │ ✓ 1 unit tests           Done
   │ ◔ 2 e2e           Partly done
   │ ⊘ 3 lint              Skipped
   │     no linter in this repo
 ○ 3 Review                Pending
▸ TIMELINE                       9
```

State cell is `auto` width, so it stays on the row's first line; the name cell wraps inside column 3
(badge wraps under the name, as for Build above). Nothing truncates.

Rules:

- Name: neutral `text-fg` (current, done, partial, failed, added), `text-muted-foreground` (pending,
  skipped). Never toned: tone lives on the icon and state word only. Top level `font-medium`;
  substeps normal weight.
- State word: visible, `text-kira-sm`, mark tone, `whitespace-nowrap`. Replaces the sr-only label
  (one text for sight and screen readers). Progress `closed/total` follows after ` · ` when the step
  has substeps, `tabular-nums`.
- Repeats: default `Badge` `Run {count} times` when `repeats > 1`, after the name in the name cell
  (`flex flex-wrap items-center gap-1.5`).
- `Added`: shown as the state word (mark `added`), no separate Badge.
- `onFail`, reason: own lines in column 3, `text-kira-sm text-muted-foreground`, wrap
  (`break-words`), never truncate.
- Goal: `TextTooltip` on the name for every row (no tooltip when empty); also a muted second line on
  the current row only (touch has no hover; the current goal is the one that matters).
- Current: row `bg-field rounded-kira-sm`, icon and state in `text-info`, `aria-current="step"`.
  No left border: ui-conventions "border-l-2 only for quotes"; tint plus tone carries it.
- Substeps: nested `<ol>` in column 3 spanning columns 3-4, `border-l border-border pl-2` (1px
  divider is the connecting line), rows `py-0.5`, icon 12, name and state `text-kira-sm`. One level
  deep (wire guarantees), same component recursing.
- Truncation: none on name, reason, onFail, goal (wrap). Header total and state never wrap.
- Total: `Substeps {closed}/{total}` (`ade-step-rail-total`, same text) plus `Progress` `w-24`, both
  in the rail header slot, only when `total.total > 0`.

### Token and class table

| Element | Classes |
| --- | --- |
| Rail root (depth 0) | `flex max-w-2xl min-w-0 flex-col gap-1` |
| List depth 0 | `m-0 flex list-none flex-col gap-0.5 p-0` |
| List depth 1 | `col-span-2 col-start-3 m-0 mt-0.5 flex list-none flex-col border-l border-border p-0 pl-2` |
| Row depth 0 | `grid grid-cols-[auto_auto_minmax(0,1fr)_auto] items-start gap-x-1.5 rounded-kira-sm px-1.5 py-1` |
| Row depth 1 | same grid, `px-1 py-0.5 text-kira-sm` |
| Current row (bound) | `bg-field` |
| Icon cell | `flex h-lh items-center` + mark tone; size 13 depth 0, 12 depth 1 |
| Number | `rowMeta` + `text-right` (`text-kira-sm text-muted-foreground tabular-nums`) |
| Name cell | `flex min-w-0 flex-wrap items-center gap-1.5 break-words` |
| Name text (bound) | depth 0 `font-medium`; dim marks `text-muted-foreground`, else `text-fg` |
| State cell | `text-kira-sm whitespace-nowrap` + mark tone; progress part `tabular-nums` |
| Second lines | `col-start-3 col-span-2 text-kira-sm text-muted-foreground break-words` |
| Header total | `text-kira-sm tabular-nums` + `Progress class="w-24"` |
| Timeline section | `Collapsible class="flex flex-col gap-1"`; header row `flex items-center gap-1.5`; `CollapsibleContent class="flex flex-col gap-1.5"` |
| Phone timeline header | `SectionHeading collapsible class="min-h-touch"` (44px tap target; min-height beats `h-control-sm`) |

Type follows ui-conventions roles: body md inherits (no class), meta and badges `text-kira-sm`, no
`leading-*` (`h-lh` sizes the icon cell to the line; if Tailwind rejects `h-lh`, use `h-5` and say
so in the commit). Bound classes never fight a static class of the same group
(`scripts/check-class-conflicts.ts`): current tint and text colours are bound only, no static
`bg-*`/`text-<colour>` beside them on the same element.

### Marks (`stepMarks.ts`)

| Mark | Text | Icon | Tone | Label key (visible state word) | dim |
| --- | --- | --- | --- | --- | --- |
| current | `[>]` | arrow-right | text-info | `space.ade.timeline.mark.current.status` "Current" | no |
| done | `[x]` | check | text-ok | `common.done.status` "Done" | no |
| partial | `[~]` | pie-chart | text-warn | `space.ade.timeline.mark.partial.status` "Partly done" | no |
| failed | `[!]` | error | text-error | `common.state.failed.status` "Failed" | no |
| skipped | `[-]` | circle-slash | text-muted-foreground | `common.skipped.status` "Skipped" | yes |
| added | `[+]` | add | text-info | `common.added.status` "Added" | no |
| pending | `[ ]` | circle-outline | text-muted-foreground | `common.state.pending.status` "Pending" | yes |

`partial` moves from info to warn (ui-conventions status tones: "waiting or partial warn"). Add field
`dim: boolean` to the record. Canonical `text` unchanged (contract).

### States covered

done, failed (reason line), skipped (reason line, dim), pending (dim), current (tint, goal line),
added (state word), partial (warn), repeats (Badge), onFail (line), reason (line), substeps (nested
list with line, progress `n/m` in state cell, total in header). All by the same row template.

## File-by-file

1. `apps/kira-space/frontend/src/ade/v2/details/stepMarks.ts`: labels per table, partial tone
   `text-warn`, add `dim`.
2. `apps/kira-space/frontend/src/ade/v2/details/AdeStepRail.vue`: rewrite template per layout.
   Props: `steps`, `depth?`, `path?`, `total?`; drop `orientation`. Slot `#actions` (depth 0 header
   right side). Depth 0 renders `SectionHeading flush` with total + `Progress` + slot; depth > 0
   renders only the `<ol>`. Keep on `<li>`: `data-testid="ade-step-rail-item"`, `data-depth`,
   `data-path`, `data-mark`, `data-n`, `data-repeats`, `data-on-fail`, `data-reason`,
   `data-progress`, `aria-current`; keep `ade-step-rail`, `ade-step-rail-sub`, `ade-step-rail-name`
   (name text only, badge outside it), `ade-step-rail-total`. Add `data-testid="ade-step-rail-state"`
   on the state cell. Header shows when `depth === 0`; parent decides mounting.
3. `apps/kira-space/frontend/src/ade/v2/details/timelineLine.ts`: add
   `export function useTimelineOpen(): Ref<boolean>` returning
   `usePersistedState('kira.ade.timeline.open', false)`; one-line comment why (shared by desktop and
   phone, per device).
4. `apps/kira-space/frontend/src/ade/v2/panel/AdeMainTimeline.vue`: structure per Section order. Rail
   `v-if="data && (data.steps.length || data.needsYou)"` with needs-you Badge in `#actions`. Timeline:
   `Collapsible v-model:open="open"`, header row = `SectionHeading collapsible flush class="flex-1"
   :count="entries.length" :expanded="open" data-testid="ade-main-timeline-toggle"
   @toggle="open = !open"` + sibling Mark all seen Button (`ade-task-updates-seen-all`, unchanged),
   `CollapsibleContent data-testid="ade-main-timeline-events"` with the `InlineState` empty hint
   (`ade-timeline-empty`) and the existing rows unchanged. Root `ade-main-timeline` keeps wrapping
   both. Update top comment.
5. `apps/kira-space/frontend/mobile/components/PhoneTimeline.vue`: root `task-timeline` keeps
   wrapping both. Rail in `div.px-3.py-2` with needs-you Badge (`task-needs-you`) in `#actions`; then
   `Collapsible` with `SectionHeading collapsible class="min-h-touch" :count="events.length"
   data-testid="task-timeline-toggle"` and `CollapsibleContent` holding the existing `<ul>`
   unchanged. Drop the outer "Timeline" heading over the rail. Root `v-if` adds `data.needsYou`.
6. `apps/kira-space/frontend/mobile/screens/TaskScreen.vue`: no change (order already rail and
   timeline, facts, …). Listed to confirm.
7. `apps/kira-space/frontend/src/ade/v2/panel/AdeMainTab.vue`: no change beyond comment if stale.
8. `packages/theme/src/i18n/en.json`: set `space.ade.timeline.mark.current.status` "Current",
   `.partial.status` "Partly done"; delete `space.ade.timeline.mark.{done,failed,skipped,pending,added}`
   (replaced by `common.*`). No new keys. Run catalog check (C3/C4, unused keys).
9. `apps/kira-space/tests/ui/support/adeV2.ts`: add `openTimeline(page)`: click
   `ade-main-timeline-toggle` only when `aria-expanded` is not `"true"`, then expect `"true"`
   (idempotent: persisted state may survive between tests in one profile).
10. `apps/kira-space/tests/ui/ade-v2-timeline.spec.ts`: call `openTimeline` before the off-route and
    message tests; partial check `toContainText('Partly done')`; add one test "the timeline is closed
    until opened" (no `ade-timeline-event`, header count equals fixture event count, click, events
    shown, rail visible throughout); needs-you test unchanged (testid kept).
11. `apps/kira-space/tests/ui/ade-tracked-updates.spec.ts`: `openTimeline` before asserting update
    rows and before clicking `ade-task-update-seen-*`. Mark all seen test needs no open (button
    sits outside the collapse); keep it that way to prove the point.
12. `apps/kira-space/tests/ui/ade-v2-row-actions.spec.ts` (~line 200): `openTimeline` before
    expecting `ade-task-update-cr:b_cart`.
13. `apps/kira-space/tests/mobile/timeline.spec.ts`: local idempotent `openTimeline` on
    `task-timeline-toggle`; call it in the off-route test; add "closed until opened" mirror of the
    desktop test (shared contract fixture, same assertions). Rail tests unchanged
    (`renderedSteps` reads data attributes and `ade-step-rail-name`, both kept).
14. `docs/architecture/ade.md` line 307 and `docs/architecture/mobile.md` line 62: rail is vertical
    on every surface, timeline collapsed by default (`usePersistedState` key
    `kira.ade.timeline.open`); drop "`AdeStepRail` vertical" wording.

Not touched: `tests/support/stepsText.ts` (contract reader unchanged), backend, wire, contract
JSON, `AdeTaskUpdates.vue` (popover still uses it).

## Deleted

- `orientation` prop and the horizontal flex-wrap rail.
- Mark tone on step names.
- sr-only mark label span (visible state word replaces it).
- Separate `Added` Badge.
- Goal tooltip-vs-line branch by orientation.
- Standalone total line under the rail (moves to header).
- Needs-you Badge row beside the rail (moves to rail header slot).
- Phone's single "Timeline" heading over rail and events.
- 5 i18n keys `space.ade.timeline.mark.{done,failed,skipped,pending,added}.status`.

## Tests

Split at IPC boundary already exists: backend half `flows/adeflow TestTaskTimeline`, frontend halves
`ade-v2-timeline.spec.ts` and `mobile/timeline.spec.ts` on contract `ade-timeline`. No backend change,
so no flow test change. New UI behaviour (closed by default, opens on click) gets one desktop and
one phone test on the same fixture. No unit tests (nothing complex).

Implementer runs only changed specs: `ade-v2-timeline`, `ade-tracked-updates`, `ade-v2-row-actions`
(UI), `mobile/timeline`, plus typecheck, lint, `bun scripts/check-class-conflicts.ts`,
`scripts/check-ui-primitives.sh`, catalog checks via pre-commit. No new screenshot state: existing
`tests/screenshots/phone.shot.ts` "phone task" and the desktop space shots change (collapsed timeline,
new rail) and are re-recorded in PR CI.

## Commits

1. `refactor: vertical step rail with aligned rows`: files 1, 2, 8, rail parts of 4 and 5 (rail
   props, `#actions` needs-you), partial label in 10, docs 14 (rail part).
2. `feat: collapse the task timeline by default`: file 3, collapse parts of 4 and 5, 9-13, docs 14
   (timeline part).

Each commit passes pre-commit on its own; never `--no-verify`.

## Risks

- `h-lh` (Tailwind `lh` unit): if unsupported by 4.3.5 config or a class lint, use `h-5`.
- Persisted key shared by every task: opening the timeline on one task opens it on all (same as
  Details `Timeline`). Intended.
- Specs relying on events being visible without a click: covered by list above; implementer greps
  `ade-timeline-event`, `ade-task-update-`, `task-timeline-event` again before running.
- `space.ade.workflows.tabs.steps.label` lives under workflows strings P889 deletes; P889 must keep
  or rename it for the rail. Note for P889's plan.
- Tracked updates hidden while closed: mitigated by visible Mark all seen, card dot and popover.

## Decisions (recommended default, proceed without approval)

1. Details reference = `Timeline` toggle (default closed, persisted); mechanism = section collapse
   like `AdeInspectorSection`. Default: yes.
2. Persisted, per device, one key for all tasks and both surfaces. Default: yes (matches Details).
3. No Pinia store; `useTimelineOpen()` in `timelineLine.ts`. Default: yes.
4. Visible state word on every row, sr-only label removed; reuse `common.*` keys. Default: yes.
5. Progress bar only on the header total; rows show `n/m` text. Default: yes (simpler).
6. Current highlight = `bg-field` tint + info icon and state, no left border (convention). Default:
   yes.
7. Goal: tooltip on all rows, inline line on current row only. Default: yes.
8. `Added` as state word, not Badge. Default: yes.
9. `partial` tone info to warn per status-tone convention. Default: yes.
10. Mark all seen stays outside the collapse, visible while closed. Default: yes.
