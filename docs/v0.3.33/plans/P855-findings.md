# P855 ADE review findings: agent tools and automation

Base commit: `85c17560050201c4697835543bf2da12c5cc85e2`.

Scope covers these areas:

- `ade/agenttools.go`, plus the agents and toolnames tests.
- `internal/agentmcp`: state, create_task, orchestrator, details, Space tools, grants, persistence.
- `internal/mcpcall`.
- dbmcp, proof and dbaudit as ADE uses them.
- smartstep, automation, scheduler, confirm, `internal/scriptruns`, `internal/scripts`.
- `ade/orchestrator.go` and setup.
- detailsmcp and detailsprompt.
- llmprompts as it feeds agents.
- services.
- Frontend `frontend/src/ade/v2/{agents,automation,services}`, plus `panel/AdeRunOutcome.vue` for Copy for agent.

This review excludes the P851, P852 and P853 findings: script placeholder injection, hook token binding and queue cycles.

## Findings

### P855-01 (important): approving a proof review is not bound to the revision the user saw

- Dimension: security, correctness.
- Where:
  - `internal/proof/service.go:67-72` (`reviewOwner.Answer`).
  - `internal/proof/service.go:362-375` (`AcceptEdit`).
  - `apps/kira-space/internal/ade/proof.go:94-95`.
  - `apps/kira-space/internal/taskfiles/proofunit.go:699-719` (`AcceptProofFiles`).
- What:
  - The review item id is `reviewID(sessionID)`, which stays the same across revisions.
  - The payload carries `Revision`, but no code checks it.
  - An answer holds only `{Approve, Options}`, and `Queue.Put` replaces the item in place (`internal/approvals/queue.go:132-192`).
  - `AcceptProofFiles` accepts whatever `r.SHA256` is pending when the answer arrives.
- Failure: the user has rev N open in the dialog. The agent resubmits rev N+1 under the same item id. Approve then accepts N+1, bytes the user never saw. A misbehaving agent can use this to slip in an edit after the user starts reading.
- Fix: send the shown revision or content hash in the answer `Options` and refuse a mismatch. Alternatively, put the revision in the item id so a resubmit opens a new item and stales the old answer.

### P855-02 (moderate): a scheduled or "Run now" start skips `startMu`, so duplicate concurrent runs are possible

- Dimension: correctness.
- Where:
  - `internal/scriptruns/confirm.go:60-78` (`RunScheduleNow`).
  - `internal/scriptruns/scheduler.go:229-257` (`fireScript`).
  - The manual path: `internal/scriptruns/preview.go:371-398` (`Start`).
  - The insert: `internal/scriptruns/headless.go:63-68`.
- What:
  - `Start` holds `startMu` and re-checks `Runs.Running(script, task, branch)`.
  - The schedule paths check only `Active(script)`, take no lock, and then insert unconditionally through `newRun`.
  - The check and the insert can interleave.
- Failure: any of these starts the same script twice at once, writing to the same worktree and producing two rows:
  - a double click on "Run now";
  - the cron firing while a manual `Start` of the same script is in flight;
  - "Run now" racing the cron tick.
- Fix: route schedule starts through the same `startMu` critical section, with one shared "already running" predicate, and re-check after the lock.

### P855-03 (moderate): concurrent `finish_step` calls run their side effects before the one-shot guard

- Dimension: correctness.
- Where: `internal/agentmcp/mcp.go:398-416` (`finishRun`).
- What:
  - `SubmitForFinish` submits details or proof files and raises the handover prompt.
  - It runs before `markFinished`.
  - Only `markFinished` serializes the call.
- Failure:
  - The agent issues two parallel `finish_step` calls, which agents do when they batch tool calls.
  - Both calls submit, and both raise prompts or create pending items.
  - Only one call is recorded as the finish. The other gets `stepFinished`, but its submit has already taken effect, leaving a stray prompt or a second submitted revision.
- Fix: claim the one-shot slot (a CAS on the token) before `SubmitForFinish`, and release it if the submit refuses or fails.

### P855-04 (moderate): an orchestrator's create_task has no cap on pending requests

