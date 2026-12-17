# v0.3.39 code review round 1

Base `78aa9e3ab` (v0.3.38, `origin/main`), tip `fe097fb0c`. Scope: full diff, P900 to P903. Reviewer: Opus.
Discovery: `codegraph_explore` (index is the main checkout's, stale for this worktree; confirmed with Read and
`git grep`), `docs/architecture/primitives.md`, `scripts/dedup/families.ts`.

7 findings: 4 important, 3 nits.

## Important

### R1. `lint:dup` is red at tip: `ts.test` 14820 against baseline 14767

- Where: `scripts/dedup/baseline.json` (`ts.test`); sources in changed specs, see R5.
- Defect: `bun run lint:dup` exits 1. Base `78aa9e3ab` measures `ts.test` 14747, tip 14820: the chapter adds 73
  cloned test lines. No other metric moved.
- Failure: `.githooks/pre-push:51,88` runs `lint:dup`; the chapter push and the close fail. The ratchet never
  raises, so the fix is removing clones (R5), not a baseline edit.
- Baseline lowering: none available. `lint:dup` has no metric below its baseline. `lint:dead:go`
  (`scripts/checks/baselines/deadgo.json`) has empty `metrics` and reports `within baseline` with no
  `lower baseline` hint; nothing to lower. The P901 Result line "have lower-able slack" is wrong; drop it.

### R2. Replayed usage readings overwrite newer ones (no staleness guard)

- Where: `apps/kira-space/internal/agentusage/agentusage.go:77` `Ingest`; feed `internal/harness/hooks.go:177`
  `accept` via `Hooks.Deliver` from the runner relay replay (`agentrunner/host.go` `backend.hook`).
- Defect: P900 made `KiraUsage` a journaled hook. After a desktop restart each runner session replays its
  unacked records, session by session. `Ingest` takes any changed window as newest; the reading carries no time.
- Failure: desktop closed 3 h; agent A went idle 2 h ago, agent B kept working. Replay delivers B's readings,
  then A's (2 h old). The stored 5h window becomes A's: lower percent, or, if the window rolled over, an expired
  `ResetsAt` that `Get` drops, so the widget shows `7d` only: the P900 symptom, until a live agent's status line
  next posts. Before P900 only live readings arrived, so arrival order matched time.
- Fix direction: keep a window only when its `ResetsAt` is not older than the stored one; same `ResetsAt`, keep
  the higher `UsedPercent`. Cover in `TestUsageAfterRestart` with two sessions.

### R3. Running-state tooltip and count count open agents, not running ones

- Where: `apps/kira-space/frontend/src/ade/v2/plan/AdeTaskSessions.vue:27`,
  `mobile/components/PhoneSessionsMark.vue` (`count: props.sessions.open`),
  `src/ade/v2/AdeTaskSessionsGlyph.vue:11-14`, contract `tests/support/taskAgentState.ts:53-58`.
- Defect: `state: 'running'` uses `sessionsRunning.tooltip` ("{count} agents working") with
  `count = open` (every live session). The shared contract asserts it: one working plus one idle reads
  "2 agents working" with "2" beside the working dot.
- Failure: the owner asked P903 to correct the tooltips; the card, shelf row and phone say two agents work
  when one does. Fix: carry a `working` count in `TaskSessions` for the running state (tip and count), or
  word the tip "{working} working, {open} open"; update the contract row.

### R4. N25 is bypassable on the channels it targets

