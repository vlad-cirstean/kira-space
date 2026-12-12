# P886 UI rework 2: timeline into Details, icon-only step rail, multi-column rail

Second owner rework pass on P886. Pass 1 (`plans/P886-ui-rework.md`, commits `264d5c720`,
`fa60b5853`) built the vertical rail and a collapsed Main-tab timeline. Frontend only: backend, wire,
contract `ade-timeline.json` untouched. Every datum needed is already in `TaskTimeline` from
`useTaskTimeline` (`readQueries.ts`, key `['adetask','timeline',taskId]`).

Owner asks:

- A. Task timeline events belong in the Details tab, merged into the existing chain (`AdeTaskChain`)
  with the MCP calls, ordered by time, behind the existing `Timeline` toggle. Main tab keeps only the
  rail. Phone: same in its equivalent place.
- B. Drop the visible state words; icon and colour carry state; keep an accessible name. Progress
  `2/5` only on a step with substeps, next to the name.
- C. Redesign `onFail`.
- D. Use the width: multi-column rail.

## Current state (worktree, base `6db30e440`)

- `panel/AdeMainTimeline.vue`: `useTaskTimeline`, rail with needs-you Badge (`ade-needs-you`) in
  `#actions`, then `Collapsible` (`useTimelineOpen`, key `kira.ade.timeline.open`) over `AdeRow`
  event rows (`ade-timeline-event`) merged with tracked-update rows (`ade-task-update-<key>`, Mark
  seen, Mark all seen `ade-task-updates-seen-all`). Status names from `usePlanModel`.
- `mobile/components/PhoneTimeline.vue`: same query; rail (`task-needs-you`) then collapsible event
  list (`task-timeline-toggle`, `task-timeline-event`), top of `TaskScreen` under the header.
- `details/AdeStepRail.vue`: recursive, props only; one `<li>` per step, grid
  `auto auto 1fr auto` (icon, number, name cell, state word); `onFail`, reason, goal as muted second
  lines; substeps nested `<ol>` with `border-l`; rail capped `max-w-2xl`.
- `details/AdeTaskChain.vue` (Details tab): `taskChain()` merges handovers, proofs (layer `chain`,
  always), `timelineEvents()` (task created, branch added, artifact; layer `timeline`, shown while
  `useAdeDetailsListStore().showTimeline`, key `kira.ade.details.timeline`, default off), and
  `DbAuditEntry` MCP calls (layer `audit`, Kira Studio toggle). Each kind has one entry component;
  events render through `AdeTimelineEntry.vue` (`AdeRow`, lead icon, relative time, label,
  `AdeOriginSession` action), testid `ade-details-timeline-entry`, `data-kind="event"`,
  `data-event=<type>`.
- `updates/AdeTaskUpdates.vue`: popover list (card dot `ade-task-updated`), Mark seen and Mark all
  seen, same `ade-task-update-*` testids. Its inline strip variant was deleted in P886.
- Phone has no Details tab and no chain: no MCP calls, no handovers list. Closest equivalent: the
  lower, record-like part of `TaskScreen` (handover, notes, script runs).
- Screenshots (`shots2/`): rail state words repeat the icon (Done, Current, Partly done…); `If it
  fails: Plan` sits as a loose line between name and goal; the rail uses ~650px of a ~1000px pane,
  right half empty; timeline rows sit between rail and fields.

## Reuse search

Lookups: `docs/architecture/primitives.md` (rows `storage-sync`, `Task timeline (append, derive)`),
`scripts/dedup/families.ts` (`storage-sync`), `docs/architecture/ui-conventions.md`;
`codegraph_explore` with projectPath worktree:
`taskChain ChainEntry AdeTimelineEntry timelineEvents useTaskTimeline useTaskUpdates AdeTaskUpdates`
(index serves the main checkout: `useTaskTimeline`, `AdeMainTimeline`, pass-1 `AdeStepRail` and the
P886 `AdeTaskUpdates` popover-only version missing or stale, read from worktree files directly).

Event list (ask A):

- `taskChain.ts` `taskChain`/`ChainEntry`/`rank`: owner of the merged, time-ordered Details list.
  Fits. Extend: event entries may carry a task record or a tracked update. No second list.