- Dimension: performance, abuse.
- Where:
  - `apps/kira-space/internal/ade/taskcreate.go:190-227` (`SpawnTask`).
  - `apps/kira-space/internal/ade/taskcreate.go:151-186` (`openTaskRequest`).
- What:
  - Each call is bounded on its own: title 200 runes, 10 repos, brief 16 KiB.
  - Each call opens its own approval item and waits.
  - Nothing limits how many `taskReqs` one parent holds open.
- Failure:
  - A looping or parallel orchestrator floods the approvals queue and the state file's `pending` list (`statefile.go:657-666`) with dozens of create_task prompts.
  - The user has to dismiss them one by one.
  - Each pending call also keeps a goroutine blocked for the approval wait.
- Fix:
  - Cap open requests per parent, for example a few at once.
  - Refuse more with an agent-fixable message ("wait for pending task requests").

### P855-05 (moderate): the task DB audit list has no limit or retention, and every task's event refetches it

- Dimension: performance.
- Where:
  - `apps/kira-space/internal/repos/dbaudit.go:121` (`ListForTask`).
  - `apps/kira-space/internal/ade/dbaudit.go:26`.
  - Frontend `apps/kira-space/frontend/src/ade/v2/queries.ts:590` (`useTaskDbAudit`).
  - Frontend `apps/kira-space/frontend/src/ade/queries.ts:88-94`.
- What:
  - The backend returns every audit row a task has ever made.
  - The frontend's debounced invalidation drops the whole `dbAuditPrefix` on any task's audit event, not only that task's key.
- Failure: a long-lived task with a chatty DB agent builds up thousands of rows. Every query by any agent then refetches and re-renders the full list for every open task panel.
- Fix:
  - Page the list, or cap it to the newest N with a "load more" control.
  - Invalidate only the key of the task that emitted the event.
  - Consider retention, pruning rows when a task is done or deleted.

### P855-06 (nit): fires missed during sleep or a slow tick disappear without a trace

- Dimension: correctness, performance.
- Where:
  - `internal/scriptruns/scheduler.go:195-200` (`advance`).
  - `internal/scriptruns/scheduler.go:219-259` (`fireScript`, which runs `plan` synchronously on the loop goroutine).
- What:
  - Fires later than `Late` (60s) are advanced past without a skipped row.
  - One slow `plan`, for example a git or worktree check, delays every other script's tick, and those fires can then fall past `Late` too.
- Failure: after the laptop sleeps, or behind a slow plan, a scheduled script silently does not run. The user gets no "skipped" entry that explains the gap.
- Fix:
  - Record one `runoutcome.Skipped` row per script whose fire was dropped as late.
  - Run `fireScript` off the loop goroutine, with a per-script in-flight guard.

### P855-07 (nit): dbmcp `serverFor` fails open to the full DB tool set when git exec is not configured

- Dimension: security (defense in depth).
- Where:
  - `apps/kira-space/internal/dbmcp/server.go:330-340`.
  - `apps/kira-space/internal/dbmcp/exec_tools.go:97` (`gitExecOn`).
  - `apps/kira-space/internal/bridge/dbmcp.go:300-313` (`execConfig` returns nil when `ExecEnv`, `Router` or `OpLog` is nil).
- What: `if scope != ScopeGit || !s.gitExecOn() { return s.server() }`. A `ScopeGit` session that should see only `exec git` gets every DB tool whenever exec wiring is missing.
- Failure: production always wires `LateGit` (`appwire/dbmodule.go:221-222`), so this is latent. A test harness, a future refactor, or a partial startup gives non-`db_mcp` Space sessions full DB access.
- Fix: for `ScopeGit` with git exec off, return an empty-tool server or refuse the session. Never fall back to the full server.

## Handoff

None.

## Checked, no finding

- llmprompts render and bound: `text/template` with data vars, so no template injection from untrusted values.
- agentmcp:
  - The `state` action allow list per toolSet is enforced in `decodeState`.
  - `reviewState` checks comment ids.
  - `checkGrant` and `Register` are fine.
  - Token verify (salted SHA-256), persistence and restore through `tokenauth.Store` are fine.
