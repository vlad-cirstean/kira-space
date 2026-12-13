# v0.3.37

Chapter v0.3.37, branch `chapter/v0.3.37`, tag `v0.3.37`. First phase `P893` (highest phase: `P892`, chapter
v0.3.36 close). Starts from `main` at v0.3.36 (`9ac31ca4e`).

Owner request 2026-12-13: fix the real `claude` trial findings and every finding not fixed in v0.3.36, then the two
deferred phases. Phases run in table order; P893 first (owner prioritises findings). Independent phases run as
parallel streams per `docs/WORKING_AGREEMENT.md` "Streams".
Owner 2026-12-13: close the chapter itself when its phases are done, no approval step. End sequence: last phase,
non-UI full run in parallel with review round 1, 3 review rounds, close phase, PR.

Owner rule 2026-12-11 (standing): after a chapter PR opens, also watch the post-merge workflows. Only a failed
release is fixed, in a new chapter with its own PR. Any other failing workflow goes to
`docs/architecture/known-open-items.md` for the next chapter.
Owner 2026-12-12 (standing): keep it simple; every plan weighs the simpler, more flexible solution first. Every
user-visible change ships on desktop and mobile; each plan names its phone surface and spec or says why none.

Owner decisions 2026-12-13: one orchestrator per task, always. Plain Bash keeps its environment (no scrubbed env or
fake HOME). Scheduled scripts and smart scripts are independent of the agent module and unchanged. The review
comment listing shows a refresh indicator; it does not force the freshest branch tip. No trail display of actual
paths. The compaction reminder gains orchestrator guidance.

| # | Phase | Status |
|---|-------|--------|
| P893: Findings bundle | One phase for every fix item. (A) Real `claude` trial findings (history v0.3.36 P891): F3 medium, a fresh orchestrator is not told where playbooks live; F1 `Build` rejected as an agent name, retried; F2 no `state` links action, `links.yaml` hand-edited; F4 `StepsText` shows unticked substeps; F5 and F6 the agent hand-wrote handovers and `draft-step.md`; G3, G6, G7 unexercised; 2 permission-dialog texts uncaptured; confirm the quiescence fix (`trialQuiescent` skips SubagentStop) with a paid run; paid details-bench round (only arm T registered). Real `claude` runs on Sonnet only, caps per `DEV_ENVIRONMENT.md`. (B) Review findings: round-1 N2 `currentStepIDOf` re-reads every child task's whole timeline; the round-3 fixes get a review; review comment listing reads a cached branch tip (`RepoEntry.Refs`), so a comment right after an outside commit reads "stale": add a refresh indicator, do not force the freshest tip; the 6-restart cap (`maxRestartsSinceStart`) gets a test (needs clock control in the flow harness); the compaction reminder `space.compact.reminder` gains orchestrator guidance (playbooks, `steps.set`, `agent.spawn`); `space.rule.finish` names status "done" for `step.finish`, align with the free-text status rule. (C) Chapter gaps: verify the 4 locally recorded visual baselines (`plan-branches-review`, `plan-branches-pending`, `plan-branch-plain-tip`, `ade-plan-card-repo-chips`) against the CI artifact; root-cause the flakes `ade-v2-workflow-playbooks.spec.ts:32` and `ade-v2-details-files.spec.ts:82`; drop the stale `mockRuntime.ts` `adeTaskReviewAgent` mapping; check step-marker contrast in the light theme; lower the `lint:dup` baseline (`bun run lint:dup --update`); note which mobile Playwright and real-container suites run only in CI. | Done |
| P894: Kira sync reminder | Owner 2026-12-13: an end-of-turn reminder from Kira so the agent keeps Kira's state in sync (steps, status, notes, handover) before it stops. Plan inventories the stop gate (`ade.stop.gate`), the compaction reminder and the hook endpoint (`internal/harness/hookhttp`) and extends them rather than adding a parallel mechanism; one prompt source through `space.rule.*`; no loop, once per stop. Desktop and mobile surface named in the plan. Tests: flow plus UI spec on a shared contract where UI changes; real `claude` row for the hook. | Done |
| P895: Task panel layout | Owner 2026-12-13: Links move to the Main tab; the Details tab becomes Activity and holds the notes, proof and timeline; "Added branch" timeline events are hidden by default behind "Show all"; the phone `TaskScreen` follows the same layout. Tests: UI spec and phone spec on a shared contract; screenshots re-recorded from the CI artifact. | Done |
| P896: Close the chapter | Per root `CLAUDE.md` "Closing a chapter": mark this row Done and write its Result, append the `<!-- chapter v0.3.37 -->` history block, `git rm -r docs/v0.3.37/`, push, open the PR. Done by one Sonnet implementer, no plan. | Done |

