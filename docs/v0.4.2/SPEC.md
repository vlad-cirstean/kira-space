# v0.4.2

Chapter v0.4.2 (patch), branch `chapter/v0.4.2`, tag `v0.4.2`. First phase `P931` (highest phase: `P930`, chapter
v0.4.1 close). Starts from `main` at v0.4.1 (`37395fcfd`). Open chapter: owner adds more phases. Do not close it until
the owner says so; the close phase is added then.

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
watcher stays: `ade_tracked_items` keeps `task_id`, `item_key`, `current_json`; `updates.Transitions` feeds `pr.open`,
`pr.merge`, `ci.change` and the base-follow reconcile. A Main tab branch row click does nothing now. Session seen is
untouched. No phone surface existed. `TestTrackedUpdates`, `TestTrackingSettings`, two contracts and two UI specs deleted;
row-actions and github-links specs lose the mark-seen halves; `TestKiraTimeline` contract unchanged. Settings visual PNGs
regenerated here (Inter present). Dedup baseline lowered. Checks: Go build, vet and tests of touched packages, whole
`adeflow` (one load-related timeout in `TestRepoScriptPrepareRun`, passes alone), typecheck, lint, `lint:dead`,
`lint:dead:go`, `lint:dup`, `lint:cycles`; Playwright `ui` row-actions, github-links, timeline, settings specs and mobile
timeline pass.
