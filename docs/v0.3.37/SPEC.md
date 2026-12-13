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
| P893: Findings bundle | One phase for every fix item. (A) Real `claude` trial findings (history v0.3.36 P891): F3 medium, a fresh orchestrator is not told where playbooks live; F1 `Build` rejected as an agent name, retried; F2 no `state` links action, `links.yaml` hand-edited; F4 `StepsText` shows unticked substeps; F5 and F6 the agent hand-wrote handovers and `draft-step.md`; G3, G6, G7 unexercised; 2 permission-dialog texts uncaptured; confirm the quiescence fix (`trialQuiescent` skips SubagentStop) with a paid run; paid details-bench round (only arm T registered). Real `claude` runs on Sonnet only, caps per `DEV_ENVIRONMENT.md`. (B) Review findings: round-1 N2 `currentStepIDOf` re-reads every child task's whole timeline; the round-3 fixes get a review; review comment listing reads a cached branch tip (`RepoEntry.Refs`), so a comment right after an outside commit reads "stale": add a refresh indicator, do not force the freshest tip; the 6-restart cap (`maxRestartsSinceStart`) gets a test (needs clock control in the flow harness); the compaction reminder `space.compact.reminder` gains orchestrator guidance (playbooks, `steps.set`, `agent.spawn`); `space.rule.finish` names status "done" for `step.finish`, align with the free-text status rule. (C) Chapter gaps: verify the 4 locally recorded visual baselines (`plan-branches-review`, `plan-branches-pending`, `plan-branch-plain-tip`, `ade-plan-card-repo-chips`) against the CI artifact; root-cause the flakes `ade-v2-workflow-playbooks.spec.ts:32` and `ade-v2-details-files.spec.ts:82`; drop the stale `mockRuntime.ts` `adeTaskReviewAgent` mapping; check step-marker contrast in the light theme; lower the `lint:dup` baseline (`bun run lint:dup --update`); note which mobile Playwright and real-container suites run only in CI. | Pending |
| P894: Kira sync reminder | Owner 2026-12-13: an end-of-turn reminder from Kira so the agent keeps Kira's state in sync (steps, status, notes, handover) before it stops. Plan inventories the stop gate (`ade.stop.gate`), the compaction reminder and the hook endpoint (`internal/harness/hookhttp`) and extends them rather than adding a parallel mechanism; one prompt source through `space.rule.*`; no loop, once per stop. Desktop and mobile surface named in the plan. Tests: flow plus UI spec on a shared contract where UI changes; real `claude` row for the hook. | Pending |
| P895: Task panel layout | Owner 2026-12-13: Links move to the Main tab; the Details tab becomes Activity and holds the notes, proof and timeline; "Added branch" timeline events are hidden by default behind "Show all"; the phone `TaskScreen` follows the same layout. Tests: UI spec and phone spec on a shared contract; screenshots re-recorded from the CI artifact. | Pending |