- `taskTimeline.ts` `timelineEvents`/`TimelineEvent`: owner of the toggle-gated event layer. Fits.
  Extend `TimelineEvent` with optional `record` (wire `TimelineEvent`) and `update`
  (`TrackedUpdate`); `type` widens to the wire kinds plus `update`.
- `AdeTimelineEntry.vue`: the one event entry component. Fits. Extend body and actions for records
  and updates. Its `AdeOriginSession` action gives task records an open-session button for free
  (`actor.sessionId`).
- `AdeMainTimeline.vue` row template (line, actor, reason, off-route Badge, delivery Badge, update
  Mark seen): moves into `AdeTimelineEntry`; the file then holds only rail plus needs-you and is
  renamed (below). `AdeRow`, `rowMeta`, `Badge`, `TextTooltip` reused as today.
- `timelineLine.ts` `eventLine`, `actorLabel`: shared text, kept. `useTimelineOpen` loses both
  callers: deleted.
- Toggle state: `useAdeDetailsListStore().showTimeline` (Pinia, `usePersistedState`), the existing
  owner of "Details list shows events". Phone reads the same store (same concern; per-device key).
  No new key, no new store.
- `useTaskTimeline`: reused in `AdeTaskChain` (same cache key as the rail query, one fetch per
  task). Contract unchanged.
- `usePlanModel` (shared composable) for status names, as `AdeMainTimeline` does today.
- `useTaskUpdates`, `useMarkTrackedSeen`: reused for update entries.

Rail (asks B, C, D):

- `AdeStepRail.vue` stays the one recursive component; `stepMarks.ts` `label` becomes the sr-only
  name. No new component.
- Accessible name: `sr-only` span (precedent `AdeLinkStrip`, `AdeCaptureBox`, `RepoDiffView`).
  Declined `aria-label` on a plain span: not reliably read for non-interactive elements.
- onFail marker: `CodiconIcon` + `rowMeta` + `TextTooltip` with existing key
  `space.ade.timeline.onFail.label` ("If it fails: {step}"). Declined `Badge`: badges carry state or
  tags (ui-conventions status tones, U159); a route hint is meta. Declined `Disclosure`/second line:
  owner wants it inline.
- Multi-column: Tailwind arbitrary grid template. Precedent `AdeLinkStrip` uses CSS columns
  (`columns-[200px]`). Declined columns for the rail: the rail is live data; column balancing moves
  steps between columns whenever a step gains substeps or a reason line, and reading order runs
  down then across. Grid keeps each step's cell fixed by index, row-major order. Declined
  `KeyValueList`/`rowVariants`: not key-value, rows read-only (pass 1 reasons hold).
- `rowIndent` (U153): not used; substeps nest structurally.

Tracked updates (ask A, "decide"): placed as entries of the same Details chain, through
`AdeTimelineEntry`, layer `chain` (always shown, not behind the toggle: they are unseen, actionable,
and vanish once seen). Declined: re-adding the deleted Main-tab strip (a second list surface, code P886
deleted); hiding them behind the Timeline toggle (closed by default hides actionable items). Mark all
seen stays in the card popover only (`AdeTaskUpdates`), the one place listing every unseen update.

No new shared seam: no `primitives.md` row, no `families.ts` entry. No repeated pattern removed (the
event row moves, not copied), so no new guard.

## Design

### Main tab and phone task screen order

Desktop Main tab: steps (rail with header), fields, children, branches, workflow. Nothing between
rail and fields.

Phone `TaskScreen`: header, steps (rail), facts, actions, needs, handover, workflow, sessions,
branches, children, notes, **Timeline** (collapsible, task events), script runs. Timeline moves from
the top to after Notes: the phone's record part, mirroring Details. Phone timeline shows task records
only (no created/branch/artifact, no MCP calls: the phone fetches neither artifacts nor audit). Same
toggle state as Details (`showTimeline`), same `eventLine` text.

### Rail cell (one step)

```
grid-cols-[auto_auto_minmax(0,1fr)]
 icon  n  name  2/5  [Run 2 times]  ↩ Plan        ← name cell: flex flex-wrap, items wrap as a unit
          reason (muted, wraps)
          goal (current only, muted)
        │ substeps: nested <ol>, same component
```