- Tool-name allow lists:
  - `allowedTools` (`ade/runs.go:846`) adds Space or finish tools, plus orchestrator tools only for an orchestrator's non-smart Space runs.
  - Workflow `allowed_tools` may name a Kira tool, but the server-side grant still gates it.
  - A smart step replaces `AllowedTools` with `Smart.ToolPolicy` plus state and finish_step.
- `DeclareRepos`, `RunGit`, and `CancelOperation` (scoped to the task's own git ops).
- create_task bounds, `planChildTask`, `createChild`, and orchestrator `NextPass` and `movePass`.
- Details edits: `detailsmcp.go` `FinishSession`, `finishDraft`, and `detailsprompt.go`.
- Smart step secrets: secrets stay out of the prompt, secret params go to env only, and output is masked (`scriptref.go`, runs masker).
- Automation `Context`, `branchContext`, `busyLocked`, `ClaimWorktree` and `SandboxTarget`. Worktree removal is guarded against background runs through `checkNoBackgroundRun`.
- `ConfirmAccept` is race-safe through the conditional `BeginWaiting` UPDATE.
- `smart_run.go` `launchSmart`: the grant has `Space` only with a task, and the `maxSmartRuns` cap holds.
- dbaudit recorder redaction and size caps.
- Continue in terminal (`resumeRunInTUI`): runs under the task mutex, re-checks resumability and clears the resume spec, so no double resume.
- Copy for agent (`outcomeText.ts`): copies only the outcome fields already shown, and the backend has capped them.
- services (`ade/services.go`, `requiredServices.ts`) and the frontend automation composables (`useRunAutomation`, `useChipRuns` shared query, `automationRuns`, `smartStepBody`).
- `useAgentFileEditor` uses a hash-guarded save.

## Coverage

Backend:

- `internal/agentmcp`:
  - `mcp.go`
  - `state.go`
  - `orchestrator.go`
  - `space.go`
  - `tools.go`
  - `persist.go`
  - `result.go`
- `internal/tokenauth`
- `internal/approvals/queue.go`
- `internal/proof/service.go`
- `internal/llmprompts`: `render.go` and `bound.go`
- `internal/harness/mcp.go`
- `internal/scripts`: `smart.go` (`validSmart` and `ToolPolicy`) and `mcpaccess.go`
- `internal/scriptruns`:
  - `scheduler.go`
  - `schedule.go`
  - `confirm.go`
  - `preview.go`
  - `headless.go`
  - `smart_run.go`
  - `resume.go`, reached through codegraph
- `internal/runoutcome/outcome.go`
- `apps/kira-space/internal/ade`:
  - `taskcreate.go`
  - `orchestrator.go`
  - `agenttools.go`
  - `detailsmcp.go`
  - `detailsprompt.go`
  - `worktreeremove.go`
  - `smartstep.go`
  - `scriptref.go`
  - `runs.go` (`allowedTools` and `superviseAgent`)
  - `automation.go`
  - `dbmcp.go`
  - `dbaudit.go`
  - `proof.go`
  - `services.go`
  - `restore.go`
  - `statefile.go`
- `apps/kira-space/internal/adeflow/parse.go` (`allowed_tools`)
- `apps/kira-space/internal/dbmcp`: `server.go`, `sessions.go` and `exec_tools.go`
- `apps/kira-space/internal/dbaudit/recorder.go`
- `apps/kira-space/internal/repos/dbaudit.go`
- `apps/kira-space/internal/taskfiles/proofunit.go`
- `apps/kira-space/internal/execcmd/record.go`

Frontend:

- `ade/v2/agents`: `useAgentFileEditor.ts`, `AdeAgentsPage` and `adeAgentsUi` store
- `ade/v2/automation`:
  - `useRunAutomation.ts`
  - `useChipRuns.ts`
  - `automationRuns.ts`
  - `smartStepBody.ts`
  - `automationItems`
- `ade/v2/services/requiredServices.ts`
- `ade/v2/panel`: `AdeRunOutcome.vue` and `outcomeText.ts`
- `ade/v2/queries.ts` and `ade/queries.ts` (dbaudit invalidation)
