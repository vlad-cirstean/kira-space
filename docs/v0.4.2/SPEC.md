# v0.4.2

Chapter v0.4.2 (patch), branch `chapter/v0.4.2`, tag `v0.4.2`. First phase `P931` (highest phase: `P930`, chapter
v0.4.1 close). Starts from `main` at v0.4.1 (`37395fcfd`). Owner closed the phase list 2026-12-19: P933 is the last implementation phase, then
one review round (with the non-UI full run in parallel) and the close phase P934.

Owner requests 2026-12-19:
- Update stepping: an install on the last patch of its minor updates straight to the last patch of the next minor, not
  to the next minor's `.0` first. Today `releaseline.NextStep` picks `Versions[0]` of the next line (3 installs per
  minor bump). Reason found: none. Migrations are one linear version chain and compat code drops only at a minor bump,
  so every patch of the new minor carries the same upgrade path from the previous minor's last patch. The last patch of
  the running minor stays a step (it holds that minor's migrations).
- Remove "mark seen" from the task Updates list. Default scope (owner said "the updates mark seen i want removed"):
  remove the mark-seen actions, API, seen state and the surfaces that exist only to clear it. The plan decides the
  minimal coherent cut after reading what the Updates strip, dot and timeline entries show without a seen state, and
  reports it. Agent session seen state (`useMarkSessionSeen`, unseen blue dot) is a different feature and stays.

Streams, review and close follow `docs/WORKING_AGREEMENT.md`. Owner rule 2026-12-11 (standing): after a chapter PR
opens, also watch the post-merge workflows. Only a failed release is fixed, in a new chapter with its own PR. Any other
failing workflow goes to `docs/architecture/known-open-items.md` for the next chapter.
Owner 2026-12-12 (standing): keep it simple; every plan weighs the simpler, more flexible solution first. Every
user-visible change ships on desktop and mobile; each plan names its phone surface and spec or says why none.
Owner 2026-12-17 (standing): continue without stopping to ask; report defaults at the end.

| # | Phase | Status |
|---|-------|--------|
| P931: Update target is the next minor's last patch | `releaseline.NextStep`: when the running minor has no newer patch, target the last eligible release of the next minor, not its first. `Stepped` stays "target is not newest". Update `TestUpdateStepsOneMinorAtATime`, `internal/releaseline` tests, `docs/PACKAGING.md` §7 rule text and retention text, the "Updates step one minor at a time" bullet in `docs/architecture/process-model.md`, root `CLAUDE.md` wording, install.sh/index consumers if they assume `.0`. Retention keeps each minor's `.0`, first and last release: plan checks whether `.0` and first-release keeps can go (simpler) or must stay (rollback, clean installs). | Done |
| P932: Remove Updates mark seen | Remove the mark-seen UI (per-item and mark all), `MarkTrackedSeen` bridge call, seen columns and state (forward migration), and the Updates surfaces that only exist to clear it, per the default scope above. Desktop and phone. Backend flow test and UI spec per `CLAUDE.md` Tests, adjusted or deleted with the feature; dead code, i18n, specs and goldens go too. | Done |
| P933: Unify mobile and desktop design | Owner 2026-12-19: "Mobile app design is different than the main app. Unify it." Plan audits every difference between the phone app (`apps/kira-space/frontend` mobile entry, `mobileweb`, phone specs) and the desktop app: tokens, colours, typography, spacing, radii, icons, chip and row styling, component primitives (shadcn-vue, Tailwind). Unify by reusing the desktop tokens and components in the phone surfaces, not by copying styles; layout may differ for width, look and feel may not. Plan names each phone surface changed, with its spec and goldens. | Done |
| P934: Close the chapter | Owner 2026-12-19: one review round, then close. Per root `CLAUDE.md` "Closing a chapter": mark this row Done and write its Result, append the `<!-- chapter v0.4.2 -->` history block, `git rm -r docs/v0.4.2/`, push, open the PR. Done by one Sonnet implementer, no plan. | Done |

## Results

### P931 (Done)

`releaseline.NextStep` targets the newest eligible release of the first line, from the running minor on, that has
one newer than the running version; `Stepped` stays "target is not newest". Retention drops the `.0` keep and keeps
each line's first release only up to `v0.4` (`oldStepLine`, for pre-v0.4.2 updaters). Updated release-line, retention,
appflow and `update-dialog` tests; `PACKAGING.md` §7, `process-model.md`, `runner.md` and root `CLAUDE.md` reworded.

### P932 (Done)

Removed the Updates list and its mark-seen: card dot and popover, branch row dot, Activity chain update entries, implicit
marks, `TrackedUpdates`, `MarkTrackedSeen`, wire types, `kira:adetask:updates`, `OnUpdates`, Settings > Updates and the
`tracking` settings (Go, TS), branch item tracking, unused CR concepts and the catalog. Migration 0146 drops branch rows,
`seen_json`, `seen_at`, `changed_at`, `observed_at`, `kind` of `ade_tracked_items` and the `tracking.*` settings. The CR
watcher stays: `ade_tracked_items` keeps `task_id`, `item_key`, `current_json`; `crsnap.Transitions` feeds `pr.open`,
`pr.merge`, `ci.change` and the base-follow reconcile. A Main tab branch row click does nothing now. Session seen is
untouched. No phone surface existed. `TestTrackedUpdates`, `TestTrackingSettings`, two contracts and two UI specs deleted;
row-actions and github-links specs lose the mark-seen halves; `TestKiraTimeline` contract unchanged. Settings visual PNGs
regenerated here (Inter present). Dedup baseline lowered. Checks: Go build, vet and tests of touched packages, whole
`adeflow` (one load-related timeout in `TestRepoScriptPrepareRun`, passes alone), typecheck, lint, `lint:dead`,
`lint:dead:go`, `lint:dup`, `lint:cycles`; Playwright `ui` row-actions, github-links, timeline, settings specs and mobile
timeline pass.

### P933 (Done)

Phone task surfaces now compose the desktop owners. Split control-free pieces out of desktop owners, pixel-identical:
`AdeDayBandHead` (from `AdeDayBand`), `AdeSessionHead` (from `AdeMainAgents`), `eventIcon` (from `AdeTimelineEntry`, in
`timelineLine.ts`). Phone Plan task is the desktop card (`Card` + `taskGrid` grounds, `text-kira-lg` title, body on
chrome, `gap-2` list); day head is `AdeDayBandHead` with the overdue count in its slot (`PhoneBand.source`, hours
`Nh`, day off and weekend badges gone); Later rows are `rowVariants` banded rows with the sessions glyph and
`AdeTaskStatus`; task header sits in `ColourBand`; session rows use `AdeSessionHead`; timeline events are `AdeRow`
with `eventIcon` lead and `Badge`s; every section heading takes the desktop `px-1.5 pt-3` inset. Overdue count uses
`text-warn` (guard U114 bars `text-tone-*` off the plan board); U124 exempts `PhoneTaskRow.vue` like `AdeTaskCard.vue`.
Guard U216 bars `BAND` in `frontend/mobile`; `primitives.md` row and `mobile.md` bullet added; four dead i18n keys
removed. Left out (owner flips in the plan): Appearance settings on the phone, branch rows on a core split from
`AdeBranchRow`, screen title bar look. Kept different: touch size, 16px inputs, safe areas, tab bar, wrapping, sticky
day head. `tabs.spec.ts` band assertion moved from the link to the card head; `consistency.spec.ts` and
`mobile-plan-order.spec.ts` extended. Checks: typecheck, lint (incl. `lint:rules`), `lint:dead`, `lint:dup` (within
baseline), `lint:cycles`, whole `mobile-ios` project (110 pass), unit `mobile-plan-order`, desktop `visual`
`ade-plan-days` and `ade-task-tint` (no golden changed), `ui` plan, timeline, last-said, details-list, kira-requests,
consistency, copy-coverage (119 pass).

Review fix: migration `0147_r1_drop_cr_counts`; package `updates` renamed `crsnap`, `ade/updates.go` to `crwatch.go`.

### P934 (Done)

Close by hand. P931 to P933 delivered. One review round (8 findings), all fixed, plus a follow-up removing leftover
`CommentCount` and `Assignees` fields in githost (migration `0147_r1_drop_cr_counts`; package `updates` renamed
`crsnap`, `ade/updates.go` to `crwatch.go`). Non-UI full run skipped at the owner's request.