- Icon cell: mark icon in mark tone, plus `<span class="sr-only" data-testid="ade-step-rail-state">`
  with the mark label ("Done", "Current", "Partly done", …). Visible state word and state column
  deleted.
- Name cell order: name (`ade-step-rail-name`), progress `closed/total` (only `s.steps?.length`;
  `rowMeta tabular-nums`, `data-testid="ade-step-rail-progress"`), repeats `Badge`, onFail marker.
  P887 Part 2 commit 6 appends its "off playbook" warn Badge and "divergence accepted" Badge here,
  same flex-wrap row; no layout change needed.
- onFail marker (ask C): `TextTooltip` (text `If it fails: Plan`) over
  `<span class="inline-flex items-center gap-0.5 whitespace-nowrap" :class="rowMeta"
  data-testid="ade-step-rail-on-fail">`: `CodiconIcon name="reply" :size="12"`, sr-only `If it
  fails: Plan`, visible target `Plan` (`aria-hidden`). Why this form: `reply` (curved back arrow)
  reads "returns to", distinct from every mark icon (`arrow-right` is current); muted meta keeps it
  below the name in weight; `whitespace-nowrap` keeps icon and target together so the flex-wrap name
  cell puts it on the name line when it fits and on its own line under the name otherwise; tooltip
  plus sr-only give the full sentence on hover and to screen readers; reuses an existing key.
- Reason, goal: second lines, `col-start-3 text-kira-sm text-muted-foreground break-words`.
- Current: `bg-field rounded-kira-sm`, `aria-current="step"`, no left border (ui-conventions
  "border-l-2 only for quotes").
- Substeps: nested `<ol>` `col-start-3 mt-0.5 flex flex-col border-l border-border pl-2`, rows
  `px-1 py-0.5 text-kira-sm`, icon 12. Substeps never go multi-column.

### Rail list (ask D)

Depth 0 `<ol>`: `grid grid-cols-[repeat(auto-fill,minmax(min(16rem,100%),1fr))] items-start
gap-x-3 gap-y-0.5`. Row-major; numbers give the order. `items-start`: a short step's cell hugs its
content, the tint never stretches to a tall neighbour. `min(16rem,100%)` keeps one column below
16rem, no overflow. Rail root drops `max-w-2xl`. Column count follows container width, no
breakpoint: ~1000px pane 3 columns, ~400px panel and 390px phone 1 column.

Content check: pass-1 fixture has long goal and reason strings; they wrap inside a 16rem+ cell
(fine, second lines). Typical real steps are 1-2 word names: cells mostly one line, three per row.

Desktop Main tab, ~1000px (3 columns):

```
STEPS                                                    Substeps 2/5 ▬▬▬▭▭  [Needs you]
 ✓ 1 Plan [Run 2 times]       ┌→ 2 Build 2/5 [Run 2 times]  ┐  ○ 3 Review
                              │      ↩ Plan                  │
                              │  Make the e2e suite green    │
                              │  before review               │
                              │  │ ✓ 1 unit tests            │
                              │  │ ◔ 2 e2e                   │
                              │  │ ⊘ 3 lint                  │
                              │  │   no linter in this repo  │
                              │  │ + 4 docs                  │
                              │  │ ⊗ 5 types                 │
                              │  │   tests red               │
                              └──────────────────────────────┘ (bg-field tint, no border)
 ⊘ 4 Docs
   no docs change
```

(`↩ Plan` wraps under the name here because `Run 2 times` fills the 300px cell; with a short badge or
none it sits on the name line: `→ 2 Build 2/5 ↩ Plan`.)

Desktop narrow panel, ~400px (1 column):

```
STEPS              Substeps 2/5 ▬▬▭  [Needs you]
 ✓ 1 Plan [Run 2 times]
 → 2 Build 2/5 [Run 2 times] ↩ Plan     ← tint
     Make the e2e suite green before
     review
   │ ✓ 1 unit tests
   │ ◔ 2 e2e
   │ ⊘ 3 lint
   │     no linter in this repo
   │ + 4 docs
   │ ⊗ 5 types
   │     tests red
 ○ 3 Review
 ⊘ 4 Docs
     no docs change
```

Phone, 390px (rail in `px-3 py-2`, 1 column):

