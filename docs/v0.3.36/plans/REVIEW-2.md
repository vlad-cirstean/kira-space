# v0.3.36 code review, round 2

Base `134d6114f` (v0.3.35 on `main`). Reviewed tip `4baaed1c5` (`chapter/v0.3.36`). Scope: full diff
`134d6114f..4baaed1c5`, round-1 fix commits (`b04efb5ff..5fcc0f393`) and full-run fix commits
(`902ddf01b`, `aaf9a128e`, `5dcf0168b`, `51cd76f17`, `88ba9e1f7`) first, then the rest again.

Dimensions: (1) architecture, structure, security; (2) functional correctness; (3) performance;
(4) duplication.

## Round-1 fixes checked

- I1 clone sandbox (`04f3171b7`): fixed. Clones moved to `<FilesDir>/.clones/<task>`, outside every
  write grant; the sandbox grants it read only; `runLoose` pins `core.sshCommand` and
  `GIT_ALLOW_PROTOCOL` for every clone-site verb. Linked worktree gitdir files (`commondir`,
  `config.worktree`, `gitdir`) were already write-protected (`agentsandbox/profile.go:266-269`).
  Watchers skip the dot folder. One residual gap, N4 below.
- I2 compaction (`bdf391c4f`): fixed for Claude (`source: compact` decoded in
  `claude/hooks/http.go:163`) and OpenCode (`session.compacting` decodes to `Source: "compact"`).
  Tracker test covers busy-turn keep and resume delivery.
- I3 ownStep (`32a44df82`): fixed for the omitted-name path, the stop gate and `steps.set`. Residual,
  N1 below.
- I4 restart window (`5fcc0f393`): fixed for the crash-after-one-turn loop. Residual, N2 below.
- I5 docs (`448ae65b7`): mostly fixed. Stale lines remain, N5 below.
- N8 model/effort: migration 0136, model, repo, testdata `schema.sql` and hand-edited
  `kiraschema_gen.go` agree (`go test ./apps/kira-space/internal/storage -run Schema` passes);
  Take over and supervised restart pass `rec.Model`, `rec.Effort`.
- N1, N4, N5, N6, N7, N9: fixed as claimed.
- Full-run fixes: `5dcf0168b` supersedes `aaf9a128e` correctly (only a signal death after cancel
  becomes cancelled). `88ba9e1f7` `leaving` flag: correct for its one caller (quit,
  `livework.StopRunners`); an error return after the link already dropped leaves the client closed,
  harmless at quit. `51cd76f17`, `902ddf01b`: no defect.

## Important

### I1. Every unnamed TUI session is an orchestrator: a task can run several

- Where: `apps/kira-space/internal/ade/mailbox.go:31` (`orchestratorSession`),
  `apps/kira-space/internal/ade/launches.go:459-499` (`startBranch`), `:537` (`roleOf`),
  `apps/kira-space/internal/ade/supervise.go:89-94`;
  `apps/kira-space/frontend/src/ade/v2/board/taskLaunch.ts:39-42` (gate per branch only).
- Defect: the orchestrator is "a TUI record with no name". Start and Start ad hoc launch one unnamed
  session per branch, gated only by "no TUI on this branch". A task with two branches runs two
  orchestrators, each with `agent.spawn`, `step.decide` and the orchestrator mailbox.
- Failure: task with `api` and `web` branches, orchestrator running in `api`. The user clicks Start
  on `web`. Kira requests and review sends to `orchestrator` go to whichever session idles first
  (`pasteMail` marks them delivered, the other never sees them); both can `steps.set` and
  `step.enter`; if the `api` session crashes, `superviseCrash` sees the `web` session as "the user
  already started another" and never restarts or asks the user; the board shows Live from either.
- Fix: one orchestrator per task. In `startBranch` (under the task lock) refuse when
  `runningTUI` holds an unnamed session of the task or a pending unnamed intent exists for it
  ("the orchestrator is already running in <branch>; open it"), or launch the second session as a
  named step agent. Gate the board's Start the same way (`launchTargets` takes a task-level
  orchestrator flag). Flow test: second Start on another branch is refused.
- Dimension: 1, 2.

### I2. A refused duplicate Kira request still rewrites the branch base

- Where: `apps/kira-space/internal/ade/ask.go:51` (`storeRebaseBase`) before `:58` (`openRequest`).
- Defect: `AskOrchestrator` stores the new base (`SetBranchBase` with `base_pending_from`) or the
  queue target (`SetQueuedAfter`) first, then refuses with "the orchestrator already has this
  request" when one of the same kind is undelivered.
- Failure: Change base onto `dev` is queued while the orchestrator is busy. The user then picks
  `release`. Kira records base `release` and answers an error; the orchestrator later receives the
  queued text "change the base of X onto dev" and rebases onto `dev`, while Kira's row says
  `release` (wrong ahead/behind, wrong drift, wrong PR base).
- Fix: run `openRequest` before `storeRebaseBase` (both under the task lock already). Or, if a newer
  request should win, replace the undelivered message's text instead of refusing. Flow test in
  `kirarequest_test.go`: second change-base while the first is queued leaves the stored base
  unchanged.
- Dimension: 2.

## Nit

### N1. A named step agent can still finish the orchestrator's current step by name

