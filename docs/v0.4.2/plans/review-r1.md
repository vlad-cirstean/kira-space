# v0.4.2 review round 1

Base: 37395fcfd
Tip: c6ba62064

Scope: `git diff 37395fcfd..c6ba62064` (P931, P932, P933). One Opus pass, four dimensions. Discovery through
`codegraph_explore` (releaseline/retention, AdeBranchRow/AdeRow, sortableReorder, CR watcher, session glyph owners),
`primitives.md`, `check-ui-primitives.sh` and `scripts/dedup`. Migration 0146 replayed on a populated SQLite 3.53 DB
(baseline `ade_tracked_items` with a `changeRequest` and a `branch` row plus `tracking.branch`): branch row and setting
gone, `cr:` row kept with `current_json` only. No column has an index; every dropped column carries only its own
column CHECK, so DROP COLUMN is safe.

Counts: important 2, pre_existing 1, nit 5.

Dimensions with nothing real:
- P931 (all four dimensions): `NextStep` walk is correct for skipped/empty minors, asset-less, draft and prerelease
  next-minor tops, majors and an unpublished current. `oldStepLine = "v0.4"` is the right gate: only code at or below
  v0.4.1 targets a first-of-line, and such code can sit on a line's last patch only at v0.3.x (targets v0.4's first)
  or earlier. `Stepped` keeps "target is not newest". `install.sh` has no `.0` assumption; install-smoke reads the
  lowest index entry of the tag's minor, and retention runs only after the release workflow, so the entry exists.
  Baseline 0140 (v0.3.40 schema) holds across every v0.4 patch, so v0.3.40 to v0.4.last works.
- Security: nothing found.

## Important

### R1-1 Main tab branch row stays a button that does nothing

`apps/kira-space/frontend/src/ade/v2/plan/AdeBranchRow.vue:302-311` (with `pick` at :103-106).

What: P932 dropped the panel `pick` emit (its only effect was mark seen). In `layout="panel"` the row still renders
`role="button"`, `tabindex="0"`, `@click`, `@keydown.enter/space` handlers, but `pick()` now does nothing for
`panel && !taskRow`.

Failure: a keyboard user tabs through every Main tab branch row; a screen reader announces each as "button"; Enter
or Space on it does nothing. Same for a mouse click. One dead tab stop per branch before the row's real actions.

Fix: in panel layout without `taskRow`, drop `role`, `tabindex` and the key handlers (bind them only when the row has an
action, e.g. `:role="interactive ? 'button' : undefined"`), or give the panel row a real action. Add a UI assertion
that the panel row is not focusable/has no button role.

### R1-2 Comment, assignee and review counts survive with no consumer and still drive reconciles

`apps/kira-space/internal/ade/updates.go:284-311` (`crObservation` fills `HeadSha`, `ReviewDecision`, `CommentCount`,
`Assignees`; `keepCRCounts`), `apps/kira-space/internal/updates/snapshot.go:8-20` (`CRSnap`),
`apps/kira-space/internal/githost/github/sync.go:18` and `:44-86` (`comments{totalCount} reviews{totalCount}
assignees(first:10)`), `apps/kira-space/internal/storage/repos/githostchangerequests.go:29-100` and model
`githostchangerequest.go:25-27` (`comment_count`, `assignees` columns).

What: these fields existed only for the removed concepts (`commentAdded`, `assigneeChanged`, `approved`,
`changesRequested`, `newCommits`). After P932 `updates.Transitions` reads only `Present`, `Number`, `State`,
`ChecksState` (plus `Title` for event data). No Go or TS code reads `CommentCount`/`Assignees` anywhere else
(`rg` over apps/internal/packages). `keepCRCounts` exists only so the per-branch fallback does not flip those counts.

Failure: every new PR comment, review, assignee change or pushed commit still changes `current_json`, so
`recordCRTransitions` calls `scheduleReconcile(repo, "watch")` (`updates.go:218-222`) for a move that writes no event
and cannot change a base. Each sync also asks GitHub for three connection fields nobody uses. Dead code the spec row
("dead code ... go too") asked removed.

