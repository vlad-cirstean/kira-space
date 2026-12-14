# v0.3.38 code review round 2

Base commit `cd8fed311` (v0.3.37, chapter start). Diff `cd8fed311..64ad364b4`: P897, P898 and round 1 fixer
commits `10858a236`, `96cfa7d45`, `a0a5c23b2`, `30db4cd9e`, `64ad364b4`. Round 1 findings re-checked; fixes hold.

Backend (`StartTask`, `launchOnBranchLocked`, `takeOverCwd` host path, mailbox, restart cap, phone route) found
clean: task lock covers the whole check-and-prepare, `checkSingleOrchestrator` sees pending task-level intents,
`withWaitingMail` and `pasteMail` key on `orchestratorSession` only (no branch), `resetRestarts` runs on both start
paths, `superviseCrash` and Take over run on `rec.Cwd` with `BranchID ''`, archived tasks fail in `loadTaskCtx`.

## R2-1 (important) Start never gives the keyboard to the new terminal

- Where: `apps/kira-space/frontend/src/ade/v2/state/adeBoardUi.ts:49`, reached from
  `apps/kira-space/frontend/src/ade/v2/sessions/useAgentStart.ts:36` (`startTask` passes `branchId ''`).
- Defect: `openSession` requests focus with `e.branchId ?? e.taskId`. `''` is not nullish, so the request is
  `requestAgentFocus('')`. The task panel's `AdeSessionsTab` takes focus only for `scope = props.branchId ?? taskId`
  (its `takeAgentFocus(taskId)` never matches `''`).
- Failure: user clicks Start on the card or panel header. Terminal opens in the task Sessions tab but the keyboard
  stays on the button; typing goes nowhere. The old Start (`startFirst`, branch scope) focused the terminal, and
  `ade-v2-sessions.spec.ts` asserts focus for the branch case only. Same miss for a phone Start (window event
  carries `branchId ""`) and the existing `AdeOriginSession` call.
- Fix: `tabs.requestAgentFocus(e.branchId || e.taskId)`; add the task-level case to the focus spec (or to
  `ade-v2-task-start.spec.ts`).

## R2-2 (important) Card and shelf status button hides the wait from assistive tech

- Where: `apps/kira-space/frontend/src/ade/v2/plan/AdeStatusEdit.vue:56`.
- Defect: the trigger button keeps `aria-label="Status: {card.status.text}"`, while its visible content is now
  `AdeTaskStatus`, which shows the top wait (`CI failed`, `Request queued`, ...) in place of the text. The label
  overrides the content and the waits tooltip is hover-only.
- Failure: a task with failed CI shows `CI failed` on the card; a screen reader announces `Status: new`. Before
  P898 the wait chips were separate elements with readable text, so waits on Plan cards and shelf rows are now
  invisible to assistive tech, and the accessible name no longer contains the visible label.
- Fix: build the label from what the chip shows, e.g. `value: top wait label || status text`, plus the wait list
  (or drop `aria-label` and let the content name the button, with the edit hint in `aria-description`).

## R2-3 (nit) Vacuous assertions on removed elements

- Where: `apps/kira-space/tests/mobile/orchestrator.spec.ts:38`, `:49`, `:66`;
  `apps/kira-space/tests/ui/ade-v2-kira-requests.spec.ts:84`.
- Defect: `[data-kind="orchestrator down"]` and `ade-orchestrator-state` toHaveCount(0). P898 removed the kind
  and the testid, so these lines can never fail.
- Failure: none at runtime; they read as coverage that does not exist.
- Fix: delete them; the neighbouring `ade-task-status` `data-kind` assertions already pin the chip.

## R2-4 (nit) Agent indicator state mapping kept twice

- Where: `apps/kira-space/frontend/src/ade/v2/plan/AdeTaskSessions.vue:26` (`tip()` and the icon `v-if` chain)
  and `apps/kira-space/frontend/mobile/components/PhoneSessionsMark.vue:10` (`TIP` map and its chain).
- Defect: both map `TaskSessionState` to tooltip key and activity glyph; P898 added `idle` to each by hand.
- Failure: the next state change has to be made twice, and the two already differ in shape (function vs map).
- Fix: export the state-to-key and state-to-`ActivityKind` maps from `board/taskSessions.ts` and use them in both.
