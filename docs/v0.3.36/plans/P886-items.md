# P886 addendum: substeps

SPEC P886 row, "Step items" paragraph as of `ff578e151` (owner 2026-12-12: steps and substeps share
exactly the same conventions). Stream B, worktree `.claude/worktrees/v0336-b`. Implemented after
P886 steps 11 to 12 (rebase onto A, fold (a)); plans against B's code at `e45213c39` plus its
uncommitted phone work. Every path below exists there unless marked new.

Owner ask: a step may carry substeps the agent follows and keeps updated; Kira shows progress and
never blocks a finish. One entry shape, one canonical format, one call, one rail code path; the
only difference between a step and a substep is nesting depth. No "items" concept, name or field.

Simplicity rule (standing): each decision names what it avoided.

## What exists (stream B)

Paths under `apps/kira-space/internal/` unless rooted.

- `ade/timeline.go`: `eventData` (stored JSON), `deriveTimeline` (one pass over events; `routeState`
  with `list`, `outcomes`, `last`), `railSteps` (mark precedence current, outcome, added, pending),
  `stepMarkText`, `FormatSteps`, `stepsBlock` (handover), `Timeline` (wire read).
- `ade/timelineactions.go`: `recordStepEvent` (task mutex, `before`/`after` views, status
  defaults, reply = `FormatSteps`), `SetSteps`, `EnterStep`, `GotoStep`, `FinishStep`,
  `finishName` (orchestrator: current step; step agent: `stepName(tc, StepID or currentStepID)`,
  else current).
- `/internal/agentmcp/timeline.go`: `StepEntry`, `stepEntries` (bounds, `strayKeys`, unique
  names), `timelineState`. `/internal/agentmcp/state.go`: `steps.set` row gated
  `orchestratorOnly`, `kindObjects`.
- `bridge/adewire/wire.go`, `frontend/src/ade/v2/wire.ts`: `StepListEntry`, `TimelineStep`
  (`name, goal, onFail, mark, repeats`), `TaskTimeline` (`stepsText`), marks enum.
- UI: `frontend/src/ade/v2/details/AdeStepRail.vue` (props only, horizontal or vertical, `data-mark`,
  `data-n`, `data-repeats`, `data-on-fail`), `details/stepMarks.ts` (`STEP_MARKS` enum to bracket,
  icon, tone, label), `details/timelineLine.ts` (`eventLine`), `panel/AdeMainTimeline.vue` (top of
  Main tab), phone `mobile/components/PhoneTimeline.vue` (same rail, vertical).
- Budgets on B's tip (bytes/4): run 431, session 431, orchestrator 955, push 465; `budget.tsv`
  `headless.tool.state.action.steps.set` 122.

## Decisions

### One entry shape, one level of nesting

Entry: `{name, goal?, onFail?, state?, reason?, steps?: [entry]}`. The same shape at both depths;
a substep's `steps` is invalid ("one level only"). `goal` and `onFail` stay legal on a substep
(shown as text, never resolved), so the decoder has no per-depth field list.

- `state` input: `pending | partial | done | skipped`. `failed` stays a `step.finish` outcome only
  (a list call does not fail a step; avoided: a second way to fail).
- `skipped` needs `reason` in the same call. `reason` is allowed with any state.
- Omitted `state`: the entry keeps its derived state (new entry: pending). Omitted `reason`: kept
  while the state is unchanged; a state change without `reason` clears it.
- Omitted `steps` on an entry: its substeps are kept. Given `steps` (even `[]`): replaces them
  under the list rule below.
- Matching across calls is by `name` (unique within its list), as marks already are. Rename = old
  entry skipped with a reason plus a new entry.