### P893 Result

12 commits. Agent: a refused name gets `Try "build".` and a several-worktree spawn names `worktree`; `space.rule.playbooks` tells a fresh orchestrator where playbooks live, at start and in `space.compact.reminder` (which also gains orchestrator guidance); `space.rule.finish` names the `step.finish` values; `railList` closes unticked substeps under a finished step; `EventsOf` batches child step lookups; a Spinner shows while the review comment list refreshes (cached tip kept); `WithTaskClock` and a test cover the 6-restart cap; the trial report captures permission-dialog texts; the stale review-agent surface (`adeTaskReviewAgent`, `ReviewAgent*`) is deleted; two flakes hardened (neither reproduced in 30-40 runs); `lint:dup` baseline lowered; `DEV_ENVIRONMENT.md` corrected (mobile Playwright, e2e-real, `test:flows:complete` run in no CI job). Paid runs on Sonnet: trial 0.41 USD (34 calls, one refused `agent.spawn` "Build" now fixed, no new findings), prompt registry row 0.12 USD, `test:claude:db` 1.16 USD. Defaults: F2 (no `state` links action), F5 and F6 (model behaviour, recorded by the trial) and G7 (texts read clear) left without code; details-bench round skipped; no new CI jobs; the 4 visual baselines equal PR #69's CI artifact, no change; step-marker contrast recorded as numbers (dark theme only).

### P894 Result

2 commits after rebase. The orchestrator's stop gets `ade.stop.sync` once per stop when a forwarded finish has no `step.decide`, or the newest `status.set` is older than the current step; both facts come from the one `timelineOf` read. New fragment `space.rule.stopAgain`; prompt budget total 18328 (chapter side 18590). Flow `TestSyncReminder` (contract `ade-stop-gate` keys `Sync#status`, `Sync#decide`); real `claude` rows `TestAdeStopGate` and `TestAdeSyncReminder` pass (0.15 USD). Defaults: git-drift reminders left out (contradict `space.rule.rebaseBase`, need git checks in the 2 s hook, would be Kira judging); no UI, no phone surface.

### P895 Result

7 commits. The task Details tab is Activity (`AdeActivityTab.vue`, `ade-panel-tab-activity`); Links sit at the end of the Main tab (archived tasks show them read-only at the top of Activity); "Added branch" events hide behind a Show all toggle (key `kira.ade.details.showAll`, off by default); phone `TaskScreen` shows an Activity section (notes, timeline) after script runs. Shared contract `tests/support/taskLayout.ts`; 30 desktop `ui` and 12 mobile specs pass. Defaults: no phone links section (the phone cannot read links), no new i18n key. Visual baselines stale (links strip, `links-wide-details`, `task-tint-details`, `ade-details-head`, site shots): re-recorded from the CI artifact `playwright-report-visual`, never locally.

### P896 Result

Close by hand: history block appended to `docs/history/07-v0.3.15.md`, `docs/v0.3.37/` removed. Review: 3 Opus rounds, all fixed (round 1: 2 important, 4 nit; round 2: 1 important, 3 nit; round 3: 1 important, 3 nit). Chapter-end non-UI full run (Go with `-race` on all packages, adeflow as CI shards, typecheck, lint ratchets, audits, `test:unit` 1994, flows) green after 4 fixes. UI, visual, mobile and real-container suites run in PR CI only.
