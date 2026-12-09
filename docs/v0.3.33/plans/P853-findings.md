# P853 findings: ADE agent launch and sessions

Base commit: `3d90d0c493ea671bee38e214313c37a77aed917e`.

Scope covers these areas, reviewed end to end from bridge entry to agent process and back:

- `launches.go` and the argv, env, MCP and settings composition it drives.
- Sessions, stage sessions and stage settings.
- Tracker, holders, hooks and hook payload handling.
- Restore, recover and resume.
- Idle watch.
- Sandbox: `sandbox.go`, `sandbox_tui.go` and `internal/agentsandbox`.
- `internal/terminal/bound.go`.
- `internal/harness/claude` and `internal/agentcfg`, where they touch launch.
- Frontend `ade/v2/{sessions,context,port}`.
- `bridge`/`adewire` entry points.

Dimensions: (1) architecture and security, (2) correctness and business logic, (3) performance.

## P853-01: Sessions() stats every stopped session's cwd, on every push, to fill a dead field

- Severity: important. Dimension: performance.
- Location: `apps/kira-space/internal/ade/runs.go:2013-2016` (`toWireSession`) and `runs.go:1973-1987` (`Sessions`). Also `apps/kira-space/internal/storage/repos/adesessions.go:72` (`ListTask`) and `apps/kira-space/frontend/src/ade/v2/readSignals.ts` (`onSessions`).
- What:
  - `toWireSession` runs `fileservice.Host().Stat(s.Cwd)` for every stopped row.
  - `ListTask` returns every session row the task ever had, with no limit or filter.
  - The frontend never reads `CwdMissing`. It appears only in `wire.ts:922` and test fixtures (`ade-v2-dialog.spec.ts`).
  - Every `ChannelSessions` push triggers `invalidateQueries(sessionsKey)` with no refetch gate (the board uses `createRefetchGate`), so each push is a full `Sessions()` call.
  - Pushes come from:
    - tracker `OnChange` (hook events, status, background)
    - sandbox denials (`watchDenials` calls `notifySessions` per distinct denial)
    - `MarkSessionSeen`
    - stage moves
- Scenario:
  - A long-lived task has 200 stopped sessions, some on a network or remote host folder.
  - A running agent fires turn hooks and sandbox denials.
  - Each event causes 200 `stat` calls per open window or phone. On a slow mount this blocks the bridge call and stacks up concurrent refetches.
  - This is the handoff from P851.
- Fix:
  - Drop `CwdMissing` from the wire, or compute it lazily only where a UI reads it (restore offer).
  - Add a refetch gate to `onSessions` the way the board has.
  - Consider bounding `ListTask` (recent N plus running).

## P853-02: Compose errors after the intent is consumed leak the launch's grant, MCP config, db grant, app prep, isolation dir and sandbox

- Severity: important. Dimension: correctness and resource.
- Location:
  - `apps/kira-space/internal/ade/tracker.go:571-650` (`Compose`)
  - `internal/terminal/bound.go:154-159` (`Open`)
  - `apps/kira-space/internal/ade/launches.go:527-546` (`bindTUI`, `OnTUIStopped`)
- What:
  - `Compose` deletes `pending[terminalID]` (573-576) before it does any work. These error returns all happen before `live[terminalID]` is set:
    - `ErrCommandMismatch` (595)
    - hook composer error (607-608)
    - `Agent.For` error (614-616)
    - too-long command (620-621)
    - `MarkRunning` error (634-638)
    - `InsertTUI` error (648-649)
  - `bound.Open` handles a `ComposeAgent` error by calling only `releaseAgentLaunch`. `Tracker.Abort` no-ops without a `live` entry, and the deleted intent means `expirePending` finds nothing.
  - So nothing calls `OnStopped(recordID)`. The `tuiGrants[record]` binding set by `prepareWithGrant` keeps everything it registered: the agentmcp grant, the MCP config file, the db MCP grant, the `agentcfg` run files, the hermetic isolation dir and the TUI sandbox hold.
  - `tuiBound(runID)` also stays true for that run.
- Scenario:
  - Launch a step on a remote runner host that is down. The runner's `Compose` returns a host-down error (`apps/kira-space/internal/agentrunner/host.go:189-226`).
  - Every retry mints a new record, and each leaves a live grant token and 0600 files (some holding resolved secrets) in AgentDir until app quit.
  - For a resume launch, the stale binding stays until the next launch of the same record.
- Fix: on any `Compose` error after the intent is consumed, call `releaseExpired([]string{intent.RecordID})`, or have `Open` call an abort keyed on the consumed intent. A deferred `if composeErr != nil` next to the existing `Op.Finish` defer covers every path.

## P853-03: Hook listener trusts the self-asserted X-Kira-Terminal under one shared token, so one agent can rewrite another session's state