List rule (one rule, both depths): a given list replaces the list it names and must still name
every entry that list had; dropping is `state: skipped` with a reason, so it stays visible. A list
missing entries is invalid, listing the missing names and the fix ("send them with state skipped
and a reason"). Shape refusal, not a transition refusal: order, states and moves stay free.
Avoided: silent drop (loses history), Kira-made skip with an invented reason, a merge that keeps
omitted entries (makes reorder ambiguous).

Bounds (`agentmcp/timeline.go`, existing constants): top list 0 to 50 (`maxStepEntries`), substeps
0 to 20 per step (new `maxSubsteps`), names 1 to 80 runes, goal 500, onFail 80, reason 1000
(`maxReasonRunes`). Avoided: a task-wide substep cap (agent-written lists are small; risk named).

### One call: `steps.set`, scoped by role

- Orchestrator: `steps.set {steps}` replaces the task's step list; entries may carry `steps`
  (substeps of that step).
- Step agent: the same `steps.set {steps}` replaces the substeps of its own step; its entries may
  not carry `steps` (depth: already one level). The row gate moves from `orchestratorOnly` to
  `spaceOnly`.
- Own step: `ownStep(call)` extracted from `finishName` (one resolution for finish and substeps;
  P888 `agent.spawn {name}` extends this one seam). No own step: invalid "you have no step yet; ask
  the orchestrator with message.send".
- The orchestrator edits substeps of any step through its whole list. Avoided: a `name`/`parent`
  argument (cross-step edits by step agents), a second action name.

Single-item shortcut: declined. Numbers: one substep in a resend is about 36 bytes
(`{"name":"unit tests","state":"done"}`, about 10 output tokens); a typical 3 to 8 substep list
resend costs 30 to 80 tokens, against about 20 for a `{n, state}` shortcut, so 10 to 60 tokens saved
per update. The shortcut's line costs about 25 tokens in every Space grant's tool list on every
session, plus a second decoder, address-by-number rules and an event kind. The reply already
echoes the whole step block (about 10 tokens per line), which dwarfs the saving. Revisit only if
measured lists in real `claude` rows exceed about 10 substeps.

### Storage and derivation: no new table, no new kind

- Event kind stays `steps.set`. `eventData` gains `Step` use for scope: a step agent's call stores
  `{step: <own step>, steps: [...]}`; the orchestrator's stores `{steps: [...]}` as today. Avoided:
  `substeps.set`, `item.set`, `items.set` kinds.
- `StepListEntry` (Go and TS) gains `state?`, `reason?`, `steps?`. Go `Steps *[]StepListEntry`
  (`omitempty`) so "omitted" and "`[]`" differ; `State`, `Reason` plain strings.
- `deriveTimeline`: one recursive `applyList(list *[]node, given []StepListEntry, i)` used for the
  top list and for a scoped call (applied to the named step's children; a scope name not in the
  list is appended like an entered name). A node holds name, goal, onFail, state, reason, children,
  firstSeen. `step.finish` keeps writing `outcomes` and now also sets the node's state and reason
  (latest state-bearing event wins: list state or finish outcome).
- `railSteps` becomes `railStep(node, depth)`: same mark function for both depths: current (only
  top level can be current: substeps are never entered), else state if not pending, else added
  (first seen after the first `step.enter`), else pending. Repeats are 0 for substeps by data, not
  by branch.
- `declared()` (route) reads only the top list; substeps never affect route or `offRoute`.
- Status defaults: `pending()` stays top-level only; Kira never blocks or defaults on substeps.
- `inUse()` unchanged.

The list-rule check needs the current list: `recordStepEvent` gains `check func(before
timelineView) error` run under the task mutex after `before` (nil for other callers). `SetSteps`
passes the missing-names check for the scoped level. Avoided: reading the timeline outside the lock.

### Marks and canonical format (one formatter, recursive)

Mark table (one enum, `STEP_MARKS` and `stepMarkText` map 1:1):

| Enum | Text | Icon | Tone |
|---|---|---|---|
| `current` | `[>]` | `arrow-right` | `text-info` |
| `done` | `[x]` | `check` | `text-ok` |
| `partial` | `[~]` (new) | `pie-chart` | `text-info` |
| `failed` | `[!]` | `error` | `text-error` |
| `skipped` | `[-]` | `circle-slash` | `text-muted-foreground` |
| `added` | `[+]` | `add` | `text-info` |
| `pending` | `[ ]` | `circle-outline` | `text-muted-foreground` |

`FormatSteps` writes `formatLine(depth, n, step)` for each step and, recursively, its substeps.
One line, fixed order for both depths:

`<4 spaces per depth><mark> <n> <name>[  xN][  (closed/total)][  (if fails: X)][  (reason)]`

- `n`: 1-based position in its own list (substeps restart at 1). Kept for substeps: same format.
- `xN` when repeats > 1; `(closed/total)` when the entry has substeps, closed = done or skipped
  (partial counts as open); `(if fails: X)` with onFail; `(reason)` when set (skip reasons and
  finish reasons alike).
- Last line, only when any substep exists: `Substeps: closed/total` over every step.
- Example:

```
[x] 1 Plan
[>] 2 Build  x2  (2/4)  (if fails: Plan)
    [x] 1 unit tests
    [~] 2 e2e
    [-] 3 lint  (no linter in this repo)
    [x] 4 docs
[ ] 3 Review
Substeps: 2/4
```

Contract change: the step line gains `(closed/total)` and `(reason)`, so P886 `stepsText` snapshots
with reasons change (regenerated, `KIRA_CONTRACT=write`). Goal and off route stay out of the text.

Consumers unchanged (state replies, handover block, `state.yaml` `steps:` and the compact reminder
after fold (a)): all call `FormatSteps`.

### Wire

- `TimelineStep` gets no `state` field (mark carries it); gains `reason?`, `steps?:
  TimelineStep[]` (same type for substeps), `closed` (count of closed substeps; Go computes it, the
  UI only prints).
- `TaskTimeline` gains `closed`, `total` (substeps across the task; Go computes). Avoided: TS
  counting (a second copy of the closed rule).
- `TimelineEvent.steps` carries the nested entries; `step` names the scope of a step agent's call.

### UI: rail, desktop and phone (one component, recursive)

- `AdeStepRail.vue` renders its own `<ol>` again for `s.steps` (Vue `<script setup>` SFC
  self-reference by file name), prop `depth` (default 0). Nested lists are always vertical,
  indented `pl-4`, `text-muted-foreground` names unless current-tone marks apply. Each item: same
  mark icon plus `sr-only` label, number, name, repeats Badge, `(closed/total)` muted text when it
  has substeps, onFail line, reason line (muted). Data attributes on every `<li>`: `data-depth`,
  `data-path` (`2` or `2.3`), `data-mark`, `data-n`, `data-repeats`, `data-on-fail`, `data-reason`,
  `data-progress` (`closed/total` or empty).
- Total: `AdeStepRail` takes optional `total: {closed, total}` (top level only) and prints
  "Substeps closed/total" (`data-testid="ade-step-rail-total"`) after the list. `AdeMainTimeline`
  and `PhoneTimeline` pass `data.closed`/`data.total` when `data.total > 0`.
- Desktop (`panel/AdeMainTimeline.vue`): every step shows its substeps under it; the horizontal rail
  wraps into columns (`items-start`). Phone (`PhoneTimeline.vue`): vertical rail, same component,
  substeps nested. Phone surface: task screen rail; phone spec below.
- Avoided: a popover or collapsible per step (extra state; shadcn-vue `Popover`/`Collapsible`
  declined: a read-only list needs no disclosure), a progress bar (text matches the canonical
  line), a board card count, a separate items component.
- `timelineLine.ts` `eventLine`: `steps.set` with `step` set reads "{step} substeps: a, b, c"
  (`space.ade.timeline.kind.substepsSet.label`); without, unchanged.
- en.json: `space.ade.timeline.mark.partial.status`, `kind.substepsSet.label`,
  `progress.label` ("{closed}/{total}"), `total.label` ("Substeps {closed}/{total}").

### Tool text and budgets

- `HeadlessStateStepsSet` line rewritten (one line, both roles):
  `steps.set: {steps: [{name, goal?, onFail?, state?, reason?, steps?}]}: replace the list (yours: your step's substeps). Keep every entry; drop = skipped + reason.`
  Playbook `Done when:` lines become substeps by the orchestrator's choice; Kira never parses them
  (P887 Part 1 contract), so no text names it. Avoided: a playbook lookup.
- Example (`exampleCall` fix only) keeps one entry: `"steps": [{"name": "Plan", "state": "done"}]`.
- Projected (implementer ratchets to measured on the post-rebase tree, never rounds up):

| Grant | Delta | Why |
|---|---|---|
| step run, session, push | about +45 | `steps.set` line now listed |
| orchestrator | about +15 | longer `steps.set` line |
| review | 0 | no Space state |

- `budget.tsv` `steps.set` from 122 to measured (about 165).

## Contract changes (batch plan and P886 plan)

1. Entry shape `{name, goal?, onFail?, state?, reason?, steps?}` at both depths (SPEC).
2. `steps.set` enabled for step agents, scoped to their own step's substeps (SPEC "same calls").
3. States `pending|partial|done|skipped` on list entries; `failed` only from `step.finish`.
4. Mark `partial` = `[~]` (new enum value, wire and `STEP_MARKS`).
5. List rule: a replace names every entry it had; drop = skipped with reason.
6. `steps.set` event may carry `step` (scope). No new kind.
7. Canonical line gains `(closed/total)` and `(reason)`; substep lines numbered and indented 4
   spaces per depth; final `Substeps:` line.
8. Wire: `StepListEntry.state/reason/steps`, `TimelineStep.reason/steps/closed`,
   `TaskTimeline.closed/total`.
9. No single-item shortcut (token numbers above).

P887 Part 2's stop gate lists the open substeps of the stopping agent's step from `deriveTimeline`
(its plan's concern; no seam added now: no consumer in P886).

## Reuse search

`codegraph_explore` with `projectPath` of `v0336-b` (index is the main checkout's; B's new files
read directly, the index misses them):

1. "FormatSteps deriveTimeline TimelineStep StepEntry appendEvent timeline.go": no hit for B's
   symbols (unindexed); hits `adeflow` `StepEntry` (workflow library step file entry: another
   concept, P889 deletes it), `AdeTimelineEntry.vue`, `board/timeline.ts` `buildTimeline` (plan
   calendar view, not task steps). Read B's `timeline.go`, `timelineactions.go`,
   `agentmcp/timeline.go`, `AdeStepRail.vue`, `stepMarks.ts` directly. Extended: all of them; no
   new derive, formatter, decoder or component.
2. "handoverFor stepName currentStepID taskMu spaceCtx": `handoverFor` (4 callers, block already
   appended by B), `currentStepID`, `stepName`, `taskMu`, `spaceCtx`. `ownStep` reuses
   `stepName`/`currentStepID` through `finishName`; locking stays `taskMu` in `recordStepEvent`.

Others checked:

- `docs/architecture/primitives.md`: row "Task timeline (append, derive)" (owner
  `ade/timeline.go`) covers this; the row text gains "substeps" in the docs commit. TanStack Query
  key `['ade','timeline',taskId]` reused, no new query. Theme `Badge`, `CodiconIcon`, `TextTooltip`
  reused.
- `scripts/dedup/families.ts`: no family covers step text or step marks. A guard for "bracket mark
  text outside `stepMarkText`/`STEP_MARKS`" would match `[x]` in markdown fixtures and docs (false
  hits); none added, this is why.
- Libraries: shadcn-vue `Stepper`, `Popover`, `Collapsible`, `Progress` declined (read-only list;
  see UI). No new dependency.

## Files (stream B owns all; shared ones additive)

Own: `ade/timeline.go`, `ade/timelineactions.go`, `ade/timeline_test.go`,
`/internal/agentmcp/timeline.go`, `details/AdeStepRail.vue`, `details/stepMarks.ts`,
`details/timelineLine.ts`, `panel/AdeMainTimeline.vue`, `mobile/components/PhoneTimeline.vue`,
flow `flows/adeflow/timeline_test.go`, `tests/ui/ade-v2-timeline.spec.ts`,
`tests/mobile/timeline.spec.ts`.
Shared hunks: `/internal/agentmcp/state.go` (`steps.set` gate and example), `space.go` (comment),
`/internal/llmprompts/registry.go` (`HeadlessStateStepsSet` line, B-owned entry) and goldens,
`testdata/budget.tsv`, `mcp_test.go` (budget, fake unchanged signature), `adewire/wire.go`,
`wire.ts`, en.json, `tests/contract/ade-timeline.json`, docs below.

`SpaceTools.SetSteps(ctx, call, []StepEntry)` keeps its signature; `agentmcp.StepEntry` gains
`State`, `Reason`, `Steps *[]StepEntry`. No new interface method, so no fake grows.

## Steps and commits

One sequential Sonnet implementer (stream B), after P886 step 12, before step 13 (real rows run
once for both).

1. `feat(ade): substeps on the step list`: `agentmcp/timeline.go` recursive `stepEntries(raw,
   depth)` (state enum, skipped reason, one level, `maxSubsteps`), `steps.set` gate `spaceOnly`,
   role scope; `ade` `ownStep`, `recordStepEvent` check hook, list rule, `deriveTimeline` nodes,
   finish sets state and reason, `FormatSteps` recursive with `partial`, progress, reason, total;
   wire fields; llmprompts line, goldens, `budget.tsv`; unit table extended.
2. `feat(ade): substeps on the rail, desktop and phone`: `AdeStepRail` recursion and total,
   `STEP_MARKS.partial`, `eventLine`, `AdeMainTimeline`, `PhoneTimeline`, en.json.
3. `test: substeps flow, UI and phone specs`.
4. `chore: ratchet tool schema budgets` (measured).
5. `docs: substeps`.

Fast checks per commit; flow, UI and phone specs under `flock /tmp/kira-v0336-heavy.lock`.

## Tests

Unit (`ade/timeline_test.go`, extend the table; interacting rules earn it): omitted state keeps,
state change clears reason, omitted `steps` keeps substeps, `[]` with skipped entries, missing
entries invalid at both depths, rename = skip plus add, finish after list state wins and the
reverse, scoped call on a name not in the list appends it, substep `added` after first enter,
`(closed/total)` with partial open, `Substeps:` total, `[~]` line, reason on both depths, nested
indent and numbering.

Flow (`flows/adeflow/timeline_test.go`, new `TestSubsteps`, contract keys `Substeps#*` in
`ade-timeline.json`): orchestrator `steps.set` [Plan, Build (substeps unit tests, e2e, lint),
Review]; enter Build; step agent of Build `steps.set` adds `docs`, marks unit tests done, e2e
partial (reply block snapshot); step agent `steps.set` omitting lint (invalid, names lint); lint
skipped without reason (invalid); lint skipped with reason; step agent entry with `steps`
(invalid, one level); orchestrator reorders the top list without `steps` on Build (substeps kept);
step agent finishes Build with e2e still partial (done, never blocked); orchestrator skips Review
with reason (dropped, visible). Keys: `Substeps#timeline` (`TaskTimeline` with `stepsText`,
nested `steps`, `closed`, `total`), `Substeps#reply[n]`, `Substeps#invalid[n]`.

UI (`tests/ui/ade-v2-timeline.spec.ts`, same contract): the existing text-vs-UI comparison becomes
depth-aware with one parser: each `stepsText` line gives depth (indent / 4), mark, n, name,
repeats, progress, onFail, reason; the rendered `li` with the same `data-path` has the same
`data-mark`, name, `data-repeats`, `data-progress`, `data-on-fail`, `data-reason`; the `Substeps:`
line equals `ade-step-rail-total`. Runs on the `Substeps#timeline` key too. Partial mark icon and
`sr-only` label checked once.

Phone (`tests/mobile/timeline.spec.ts`): task screen shows the vertical rail with nested substeps
and total from `Substeps#timeline`; same depth-aware comparison helper (shared in
`tests/support`, not copied). Visual baselines update in PR CI.

Real `claude` (step 13 of P886, `docs/DEV_ENVIRONMENT.md` ADE row): `TestAdeTimelineActions` adds
a step agent `steps.set` of two substeps, one done, one skipped with reason.

## Docs

- `docs/architecture/ade.md` "Task timeline and orchestrator (P886)": entry shape, substeps, list
  rule, `partial`, scope by role, canonical line and total.
- `docs/architecture/studio-mcp.md`: `steps.set` for both roles.
- `docs/architecture/primitives.md`: timeline row text names substeps.
- `docs/architecture/known-open-items.md`: no task-wide substep cap (block size grows with lists).

## Risks

- Step agents of old-engine runs name their own step by the workflow step name; an orchestrator
  list using another name gets the substeps on an appended step. Visible, not wrong.
- Every Space grant pays the `steps.set` line (about 45 tokens).
- The list rule makes agents resend skipped entries forever; accepted for visibility.

## Owner-pending defaults

1. `failed` only through `step.finish`; list states are pending, partial, done, skipped.
2. Partial mark `[~]`; partial counts as open in `(closed/total)`.
3. Substep lines numbered, like steps.
4. Reason shown on any line that has one (steps too).
5. No single-item shortcut.
6. All substeps shown on desktop and phone, no collapse.