```
STEPS        Substeps 2/5 ▬▬  [Needs you]
 ✓ 1 Plan [Run 2 times]
 → 2 Build 2/5 [Run 2 times]             ← tint
     ↩ Plan
     Make the e2e suite green before
     review
   │ ✓ 1 unit tests
   │ ◔ 2 e2e
   │ ⊘ 3 lint
   │     no linter in this repo
   │ + 4 docs
   │ ⊗ 5 types
   │     tests red
 ○ 3 Review
 ⊘ 4 Docs
     no docs change
```

### Details chain (ask A)

```
TASK CHAIN                     [⟲ Timeline]  [⛁ Kira Studio (3)]  [+]
 ✉  2m ago   Message to build: rerun e2e  Orchestrator  [Delivered]     [↗ session]
 ⛁  3m ago   exec  kubectl get pods  [Done] 1.2s                         [↗ session]
 →  5m ago   Entered Build  Orchestrator  Off route  No reason given     [↗ session]
 🔔 6m ago   Change request #12: 3 new request comments                  [✓ Mark seen]
 ▤  9m ago   Steps set: Plan, Build, Review  Orchestrator
 ⎇  1h ago   Branch feat/x added
 +  2h ago   Task created
```

- Task records join `timelineEvents` output (layer `timeline`): shown only while the Timeline toggle
  is on (off by default, persisted, unchanged behaviour). Newest first with the rest by `at`.
- Tracked updates join as layer `chain` entries (always shown).
- `AdeTimelineEntry` lead icon by type: `created` add, `branch` git-branch, `artifact` link,
  `update` bell-dot, `steps.set` list-ordered, `step.enter` arrow-right, `step.goto` arrow-swap,
  `step.finish` by outcome from `STEP_MARKS` (done check, failed error, skipped circle-slash),
  `workflow.pick` type-hierarchy, `status.set` tag, `message` mail. Implementer confirms each name in
  the codicon font CSS; replace a missing one with the nearest existing name.
- Record body: `eventLine(record, statusName)` (`min-w-0 truncate`), actor `rowMeta`, reason or
  `No reason given` when off route (`rowMeta truncate`), off-route warn Badge with tooltip
  (`ade-timeline-off-route`), delivery Badge for messages (`ade-timeline-delivery`). Same markup as
  today's Main rows, moved.
- Update body: `describe(update)` in a `rowMeta` span `data-testid="ade-task-update-<itemKey>"`;
  action Mark seen `ade-task-update-seen-<itemKey>` (hidden when `archived`).
- Root keeps `data-testid="ade-details-timeline-entry"`, `data-kind="event"`; `data-event` = type
  (wire kind for records, `update` for updates); `data-off-route="true"` on off-route records.

Phone timeline section (`PhoneTimeline.vue`, after Notes): `Collapsible :open="list.showTimeline"
@update:open="list.setShowTimeline"`, `SectionHeading collapsible class="min-h-touch"` with event
count (`task-timeline-toggle`), `CollapsibleContent` with the existing `<ul>` rows
(`task-timeline-event`, `data-kind`, `data-off-route`), unchanged text. Rendered only when
`events.length`.

## File-by-file

Frontend (`apps/kira-space/frontend/`):

1. `src/ade/v2/details/AdeStepRail.vue`: per Rail cell and Rail list. Drop state cell and its
   `t(label)` visible text; sr-only label in icon cell (keeps testid `ade-step-rail-state`); progress
   span in name cell; onFail marker replaces the onFail second line; depth-0 `<ol>` grid template;
   root drops `max-w-2xl`; `<li>` grid `grid-cols-[auto_auto_minmax(0,1fr)]`; second lines and
   nested `<ol>` lose `col-span-2`. Keep every `data-*` on `<li>` (`renderedSteps` reads them).
2. `src/ade/v2/details/stepMarks.ts`: comment: `label` is the accessible state name. No data change.
3. `src/ade/v2/panel/AdeMainTimeline.vue` to `src/ade/v2/details/AdeTaskSteps.vue` (`git mv`):
   keeps `useTaskTimeline`, rail, needs-you Badge (`ade-needs-you`); root
   `<div v-if="data && (data.steps.length || data.needsYou)" data-testid="ade-task-steps">`; deletes
   collapse, entries, updates, Mark seen, statusName, every import they used. Props `taskId`. Comment:
   rail of one task, shared by desktop Main tab and phone. Caller classes pad it (fallthrough).