- Where: `apps/kira-space/internal/ade/timelineactions.go:327` (`finishName`).
- Defect: `name != own && name != v.current` admits `name == v.current`. The error text says "name
  must be your own step".
- Failure: `build` owns `Build`; the orchestrator has entered `Test`. `build` calls
  `step.finish {name: Test, outcome: done}`: `Test` closes, `current` clears, and no finish is
  forwarded (the stop gate forwards `Build` only).
- Fix: for a named session accept only `own`; keep the `v.current` fallback for unnamed non-
  orchestrator callers only.
- Dimension: 2.

### N2. Restart budget: Take over never clears it; slow crash loops stay unbounded

- Where: `apps/kira-space/internal/ade/launches.go:492` (only `startBranch` resets),
  `:139` (`takeOverLocked`), `apps/kira-space/internal/ade/supervise.go:17-60`.
- Defect: (a) the give-up path asks the user to start the orchestrator again, but a Take over
  (resume) keeps the window's count, so the next crash within 30 minutes gives up at once with no
  restart; `StartAdHoc` on any branch resets it, and the reset runs before `launchGate` can fail.
  (b) A crash every 11+ minutes never reaches 3 in 30 minutes: Kira relaunches forever.
- Fix: reset in `takeOverLocked` for an orchestrator record and in `startBranch` only after the
  launch is prepared; add a cap on restarts since the last user start (for example 6) besides the
  window.
- Dimension: 2, 3.

### N3. Rebuilt `ade_tasks` keeps the retired `orchestrator` kind

- Where: `apps/kira-space/internal/storage/migrations/0133_p889_status_text.sql:22`,
  `0135_p889_engine.sql:48`; `docs/architecture/ade.md:192`.
- Defect: 0131 says the CHECK keeps `orchestrator` "until the next ade_tasks rebuild"; 0133 and 0135
  both rebuild it and keep the value. Legacy value survives with no reader.
- Fix: drop `'orchestrator'` from the CHECK in the next `ade_tasks` rebuild (or a new migration
  only if a rebuild is due anyway) and delete the sentence in `ade.md:192`.
- Dimension: 1.

### N4. Clone-site git walks up past the clone folder

- Where: `apps/kira-space/internal/ade/gitintercept.go:254-258` (`gitSite`), `:399-408`
  (`gateCloneSite`), `:776-794` (`runLoose`).
- Defect: any folder `within` the clone root is a clone site, including the root
  `.clones/<task>` itself and non-repo subfolders. Git there discovers the nearest repo upward; no
  `GIT_CEILING_DIRECTORIES` stops it.
- Failure: the user's home is a dotfiles repo. A sandboxed agent calls
  `exec git -C <home>/tasks/.clones/<task> pull`: Kira runs `pull --ff-only` unsandboxed on the
  home repo with the user's credentials; `git log` there reads it to an agent the sandbox denies.
- Fix: accept a clone site only when `p.dir` is `root/NAME` or below and `root/NAME/.git` exists;
  set env `GIT_CEILING_DIRECTORIES=<root>` in `runLoose`.
- Dimension: 1 (security).

### N5. Architecture docs still name removed engine pieces

- Where: `docs/architecture/ade.md:204` ("a TUI record with no run, step, purpose or name": those
  columns are gone since 0135); `docs/architecture/task-files.md:28` (`reviewOrSpace`,
  `review.reply`, review rounds, `TestReviewRoundStateIsSubsetOfSpaceState`, `TestAdeReviewStep`:
  none exist); `docs/architecture/storage.md:30` (hot plans for `ade_runs`: table dropped, test has
  no such pin).
- Fix: reword `ade.md:204` to "a TUI record with no name"; delete the `task-files.md:28` bullet;
  drop the `ade_runs` pins from `storage.md:30`.
- Dimension: 1 (docs claims).

### N6. Workflow validator rule docs have no production reader

- Where: `apps/kira-space/internal/adeflow/docs.go:12-32` (`rules`).
- Defect: `DocModel` now renders the playbooks section only; `rules` (routes, returns, library
  references, review implementer, "status checked when a task runs") is read only by
  `rules_test.go`. Its text describes behaviour that no longer exists.
- Fix: move the rule-to-example table into `rules_test.go` (it indexes the YAML-conversion
  validator's testdata) and delete the doc strings, or delete both if the converter's tests cover
  the validator.
- Dimension: 1.

## Clean

- Performance (3): no new defect beyond N2(b). Board orchestrator state is one query
  (`ListRunningTUI`); statuses, waits and undelivered counts load in bulk
  (`LatestStatuses`, `NeedsYou`, `UndeliveredRequests`).
- Duplication (4): no new copy. `taskfiles.OneLine` replaces `shortText`; `mailText` serves both
  mail paths. Remaining `strings.Join(strings.Fields(` hits (`dbmcp/limits_gate.go`,
  `agentnotify.go`, `scriptruns/restore.go`, `taskfiles/proofmigrate.go`) predate the base; the
  `timeline.go:364` one collapses without a cut, a different recipe.
- Frontend rules: all 58 added or changed `.vue` files are `<script setup lang="ts">` with no
  `<style>` block or Options API; new primitives come from shadcn-vue; mutations go through
  TanStack Query.
- Migrations 0130 to 0136: no data defect found beyond N3; `ade_sessions` rebuild keeps the base's
  `task_id <> ''` rule, so no existing row fails the copy.