Fix: cut `CRSnap` to the fields `Transitions` and `eventData` read (`Present`, `Number`, `State`, `Title`,
`ChecksState`; keep a base field only if base follow needs it), delete `keepCRCounts`, drop `comments`/`reviews`/
`assignees` from `syncPRFields`, `githost.ChangeRequest.CommentCount/Assignees`, the store columns (forward migration)
and the fakehost setters. Old snapshots keep `Version` 1 and decode fine; the first pass after the cut moves each
snapshot once (one reconcile, no events), which is acceptable, or bump `Version` to make it a silent baseline.

## Pre-existing

### R1-3 Phone session head shows a different time than desktop

`apps/kira-space/frontend/mobile/screens/TaskScreen.vue:198` vs `apps/kira-space/frontend/src/ade/v2/panel/AdeMainAgents.vue:59`.

What: both now render `AdeSessionHead`, but desktop passes `lastMessageAt || lastActiveAt`, the phone
`lastActiveAt`. Pre-existing value choice, made visible by P933 sharing the component.

Failure: same session row reads "2m" on the computer and "40s" on the phone.

Fix: pass `view.session.lastMessageAt || view.session.lastActiveAt` on the phone (or move the choice into a
`sessionView` helper both call).

## Nit

### R1-4 PhoneBand mirror fields are dead

`apps/kira-space/frontend/mobile/state/phonePlan.ts:3-13`, `:18-30`.

What: with `source: TimelineBand` added for `AdeDayBandHead`, `isToday`, `isPast`, `dayOff`, `weekend` and
`overflowCount` have no reader in `frontend/mobile` or `tests/unit/mobile-plan-order.spec.ts` (`dayOff`/`weekend` lost
their last reader in `PhonePlanBand.vue`). `label` and `key` duplicate `source`.

Fix: reduce `PhoneBand` to `{ source, overdueCount, taskIds }` (or read `source.key`/`source.label` at the two
`PlanScreen.vue` sites) and drop the copies.

### R1-5 Guard U216 bars the shared constant, not a hand-rolled ground

`scripts/check-ui-primitives.sh:352`.

What: pattern `${TOK}BAND(?![\w-])` refuses the `BAND` identifier only. A literal `class="bg-(--band)"` or
`hover:bg-(--band-hover)` in `frontend/mobile` passes, though that is the hand-rolled task ground the message names.

Fix: extend the pattern to `${TOK}BAND(?![\w-])|${TOK}(?:hover:)?bg-\(--band(?:-hover)?\)` (scope `vm` unchanged).

### R1-6 Phone Later title does not match the desktop shelf row

`apps/kira-space/frontend/mobile/screens/LaterShelf.vue:94`.

What: desktop `AdeShelfRow` titles go through `AdeTaskTitle` (`text-kira-lg font-medium`, muted when parked); the
phone Later row uses plain `text-kira-md` with no parked mute. The phone Plan card already uses the desktop title
classes (`PhoneTaskRow.vue:172-182`). The P933 ask is "look and feel may not" differ.

Fix: give the Later title `text-kira-lg font-medium` and the parked mute (or share one control-free title span with
`AdeTaskTitle`, the way `AdeDayBandHead` was split out).

### R1-7 Phone timeline repeats the desktop record body

`apps/kira-space/frontend/mobile/components/PhoneTimeline.vue:53-74` vs
`apps/kira-space/frontend/src/ade/v2/details/AdeTimelineEntry.vue:57-71`.

What: line, actor, reason-or-`noReason`, off-route warn `Badge` and delivered/queued `Badge` are written twice.
Differences are wrapping and the off-route tooltip. A new event field shown on one side will drift from the other.

Fix: split a props-only `AdeTimelineRecordBody` (record, `wrap` flag) out of `AdeTimelineEntry`, as was done for
`eventIcon`, and render it in both.

### R1-8 Names and a comment still describe the removed Updates feature

`apps/kira-space/internal/ade/board.go:888` ("Checks and tracked updates finish after return"),
`apps/kira-space/internal/appwire/appwire.go:149-150` (`Options.TrackedUpdates`),
`apps/kira-space/internal/ade/updates.go` (`UpdatesConfig`, `updateWatcher`, file name) and package `updates`.

What: the watcher now only keeps change request snapshots for timeline events and base follow; "updates" and
"tracked updates" name a feature that no longer exists.

Fix: fix the board.go comment now; rename (`crWatcher`/`CRWatchConfig`, `Options.CRWatch`, package `crsnap`) in the
same commit as R1-2, which touches all of them.