4. `src/ade/v2/panel/AdeMainTab.vue`: `<AdeTaskSteps :task-id="task.id" class="px-1.5" />`; top
   comment "Main tab: the step rail, the editable fields, …".
5. `src/ade/v2/details/taskTimeline.ts`: `TimelineEvent` gains `record?: TaskEvent`,
   `update?: TrackedUpdate`; `type` union adds `TaskEvent['kind'] | 'update'`. `timelineEvents`
   gains params `records: readonly TaskEvent[]`, `statusName: (id: string) => string`; maps each to
   `{key: 'record:' + id, type: kind, at, label: eventLine(r, statusName), url: '', sessionId:
   actor.sessionId ?? '', record}`. New `updateEvents(updates, describe)` returning
   `{key: 'update:' + itemKey, type: 'update', at: observedAt, label: describe(u), url: '',
   sessionId: '', update}`. Import wire `TimelineEvent as TaskEvent`.
6. `src/ade/v2/details/taskChain.ts`: `ChainSources.updates: readonly TimelineEvent[]` (always
   shown); event entry `layer: 'timeline' | 'chain'`; updates mapped with layer `chain`. Comment on
   `layer` updated. `rank` unchanged (`created` 5, other events 4).
7. `src/ade/v2/details/AdeTaskChain.vue`: `useTaskTimeline(taskId)`, `usePlanModel` for
   `statusName`, `useTaskUpdates().byTask` and `describe`; pass `records` into `timelineEvents` and
   `updates: updateEvents(...)` into `taskChain`. Top comment adds task records and updates.
8. `src/ade/v2/details/AdeTimelineEntry.vue`: icon function per Details chain; record body and update
   body/action per Details chain; `data-event`, `data-off-route`; `useMarkTrackedSeen` +
   `markArgs` for Mark seen.
9. `src/ade/v2/details/timelineLine.ts`: delete `useTimelineOpen` and the `usePersistedState`, `Ref`
   imports.
10. `mobile/components/PhoneTimeline.vue`: events only (drop rail, needs-you Badge, `AdeStepRail`
    import, `useTimelineOpen`); toggle state from `useAdeDetailsListStore`; root
    `v-if="events.length"`, testid `task-timeline` kept. Comment: task events, phone's Details list.
11. `mobile/screens/TaskScreen.vue`: `<AdeTaskSteps :task-id="taskId" class="px-3 py-2" />` where
    `PhoneTimeline` was; `<PhoneTimeline>` after the Notes block, before script runs. Top comment:
    "rail first, as on the desktop Main tab; task events after notes, as in Details".
12. `packages/theme/src/i18n/en.json` (repo root): delete `space.ade.timeline.empty.hint` (its only
    caller goes). No new keys. Run catalog checks; delete any other key the moves leave unused.

Tests (`apps/kira-space/tests/`):

13. `ui/support/adeV2.ts`: replace `openTimeline` with `showDetailsTimeline(page)`: click
    `ade-details-timeline-toggle` only when `aria-pressed` is not `"true"`, expect `"true"`.
14. `ui/ade-v2-timeline.spec.ts`: header comment (rail on Main, events in Details); "closed until
    opened" becomes "task events join the Details list behind the Timeline toggle": Main tab shows
    no `ade-details-timeline-entry` and no `ade-timeline-off-route`; `openDetails`; record entries
    (`[data-event]` not `created`) count 0; `showDetailsTimeline`; record count equals fixture event
    count; their `data-event` sequence equals fixture kinds sorted newest first (stable for equal
    `at` by `compareNatural` on key: fixture ids `e_<i>` set by `timelineSnapshot`); rail never on
    Details. Off-route and message tests: `openDetails` + `showDetailsTimeline`, locator
    `ade-details-timeline-entry[data-off-route="true"]` and `[data-event="message"]`. "rail sits
    above fields": `ade-task-steps`, drop the `ade-task-updates` line. These go in commit 1.
    Rail parts (commit 2): partial check becomes
    `[data-mark="[~]"] [data-testid="ade-step-rail-state"]` `toHaveText('Partly done')` (sr-only
    text stays in the DOM); substeps test adds: `ade-step-rail-on-fail` of the step with `onFail`
    contains its target, each `ade-step-rail-progress` text equals its `<li>` `data-progress`,
    substep rows have no `ade-step-rail-progress`.