- Severity: moderate. Dimension: security.
- Location:
  - `internal/harness/claude/hooks/http.go:103-125` (`handleHook`)
  - `internal/harness/claude/hooks/agenthooks.go:182-192` (`Env`)
  - `internal/harness/opencode/hooks/server.go:119-151`
  - `apps/kira-space/internal/ade/tracker.go:885-896` (`HandleEvent`)
- What:
  - Every launch's env carries the same listener bearer token (`KIRA_AGENT_HOOK_TOKEN`, and the statusline token).
  - The listener attributes each event to whatever terminal ID the `X-Kira-Terminal` header names. It never binds the token to a terminal.
  - Sandbox reads do not protect the token: it is in the environment of every child process the agent spawns. Other launches' terminal IDs can be read from `ps eww` or `/proc/*/environ` on Linux, where there is no sandbox.
- Scenario:
  - A prompt-injected agent in task A POSTs `SessionStart` with task B's terminal ID and an arbitrary valid session ID.
  - `SetAgentSessionID` rewrites B's `agentSessionID`.
  - A later Take over or restore of B runs `claude --resume <attacker id>`, which resumes a different conversation, possibly one from another task with its context.
  - The attacker can also flip B's unseen and background status.
- Fix: mint a per-launch token, derived from or stored against the terminal ID, and check that the pair matches. Alternatively, sign the terminal ID with an HMAC under the listener secret and pass only the signed value in the env.

## P853-04: Take over or restore of a sandboxed headless step run opens an unconfined TUI

- Severity: moderate. Dimension: security.
- Location:
  - `apps/kira-space/internal/ade/sandbox_tui.go:92-94` (`resumeSandboxPlan`)
  - `apps/kira-space/internal/ade/launches.go:190-194` (`takeOverLocked`)
  - `apps/kira-space/internal/ade/restore.go:285-319` (`resumeRunInTUI`)
- What:
  - `resumeSandboxPlan` returns nil when `rec.Mode != TUI`.
  - `takeOverLocked` handles headless records (it finds `finishableRun` for them), and `resumeRunInTUI` goes through `takeOverLocked`.
  - So a headless step run that `prepareSandbox` confined (`sandbox.go:150-195`: read-only access, no network) resumes as a TUI with no sandbox.
- Scenario:
  - A review step runs headless with sandbox access `read` and network off.
  - The user clicks Take over, or accepts the restore offer after a crash.
  - The same agent conversation continues with write access to the worktree and open network.
  - The step's policy is silently dropped mid-run, and the run can still finish through its grant.
  - `docs/architecture/ade-agents.md:26` documents re-preparation only for manual TUI sessions, so the gap is undocumented.
- Fix: in `resumeSandboxPlan`, build the plan from the step's sandbox settings for headless records too (same `ResolvePolicy` input as `prepareSandbox`). Or refuse Take over when the step's sandbox would not apply.

## P853-05: A pending launch of the old step survives a stage move

- Severity: nit. Dimension: correctness.
- Location: `apps/kira-space/internal/ade/stagesessions.go:12-47` (`stageSessions`, `closeStageSessionsLocked`).
- What: a stage move closes running TUI sessions of the previous step only. An intent already prepared but not yet composed (`tracker.pending`) is untouched.
- Scenario: the user clicks Launch, and the task moves stage before the terminal opens (up to 10 s). The old step's session then starts under the new stage, with the old step's grant.
- Fix: in `closeStageSessionsLocked`, drop pending intents for the task's previous step through a tracker method that also calls `releaseExpired`.

## P853-06: Superseded pending intents never finish their oplog op

- Severity: nit. Dimension: correctness.
- Location: `apps/kira-space/internal/ade/tracker.go:393-398` (`Prepare`).
- What:
  - A resume retry deletes earlier pending intents for the same record without calling `intent.Op.Finish`.
  - The retry's `bindTUI` releases the old grant, so resources are fine.
  - The op stays in-progress, because the later `expirePending` AfterFunc no longer finds the intent.
- Scenario: double-click Resume on a slow host, and the op log shows a launch op that never ends.
- Fix: call `p.Op.Finish(oplog.StatusError, ...)` (superseded) for each intent deleted there, outside the lock.

## P853-07: Port dialogs orphan the preview token when closed during load

- Severity: nit. Dimension: correctness and resource.
- Location:
  - `apps/kira-space/frontend/src/ade/v2/port/AdePortImportDialog.vue:79-106`
  - `apps/kira-space/frontend/src/ade/v2/port/AdePortExportDialog.vue:59-83`
  - `internal/agentport/session.go` (`previewTTL`, pruned only in `put`)
- What:
  - `release()` on close cancels only when `preview` is set.
  - A preview mutation still in flight resolves after close and sets `preview.value` on a closed dialog. The server token is never cancelled, and reopening overwrites it.