- Where: `scripts/check-conventions.ts:1481-1510` (`AGENT_BLOCK_ALLOW`, `N25_PATTERNS`).
- Defects:
  1. Whole-file allow on hub files. `apps/kira-space/internal/ade/tracker.go` is allowed for one pass-through
     line (`:440`, `DisallowedTools: args.DisallowedTools`); any new deny written anywhere in that file passes.
     `internal/harness/claude/hooks/http.go` is allowed for the `Stop` reminder; a new `PreToolUse`
     `"permissionDecision"` or `"decision": "block"` answer, the exact hook-refusal channel, passes there too.
     Same for `claude/interactive.go` and `headless.go`.
  2. OpenCode is unguarded. Its rules are `ruleEntry{pattern, "deny"}` and `translateRules(x, "deny")`
     (`internal/harness/opencode/tools.go:164-165,236,242`, `interactive.go:104`); no pattern matches a bare
     `"deny"` action, and no opencode file is listed, so a Kira-built `{"bash", "deny"}` in any OpenCode file
     passes. The spec row names "OpenCode/other harnesses".
  3. Flag spellings missed: `"--disallowed-tools"` (the CLI's kebab alias) and `"--tools"` (narrows built-ins)
     match no pattern.
- Failure: a later planner re-adds a Kira block through tracker.go, http.go or OpenCode with green lint; the
  P901 root cause (rule enforced only by narrow checks) repeats.
- Fix direction: allow by path plus line pattern (the exact pass-through or reminder expression) instead of
  whole files; add `"deny"` rule-entry and `translateRules\(.*"deny"\)` patterns with the OpenCode owner-set
  renderers allowed by line; add `--disallowed-tools` and `"--tools"`; extend the N25 spec with each bypass.

## Nits

### R5. Spec helpers duplicated (drives R1)

- `apps/kira-space/tests/ui/ade-v2-archive.spec.ts:18` `selectCart` re-implements
  `tests/ui/support/adeV2.ts` `selectTask(page, 'T_cart')`, and repeats the first statement of `openArchive`
  (`:10`). Use `selectTask`.
- `ade-v2-session-status.spec.ts:140` `expectMark` and the loop body of `tests/mobile/status.spec.ts`
  ("the task agent indicator follows the shared table") assert the same five things; export one
  `expectAgentMark(locator, case)` from `tests/support/taskAgentState.ts`.
- Bounding-box order checks in `ade-v2-archive.spec.ts:61-64` and `ade-v2-task-start.spec.ts:84-91` repeat;
  the task-start test already orders Start, Archive, Files, more, so the archive test's x check is redundant.
- `HEAD_AIM` removal left 24 inline `.locator(...ade-card-head).click()` copies that jscpd now pairs
  (`ade-v2-automations.spec.ts`, `ade-v2-plan.spec.ts`, `ade-v2-panel-tabs.spec.ts`, `copy-coverage.spec.ts`);
  route them through `selectTask` where the spec only selects a task.

### R6. Usage bypasses the Stop drain; throttle stamps never removed

- `internal/harness/hooks.go:201-210`: `Deliver` documents "dropped once Stop ran", but `accept` sends a
  `KiraUsage` to `OnUsage` with `q == nil` too, so a relay replay during shutdown still writes the usage file.
  Return early when `q == nil`, or fix the comment.
- `internal/harness/claude/hooks/shim.go:28`: one stamp file per terminal id in
  `${TMPDIR:-/tmp}/kira-usage-<uid>/` is never deleted (the old stamps lived in the listener dir, removed at
  Close). Unsandboxed agents accumulate one small file per terminal until reboot. Prune with `PruneSettings`'
  keep list, or accept and note it.

### R7. Stale doc line

- `docs/architecture/runner.md:168`: `TestAgentMCPSurvivesRestart` "... `PermissionRequest` denied promptly".
  The test now checks a `Stop` fails open with `{}` and a `PermissionRequest` gets no deny. Reword.
- Other checked doc lines are current: Start on card (`ade-board.md:49`, `ade.md:162,203`, `mobile.md`),
  idle/finished indicator (`ade-board.md:73`), `KIRA_AGENT_STATUSLINE_*` (`DEV_ENVIRONMENT.md:1063`,
  `ade-agents.md:131`), i18n `sessionsIdle`, `sessionsFinished`, `sourceRun` (gone, no callers).

## Dimensions with no finding

- KiraUsage stays non-decision: not in `decisionEvents` (`internal/runner/daemon/hooks.go:43`), not
  `Answerable`, routed before the tracker lane. Correct.
- Leftover Kira-originated blocks: none found. Remaining denies are owner-set (`settings.yaml`, owner files),
  owner-picked sandbox (`SandboxDenies`, Seatbelt), or isolated smart scripts (OpenCode `permissionDoc` has one
  caller, `scriptruns/smart_run.go:255`, always `Isolated`). Runner `PermissionRequest` path is gone.
- Performance: one durable journal append per agent per 30 s for usage; acceptable.
- Indicator mapping (none, open, input, running, unseen) matches the owner's meaning apart from R3; phone
  parity holds (shared `AdeTaskSessionsGlyph`).