15. `ui/ade-tracked-updates.spec.ts`: first two tests open Details (`openDetails(page, 'T_bill')`)
    instead of `openTimeline`, scope `ade-task-chain`; Mark all seen test uses the card dot popover
    (`ade-task-updated` click, then `ade-task-updates-seen-all`); "no updates" test unchanged.
16. `ui/ade-v2-row-actions.spec.ts` (~line 199): replace `openTimeline` + update row wait with waiting
    on the card dot `ade-task-updated` visible (the updates query has loaded), keep the PR click.
17. `mobile/timeline.spec.ts`: rail locators scope `ade-task-steps`; first test name and check: rail
    below `task-head`; new check: `task-timeline` below `task-notes`. Off-route and closed tests
    unchanged (testids kept). Header comment updated.
18. `ui/ade-v2-details-list.spec.ts`, `ui/ade-v2-details-open.spec.ts`, `ui/ade-v2-proof-chain.spec.ts`:
    no change expected (default `adeTaskTimeline` snapshot has no events, no tracked updates);
    implementer reruns them to confirm.

Docs:

19. `docs/architecture/ade.md` line 307: rail `details/AdeTaskSteps.vue` + `AdeStepRail` (icon-only
    state with sr-only name, progress beside the name, onFail route marker, auto-fill grid of
    16rem columns) on the Main tab and phone; task records and tracked updates are entries of the
    Details chain (`taskTimeline.ts`, `taskChain.ts`, `AdeTimelineEntry`), records behind the
    `Timeline` toggle (`kira.ade.details.timeline`), updates always; phone `PhoneTimeline` after
    notes, same toggle state. Drop `useTimelineOpen` and `kira.ade.timeline.open`.
20. `docs/architecture/mobile.md` line 62: order "header, step rail (`AdeTaskSteps`), facts, …,
    notes, task events (`PhoneTimeline`, collapsed by default, Details toggle state), script runs".

Not touched: backend, wire, contract JSON, `tests/support/stepsText.ts`, `AdeTaskUpdates.vue`,
`AdeUpdatesPopover.vue`, `adeDetailsList.ts`, `SPEC.md` (orchestrator writes the Result).

## Deleted

- Main-tab timeline section: `Collapsible`, `ade-main-timeline-toggle`, `ade-main-timeline-events`,
  `ade-timeline-empty` `InlineState`, Main-tab Mark all seen button, merged `Entry` type, Main-tab
  `statusName`.
- `useTimelineOpen` and key `kira.ade.timeline.open`.
- Phone top timeline block and its own rail wrapper (rail now via `AdeTaskSteps`).
- Rail visible state word column, `max-w-2xl` cap, onFail second line.
- i18n `space.ade.timeline.empty.hint`.
- `AdeMainTimeline.vue` (renamed and trimmed to `AdeTaskSteps.vue`).

## Testids

Changed: `ade-main-timeline` to `ade-task-steps`; `task-needs-you` to `ade-needs-you` (no spec used
it); `ade-timeline-event` to `ade-details-timeline-entry` with `data-event=<kind>`; desktop update
rows `ade-task-update-<key>` now a span inside a chain entry (same testid). Removed:
`ade-main-timeline-toggle`, `ade-main-timeline-events`, `ade-timeline-empty`. Added:
`ade-step-rail-progress`, `ade-step-rail-on-fail`. Kept: `ade-step-rail*`, `ade-step-rail-state`
(now sr-only), `ade-needs-you`, `ade-timeline-off-route`, `ade-timeline-delivery`,
`ade-task-update-seen-<key>`, `ade-task-updates-seen-all` (popover), `task-timeline`,
`task-timeline-toggle`, `task-timeline-event`, `ade-details-timeline-toggle`.

## Tests

IPC split already exists: backend `flows/adeflow TestTaskTimeline` on contract `ade-timeline`;
frontend halves `ade-v2-timeline.spec.ts` and `mobile/timeline.spec.ts` on the same contract. No
backend change, no flow test change. The moved behaviour (records in Details, newest first, behind
the toggle) gets one desktop test; phone keeps its closed-until-opened test, now on the Details
toggle state. No unit tests (nothing complex).