- Scenario: the user opens import, closes it at once, and reopens it. Two server sessions hold the staged bundle until the 10-minute TTL, which is pruned only on the next `put`.
- Fix: track an open generation, and when the response arrives after close, call cancel with its token instead of storing it.

## P853-08: Recover deletes MCP configs of reattached TUI sessions

- Severity: nit. Dimension: correctness.
- Location: `apps/kira-space/internal/ade/recover.go:49-57`.
- What: `Recover` removes every `*.mcp.json` in AgentDir except adopted headless runs' configs. A reattached TUI session's `task-<taskID>-N.mcp.json` (`internal/agentmcp/mcp.go:574-578`) is removed while its agent still runs.
- Scenario: claude reads its config at startup, so the running session is unaffected. A `/mcp` reconnect inside that TUI after an app restart fails to find the file.
- Fix: also keep the config files bound to records that `ReattachAll` reattached.

## P853-09: Each SessionStart scans every session row

- Severity: nit. Dimension: performance.
- Location:
  - `apps/kira-space/internal/ade/tracker.go:481` (`learnSessionID`)
  - `apps/kira-space/internal/storage/repos/adesessions.go:306` (`AgentSessionIDsExcept`)
- What: learning a session ID loads every other row's agent session ID with no index or task filter.
- Scenario: the cost grows with the all-time session count on every launch and every resume.
- Fix: query by the candidate ID (`WHERE agent_session_id = ?`) instead of loading all IDs.

## Handoff

- P852 (task files and watch): `apps/kira-space/internal/ade/idlewatch.go:248-268`.
  - `external` reads each saved file fully to hash it.
  - A large binary saved in the task folder is read whole on every write event.
  - Stat-first (size and mtime) before hashing would avoid it.

## Coverage

Backend, ADE:

- `apps/kira-space/internal/ade/launches.go`: launchGate, TakeOver, takeOverLocked, closeTUILocked, CloseSession, RestartSession, ensureNotOpen, takeOverCwd, finishableRun, prepareWithGrant, bindTUI, OnTUIStopped, applyTUIFinish, LaunchStep, launchDirs, startBranch, Send.
- `apps/kira-space/internal/ade/tracker.go`: Prepare, expirePending, hasPending, releaseExpired, Compose, Abort, Stop, Reconcile, HandleEvent, trackStatusLocked, learnSessionID, ReattachAll, MarkQuit, Close.
- `apps/kira-space/internal/ade/runs.go`: Sessions, toWireSession, notifySessions.
- `apps/kira-space/internal/ade/stagesessions.go`, `stagesettings.go`, `holders.go`, `restore.go`, `recover.go`, `idlewatch.go`.
- `apps/kira-space/internal/ade/sandbox.go`: prepareSandbox, watchDenials.
- `apps/kira-space/internal/ade/sandbox_tui.go`: manualSandboxPlan, resumeSandboxPlan, holdTUISandbox, endTUISandbox, OnTUIAgentStarted, badgeSessions, sandboxTUI.
- `apps/kira-space/internal/storage/repos/adesessions.go`.
- `apps/kira-space/internal/agentrunner/host.go`: Compose.

Wiring:

- `apps/kira-space/internal/appwire/wire.go`: wireTracker, OnSessions, ordering of ReattachRuns, RestoreRunnerGrants and Recover.
- `apps/kira-space/internal/bridge/adetask.go`: Sessions and the launch entry points.

Terminal and harness:

- `internal/terminal/bound.go`: Open, requireAgent.
- `internal/harness/claude/interactive.go`: InteractiveCommand and WithPrompt. Quoting goes through `loginshell.Quote`, and the prompt sits after `--`. Clean.
- `internal/harness/opencode/interactive.go`.
- `internal/harness/claude/hooks/http.go`, `agenthooks.go`.
- `internal/harness/opencode/hooks/server.go`.

Settings, sandbox, port:

- `internal/agentcfg/prepare.go`: Prepare, resolver, writeFiles, track. Files are 0600, secrets go only to the Masker, and Release is idempotent. Clean.
- `internal/agentsandbox/policy.go` (ResolvePolicy, extraPaths guard), `profile.go` (Profile, protectWrites, SBPL quoting), `proxy.go`. Clean.
- `internal/agentport/session.go`.

Frontend:

- `frontend/src/ade/v2/sessions/`: adeTakeOver.ts, useTaskLaunch.ts, useSessionMenu.ts, useOpenSession.ts, useSessionViews.ts, sessionView.ts, useMarkSessionSeen.ts, AdeSessionsTab.vue, AdeSessionsList.vue, AdeSessionsRow.vue.
- `frontend/src/ade/v2/dialog/deliver.ts`.
- `frontend/src/ade/v2/readSignals.ts`.
- `frontend/src/ade/v2/context/AdeContextPane.vue`.
- `frontend/src/ade/v2/port/`: AdePortImportDialog.vue, AdePortExportDialog.vue, AdePortBackupsDialog.vue.
