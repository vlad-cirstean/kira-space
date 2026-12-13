# v0.3.37 code review, round 3

Base: `9ac31ca4e` (same base as rounds 1 and 2). Reviewed: `9ac31ca4e..f42e7f4b8`, full diff (P893,
P894, P895, round-1 and round-2 fixes, full-run fixes, SPEC bookkeeping). Round-2 fix commits
(`038b61406..f42e7f4b8`: `21cbb47b7`, `234edecb2`, `a2627f703`) read line by line.

Checked clean: budget.tsv (every touched line lowered or new, none raised against `9ac31ca4e`);
goldens match registry (`go test ./internal/llmprompts ./apps/kira-space/internal/ade` and adeflow
`TestSyncReminder|TestStopGate|TestStepDecisions|TestSubsteps` pass); i18n keys for new prompts
(`adeStopSync`, `spaceRulePlaybooks`, `spaceRuleStopAgain`, `common.activity.label`,
`git.review.comments.refreshing.status`) present, stale `mobile.tabs.activity.label` gone; no
`adeTaskReviewAgent`/`ReviewAgentState`/`opReviewAgent`/`openDetails` left; `closedCount` replaces
both hand-rolled counts; `EventsOf` subset equivalence holds for `current` (only enter, goto, finish,
divergence move it); appwire `TaskNow` nil falls back to `time.Now` in `NewTaskBoard`; Conventional
Commits on every commit; no phase, plan or finding ids in code comments. `closedCount` (package
private), `EventsOf` (repo method), `WithTaskClock` (follows unlisted `WithMobileClock`) and
`tests/support/taskLayout.ts` (follows unlisted `stepsText.ts`) are not shared seams under
`primitives.md` rules; no row needed.

Counts: 1 important, 3 nit.

## 1. important: sync reminder can survive every step.decide

- Where: `apps/kira-space/internal/ade/timeline.go:112-140` (`undecided`), against
  `apps/kira-space/internal/ade/timelineactions.go:194-206` (`latestFinish`).
- Defect: `step.decide` binds `FinishOf` to the newest step-session finish, forwarded or not.
  `undecided` picks the newest *forwarded* finish. The commit's equivalence ("forwarded finishes
  are only step-session finishes") holds one way only: not every step-session finish is forwarded.
  A TUI step finish forwards only at the session's next Stop hook; a finish by a named session on
  the orchestrator's grant never forwards at all (`FinishStep` skips `RoleOrchestrator`).
- Failure: step session finishes Ship (F1), stops, F1 forwarded and delivered. Before any decision
  it finishes Ship again (F2), then its terminal is closed (CloseSession, crash, app quit) before
  the Stop hook. Orchestrator calls `step.decide Ship accept`: decision binds F2. `undecided` still
  sees F1 as newest forwarded, delivered, undecided, so every second orchestrator stop is blocked
  with "Step Ship finished: state step.decide." Another `step.decide` binds F2 again; nothing clears
  it until the task is done. Contradicts `stopgate.go:60` and `docs/architecture/ade.md:216` "each
  clears with one state call". Transient variant in normal flow: decision lands between F2 and the
  step session's stop, so one orchestrator stop is blocked for an already decided step.
- Fix: count a forwarded finish answered when any decision on the same step (`Step`, or `To` for
  `sendBack`) comes after it in event order, instead of matching `FinishOf` to that exact id. Add
  the F1-forwarded, F2-unforwarded, decide case to `TestSyncReminder`.

## 2. nit: filesVarsFor keeps two constant parameters

- Where: `apps/kira-space/internal/ade/detailsprompt.go:10-20`, sole caller
  `apps/kira-space/internal/ade/launches.go:457` (`b.filesVarsFor(tc, "", "")`).
- Defect: `234edecb2` dropped the constant `orchestrator` flag but left `stepID` and `agentID`,
  both always `""`. The doc comment "stepID names a draft file when set" describes a path no caller
  takes.
- Failure: none at runtime; a reader assumes a draft-file launch path exists.
- Fix: drop both parameters (`agentFor("")`, no `Draft`), or note the comment as template-only.
  `FilesVars.Draft` stays for user-edited templates.

## 3. nit: leftover "Details" names for the renamed tab and link strip

- Where: `apps/kira-space/internal/ade/linkclassify.go:123` ("files a link under a Details
  section"), `apps/kira-space/internal/bridge/adewire/wire.go:1521` ("Category is the Details
  section"), `apps/kira-space/frontend/src/studio/proof/ProofDiagram.vue:16` and
  `ProofMarkdown.vue:16` ("(the Details tab)": proofs now sit on Activity).
- Defect: same files' sibling comments were renamed to link strip / Activity in this chapter; these
  were missed.
- Fix: "link strip section" in the Go comments; "(the Activity tab)" in the proof components.

## 4. nit: visual links test titles name the Details tab

- Where: `apps/kira-space/tests/visual/links-redesign.spec.ts:224`, `:242`
  (`links: wide Details tab`, `..., ten pull requests`); file touched by `a46c9912c`.
- Defect: the strip now renders on the Main tab; titles name the old tab.
- Fix: rename titles to "wide Main tab". Keep screenshot names, or regenerate baselines in the same
  commit if renamed.