Implementer runs only changed specs: `ade-v2-timeline`, `ade-tracked-updates`, `ade-v2-row-actions`,
`ade-v2-details-list`, `ade-v2-details-open`, `ade-v2-proof-chain` (UI), `mobile/timeline`, plus
typecheck, lint, `bun scripts/check-class-conflicts.ts`, `scripts/check-ui-primitives.sh`, catalog
checks via pre-commit. Screenshot and visual states (Main tab, Details, phone task) change and are
re-recorded in PR CI.

## Commits

Path-scoped commits (`git commit -- <paths>`): a P887 Part 2 implementer may hold uncommitted Go
files in the same worktree; never stage or commit them.

1. `feat: task events in the Details list`: files 3-13, 14 (non-rail parts), 15-18, docs 19-20
   (timeline parts).
2. `refactor: icon-only step rail in columns`: files 1, 2, 14 (rail parts), docs 19 (rail sentence).

Split rule: commit 1 must leave the rail as pass 1 left it; commit 2 touches only rail files and
rail assertions. Each passes pre-commit alone; never `--no-verify`.

## Risks

- P887 Part 2 commit 6 (held) names `PhoneTimeline.vue` and rail/timeline in its file list. After
  this pass: rail badges go in `AdeStepRail` name cell (flex-wrap, after the onFail marker);
  `divergence` and decision lines go through `eventLine` and the `AdeTimelineEntry` icon function
  (add `divergence`); phone gets them through `PhoneTimeline` (events) and `AdeTaskSteps` (rail).
  Its "Tooltip on desktop, muted line on phone" split can collapse to one muted reason line, since
  the rail is shared. Orchestrator passes this note to that implementer.
- Equal `at` among records: order falls back to key (`record:<id>`); backend ids order by insertion
  only if monotonic. Spec fixture sets distinct `at` or deterministic ids; acceptable live.
- `useTaskTimeline` on an archived task in Details: if the reader errors, `data` stays undefined and
  records are empty; the archived spec stays green. Implementer confirms in `ade-v2-details-list`.
- Updates in Details only: a user on the Main tab sees unseen updates via the card dot and the branch
  `ade-branch-updated-*` marker, not as rows. Accepted (popover is the full list).
- Codicon names (`reply`, `bell-dot`, `list-ordered`, `arrow-swap`, `type-hierarchy`, `tag`, `mail`)
  must exist in the bundled font version.
- Arbitrary grid template must pass `check-class-conflicts` and Tailwind 4 parsing; fallback
  `grid-cols-[repeat(auto-fill,minmax(16rem,1fr))]` with root `min-w-0`.
- sr-only state text still counts for `toContainText` on the `<li>`; specs asserting a row's full
  text must expect it.

## Decisions (recommended default, proceed without approval)

1. Task records join the Details chain under the existing `Timeline` toggle, same entry component.
   Default: yes.
2. Tracked updates: Details chain, layer `chain` (always shown), Mark seen per row; Mark all seen
   only in the card popover. Alternative: behind the toggle, or delete panel rows (popover only).
   Default: chain, always shown.
3. Phone: rail at top (shared `AdeTaskSteps`); task events after Notes, collapsible, Details toggle
   state. Default: yes.
4. Phone shows task records only, not created/branch/artifact. Default: yes (phone fetches no
   artifacts; branches have their own section).
5. State: icon plus tone, sr-only label; no visible word. Default: yes.
6. Progress `closed/total` beside the name, only with substeps; header total plus bar kept. Default:
   yes.
7. onFail: muted inline `reply` icon + target, tooltip and sr-only full sentence, wraps as a unit.
   Default: yes.
8. Layout: auto-fill grid, min `16rem`, row-major, `items-start`; substeps never multi-column.
   Alternative: `14rem` (4 columns at ~1000px) or CSS columns. Default: 16rem grid.
9. `AdeMainTimeline.vue` renamed to `details/AdeTaskSteps.vue`, shared by desktop and phone.
   Default: yes.
10. `useTimelineOpen` and key `kira.ade.timeline.open` deleted, no migration (stale per-device key is
    harmless). Default: yes.
