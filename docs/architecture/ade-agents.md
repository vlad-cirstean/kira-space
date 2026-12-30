# ADE agent runs

How ADE runs agents: sandbox, launch check, notifications, prompt routing, usage limits, worktree setup, services.

### Agent sandbox (P287, P905, P910)

- The sandbox is one setting per task, chosen by the owner by hand in the launch menu (access off, read only or write; Harden; network on, off or allowlist with hosts). It lives on the task row (`ade_tasks.sandbox_access` `off|read|write`, `sandbox_harden`, `sandbox_network` `on|off|allowlist` default `on`, `sandbox_hosts` JSON array; wire `Task.sandbox`, written by `AdeTaskService.UpdateTask` `TaskPatch.Sandbox`). Default off. Hosts are exact or `*.domain`, port 443 only, at most 64, checked by `agentsandbox.ValidHosts`. Network rules apply only with access read or write.
- Every agent of the task reads it at launch: orchestrator, spawned agents, step agents, Take over and a restart. `prepareWithGrant` computes the plan from the task row (`taskSandbox` in `ade/sandbox_tui.go`, which calls `agentsandbox.OwnerPolicy`). A running session keeps its sandbox until it restarts. `ade_session_sandbox` is only the copy of the setting a session launched with, for the badge and denials.
- Kira offers no tool, state action, spawn parameter or prompt text to change it. `agent.spawn` has no `sandbox` parameter. Smart scripts and script steps run unsandboxed. Workflow step YAML `sandbox` keys are accepted and ignored.
- The agent sandbox lives in package internal/agentsandbox, shared by apps/kira-space/internal/ade.
- `OwnerPolicy(owner, places)` is the one resolver: the owner's four values become an `Input`. Auto-allowed places: access write puts the task folder and the task worktree root (`<home>/kira-space-wts/<task>`) in Allow, where Kira's own worktrees are created too, so Bash `git worktree add` and `remove` work on every worktree of the task, and `Places.GitRoots` (the roots of the task's repos at launch; a repo added later is covered at the next launch) adds each repo's git common dir to `GitCommon`; access read puts the task worktrees in Read and the task folder in Allow; the clone root is readable. Kira's own files (`taskFolderDenyFiles`) stay write-denied.
- Coverage: darwin enforces every setting (`CoverageEnforced`); Linux and Windows are advisory (`CoverageAdvisory`): flags and a note only, no OS layer. The board carries `sandboxCoverage` per setting.
- Network: mode `on` passes everything. `off` and `allowlist` start a loopback CONNECT-only proxy on every platform (`HostAllowlist`, `StartProxy`); `HTTPS_PROXY` points at it and it passes the agent's API hosts plus the owner's hosts. On darwin the profile also denies direct outbound.
- Denials: a denied op writes a `sandbox.denied` timeline event (op, target, session; at most 10 per session) and the task shows a standing denial (`Task.sandboxDenial`, newest `sandbox.denied` not cleared by a later `sandbox.set` or `sandbox.ack`). A change of the owner's setting writes `sandbox.set`; `AdeTaskService.AckSandboxDenial` writes `sandbox.ack`. The denial blocks nothing and gates no step.
- ResolvePolicy expands ~/, canonicalizes paths with EvalSymlinks because Seatbelt matches real paths, and probes each worktree's git layout (ProbeGit: linked or main).
- Profile renders SBPL text with golden files in testdata/*.sb (regenerate with -update); paths enter the profile as escaped string literals, never regex.
- `Input.ContextDir` (P452) adds a `(subpath ...)` read allow for the agent context snapshot dir. Never an `--add-dir`.
- The config-file read allow (P453) is `<ConfigDir>/<run>-<n>.mcp.json` or `<run>-app.<role>.json`: the grant's MCP file and the app settings files of a smart-script run.
- The TUI side of the sandbox is in ade/sandbox_tui.go (`prepareTUISandbox`, `taskSandbox`).
- The sandbox profile starts with (allow default) then denies and re-allows; the last matching rule wins.
- Profile reads are restricted through file-read-data, never file-read-metadata, because realpath of ancestors must work.
- The profile denies file writes outside the policy, AppleEvents, LaunchServices, signals to other processes, the Docker socket paths and ~/.claude config and extension writes. These stay for every sandboxed run.
- Harden (opt-in, off by default) adds: credential file read denies (`~/.cargo/credentials*`, `~/.docker/config.json`, `~/.config/git/credentials`), the SSH agent socket deny with `SSH_AUTH_SOCK` unset, keychain write denies, and git hooks off for exec git (`Policy.Harden`, `agentsandbox.HardenUnset`).
- The profile never allows the Space home itself: kira.db and the tokens stay denied.
- Git: no profile git confinement. A writable worktree also allows writes in the repo's git common dir (`Policy.GitCommon`), so branch, worktree, tag, stash and ref writes work; writes to `hooks` and `config` there are always denied (git runs them outside the sandbox), as are rewriting or creating the pointer files that exist at launch (`commondir`, `gitdir`, `config.worktree`, a linked worktree's `.git`; unlink stays allowed so `git worktree remove` works) and moving the common dir or its `worktrees` folder aside, so `git worktree add -b x origin/y` needs `--no-track` and `git branch -d` warns that the config update failed. Read access grants no `GitCommon`: commit, branch, switch, stash and `git worktree add` or `remove` fail with `Operation not permitted` (`exec git` runs only fetch, pull, push and clone, outside the sandbox). Linux and Windows declare the sandbox without enforcing it, so Bash git is not limited there.
- The read allow takes a PATH entry's parent as toolchain root, except for entries in `~/.local`, `~/.docker` and `~/.config`, which grant the entry only. Credential files (`~/.cargo/credentials*`, `~/.docker/config.json`, `~/.config/git/credentials`) are denied after the allows, and `~/.config/git` is readable as the `config`, `ignore` and `attributes` literals only (P866).
- Sandboxed agents always read the macOS keychain; the CLI signs in from it. Keychain writes stay denied (P341).
- The sandbox covers TUI sessions of a task with access read or write. It does not cover setup scripts, folder-mode scripts, smart runs or script steps.
- The Enforcer interface has Support, Prepare and Watch; System() is real only on darwin, elsewhere Support is Enforced:false with Reason NotEnforcedKey and Prepare still builds profile, flags and env but no wrapper.
- `InteractiveSpec.Sandbox` and `DisallowedTools` carry the wrapper: claude prefixes the sandbox words before the binary, opencode joins them with its env words. `Input.ReadFiles` lets the profile read the launch files (MCP config, context file) by literal path. `Tracker.Prepare` takes the plan from `prepareWithGrant`; the renderer still opens the PTY, and `BoundService.AgentStarted(terminalID, pid)` feeds the denial watch after `Compose`. The release is chained into `bindTUI`.
- A sandboxed TUI cannot change agent settings or sign in again. Network git runs through `exec` outside the sandbox, as do the other `exec` tools and Kira's own tools; the sandbox covers the agent's shell and the programs it starts. The access and network limits do not reach `exec`: Kira restricts nothing the owner did not configure, and the sandbox is the owner's own choice. The chip popover says so (`space.ade.sandbox.execNote.body`). Bash git is not refused. The login shell rc files run before the wrapper, unconfined.
- Session sandbox copy is stored in table ade_session_sandbox, keyed by session id. Access off keeps no row. `AdeTaskService.Sessions[].sandbox` carries the badge; `SessionSandbox` returns the detail. `Session.sandbox` has no component. The task chip (`ade-sandbox-chip`, task card meta row) shows the task setting: access, network and enforced or advisory from `Board.sandboxCoverage` (a missing coverage reads advisory). Its popover lists each setting with its coverage and, on a standing denial, the refusal and Acknowledge (`AdeTaskService.AckSandboxDenial`). A denial is the `sandbox blocked` task wait. The launch menu's Sandbox submenu holds access, Harden, the network choice (off while access is off) and the host allowlist editor; the editor sends the hosts and the backend validates them. The phone shows the chip and facts read-only and acknowledges a denial with the write permission.
- sandboxtest.Fake stands in for flow tests; the flow harness defaults to a not-enforced fake so contracts do not depend on the host OS.
- The profile is checked with sandbox-exec -f <profile> /usr/bin/true first; a failure fails the launch before claude starts.
- The sandbox env redirects build caches to <AgentDir>/sandbox-cache/ and sets TMPDIR to the run scratch.
- The second sandbox layer uses TUI `permissions.additionalDirectories` and --disallowedTools (edit tools for read, web tools with network off); it is the only layer on Linux, where the notice says it does not stop shell commands.
- With network off, Seatbelt allows outbound loopback only to `Policy.Ports` (the MCP server and the allowlist proxy, whose port `prepare` adds) and no unix-socket connect. Docker's socket paths are denied with network on too. The path-literal and port filters are unverified on macOS (P866). HTTPS_PROXY points at an in-app goproxy CONNECT proxy that passes the Claude API hosts, chaining an upstream proxy from the environment.
- One shared /usr/bin/log stream child runs while a sandboxed run is live; events map to a run by pid ancestry (Handler.OnStart gives the root pid).
- Tracker keeps the first 50 distinct denials and counts all of them.
- A failed run with denials gets reason 'Sandbox blocked <op> <path>.'; denial and notice lines go to the run log on stdout.
- Bash `git worktree add` creates a branch and its worktree; Bash `git worktree remove` removes one, and a row whose folder is gone and whose branch is merged or deleted leaves the task.

### Agent launch check and folder-scan hiding (P277)

- The provider's Locate finds its CLI before any launch (Claude: PATH, then well-known install paths, then the user's login shell, because a GUI app's PATH can differ; internal/harness/claude/locate.go).
- Tests replace the system well-known claude install paths with claude.SetSystemPaths.
- When Locate finds no CLI it returns a harness.ErrNotFound error that lists every probed place.
- ade.Tracker.Prepare, the terminal agent-launch path and the smart-script runner call Locate, so a missing CLI shows a Kira error instead of the shell's text.
- code_repos.hidden_rev (migration 0034) counts writes of the hidden flag.
- A folder scan applies its stored hidden flag (ApplyFolderHidden) only to repos whose hidden_rev still equals the one stored at import, in one transaction, so a repo unhidden or toggled meanwhile is never re-hidden.

### Agent notifications (P238)

Desktop notification when a Kira Space agent finishes or needs input. Package `internal/agentnotify`,
built in `appwire.Build` and fed by two existing callbacks: the hooks `OnEvent` (every Kira-launched
agent PTY) and the headless rate-limit feed (smart-script runs, which have no hooks).

| Source | Note |
|---|---|
| `Stop`, no wake tool armed | `finished`: "Claude finished · name", body is `last_assistant_message` (also stored as Last said, below) |
| `Stop` after `PreToolUse` of `Monitor` or `ScheduleWakeup` | none (session waits); `UserPromptSubmit`, `SessionStart`, `Stop` clear the arm |
| `Notification` `permission_prompt`, `elicitation_dialog`, or untyped with a message | `needs-input` |
| `Notification` `idle_prompt`, `auth_success` | none |
| run state `pending` or `running` to `done`, `failed`, `stuck` | `run-ended`; a run first seen already ended records state only |

- An agent notification is named by the ADE task title, else the code repository whose root holds the cwd, else the cwd basename.
- Terminal tabs are not persisted, so no tab title exists to use as the notification name.
- Finished notes skip while any app window (review windows included) is the key window (WindowRegistry.AnyFocused, native, checked at decision time; P359).
- Other kinds are suppressed while the owning window is focused and shows that terminal (ActiveTerminalID) or that ADE task.
- Each window reports focus through AgentNotifyService.ReportFocus, debounced 150 ms (`kira-shell/src/notify.rs`).
- Agent notifications have a cooldown of 10 s per (terminal or run, kind).
- A note id is <kind>:<id> so a newer note replaces the older one.

### Last said (P929)

Each agent session keeps the text of its newest reply, shown beside the session.

- Source: `last_assistant_message` of a main Claude `Stop` (no `agent_id`), decoded by `claude/hooks` `DecodeEvent` (trimmed, then capped at `MaxReplyBytes`, 32 KiB, on a rune boundary by `harness.TruncateTo`). The listener still drops `transcript_path`, `tool_input` and `tool_response`. Runner and host agents deliver the same field through the same codec.
- Write rule: `Tracker.HandleEvent` trims the text and, when non-empty, stores it with `AdeSessionsRepo.SetLastMessage` (`ade_sessions.last_message`, `last_message_at` ms; migration 0145, 0151 dropped `last_message_sub`). An empty text (interrupted turn, older CLI) keeps the previous one. A Stop answered by the stop gate is never delivered, so its text is not stored.
- Never stored: `SubagentStop` and any event with `agent_id` (subagents, prompt suggestions, away summary recaps, compaction side queries). Prompt suggestions and recaps are inferred to carry `agent_id` (CLI hook schema, no captured payload); subagents and compaction side queries are known to; the text is the task's own agent's last message only.
- Push: a stored text always fires the payload-free `ChannelSessions` signal; `Session.lastMessage`, `lastMessageAt` ride the existing `Sessions` read (desktop and phone `GET /api/ade/sessions`).
- Sizes: `Sessions` carries a 200-byte excerpt (`selectSessions` loads at most 201 characters). The hook event forwarded to windows, the phone and notifications is cut to the same 200 bytes. `AdeTaskService.SessionLastMessage` (`{text, at, cut}`, desktop only: not in the phone API or MCP) returns the whole stored text. Replies stored before the 32 KiB bound stay at 200 bytes.
- Lifetime: never cleared. Survives session stop, app restart and Restart; a Take over or resume record starts empty. The text is the previous turn's until the current turn ends.
- Privacy: local only, in `kira.db` (denied to agent sandboxes) and the `Sessions` and `SessionLastMessage` reads. Never in slog, the task timeline, oplog, session facts, the mailbox, the restart brief, MCP tools or notifications beyond the `finished` body above.
- Surfaces (the box is plain text, never markdown; empty reserves the space; plan card and phone list card render it only when text exists). Desktop box: three lines, "Last said" on its own line over two lines of reply, newlines collapsed. Desktop Main tab `ade-main-last-said` per own session (`kira-ade/src/main_agents.rs`: running first, first 5, then `ade-main-sessions-all` opens the Sessions tab), plan card `ade-card-last-said` (own session with the newest text, `plan/said.rs`), Sessions tab row `ade-session-last-said`; phone list card `plan-last-said`, task screen `plan-session-last-said`. A running session without text shows "No reply yet" on the Main tab and the phone task screen.
- Hover card (desktop, every non-empty box; no card on focus): `delayed_card` with "Last said", its age and the reply as markdown, at most 360 px tall, then scrolls. It opens with the excerpt and reads `SessionLastMessage` only when the excerpt ends with "…". A failed read keeps the excerpt and shows the error; `cut` adds the shortened hint.
- opencode: no equivalent. `plugin.js` posts `session.idle` with `{type, sessionID}` only, so opencode sessions show "No reply yet" while running.
- Tests: flow `TestSessionLastSaid` (contract `ade-last-said`), desktop `ade-v2-last-said.spec.ts`, phone `mobile/last-said.spec.ts` (incl. a subagent stop leaving the own reply).
- Settings agent.notifyEnabled (master), notifyOnFinished, notifyOnNeedsInput, notifyOnRunEnded and notifyIncludeMessage all default to on.
- SendTest ignores focus suppression and cooldown.
- Notifier.Click focuses the window and pushes kira:agent:revealTerminal or kira:agent:revealTask (EmitTo, Space only); an ADE record goes through FocusSession.
- The sidecar posts through `desknotify.Sink`; `hostadapter.Notifier` passes each note to the shell, which shows it as a system notification (`kira-app/src/os_events.rs`).
- macOS drops notifications of a process outside an app bundle.
- Notification message text only goes to the local notification centre.
- AgentNotifyService is a Kira Space bound service.
- Agent notification tests: flows/notifyflow (hook events through the real shim) and tests/ui/settings-agent-notify.spec.ts.

### Prompt routing (P246)

One router decides which window shows every app-originated popup. Package `internal/prompts` holds
metadata only (`Prompt{ID, Kind, Ref, Origin, Title, CreatedAt}`); the owner keeps its queue and
answers. Bound as `PromptsService` (`List`, `MainWindow`, `Claim`, `Raise`, `Dismiss`, `SendTest`).

| Kind | Owner | Origin |
|---|---|---|
| `schedule` | `scriptruns` waiting insert (cron confirm) | none |
| `approval` | `approvals.Service` (ref = item id) | none |
| `git-credential` | `gitcred.Relay` (Space) | stream window key, else none |
| `mobile-pairing` | `pairing.Broker` (Space) | none |
| `update` | renderer, through `Raise` and `Dismiss` | the raising window |
| `handover` | `ade.TaskBoard` (ref = task id) | none |

- A prompt's routing target is the claimed window if still registered, else the origin window if registered, else the main window, else "" (queued).
- The main window is shell.Registry.MainKey: the lowest open order, ties broken by key, never an ephemeral window.
- A registry change calls Reroute, so a queued prompt lands on the next window.
- The push kira:prompts:changed carries the full routed list; kira:prompts:reveal carries one id for a window.
- Claim(id, windowKey) pins a prompt to a window (used by 'Review and run').
- PromptHost (kira-shell/src/prompts/) is one per window and shows the oldest prompt whose target is that window.
- A kind dialog takes entry, renders its owner's state and emits hide on Escape; hidden prompts stay in the list until the owner closes them.
- Prompt notifications are per kind, with id prompt:<kind> and thread kira-prompts; sent on open when the target window is not focused, with a count title when several wait, and removed when the last of the kind closes.
- Prompt notifications are gated by advanced.notifyPrompts, which defaults to on.
- Clicking a prompt notification calls RevealKind: reopen a window when none is open, focus the target, push reveal. Answering in the app removes the note. Notifications have no action buttons.
- Deps.RaiseOnOpen (per kind; nil means never) brings a prompt's window forward on open: Open starts RevealKind in a goroutine after releasing its locks, because Focus blocks on the main thread. Studio raises only `dbmcp`, gated by dbMcp.focusOnApproval. Space passes none.
- A raise is skipped when the target window already has focus, fires at most once per kind per 2 s (the macOS Space-switch animation, when IsFocused may still read false), and never fires on Close, Claim or Reroute. A request resolved before the goroutine runs makes RevealKind a no-op.
- Activation trace (P396): internal/shell.AttachActivationTrace and Attach log app and window activation events at Debug (scope=window); WindowRegistry.Focus logs "window raise" and Router.Open logs "prompt raise" at Info.
- shell.WindowRegistry.Focus calls App.Show first on darwin only (unhide after Cmd+H); on Windows and Linux App.Show re-shows every window, so it is skipped there. A window Studio hid on last close comes back through Show.
- Platform behaviour of a raise. macOS: unhide, un-minimise, show, activate; macOS switches to the window's Space under the default Mission Control setting "When switching to an application, switch to a Space with open windows". Windows: best effort; foreground lock usually refuses SetForegroundWindow from a background app and the taskbar button flashes; a window on another virtual desktop is not switched to. Linux: best effort; gtk_window_present, Wayland compositors usually show "is ready" instead of focusing, workspace switch depends on the window manager.
- The notification sink is internal/desknotify.Sink, delivered through the desktop shell by internal/sidecar/hostadapter (Notifier) and shared with internal/agentnotify; macOS shows them only for an app bundle.
- The stream no longer carries credential.request or credential.provide (contract 47); the relay snapshot kira:git:credential plus GitCredentialService.Provide is the only path for Git credentials.
- Prompt routing is tested by flows/promptflow in both apps, dbmcpflow TestDbMcpApprovalRoutes and TestDbMcpApprovalFocus, Space gitflow TestCredentialRoutes, mobileflow TestMobilePairingRoutes, tests/ui/prompts.spec.ts; the recording sink is internal/flowtest/notifysink.

### Agent usage limits (P239, P316)

ADE status-bar item `5h 23% · wk 41%` with reset times in a tooltip. No credential read, no network
call: Kira only listens to what the agent already computes. Package `apps/kira-space/internal/agentusage`
(`Service.Ingest`, `Get`), bound as `AgentUsageService` (Kira Space only), push
`kira:agent:usage` (Space only, at most one per 10 s on a changed value). Usage is an optional provider
role (`harness.UsageReporter`): only a provider that reports it feeds the service (Claude does), and
`AgentService.Info.usage` hides the item for a provider that does not. Windows are `harness.RateWindow`
(`UsedPercent` 0..100).

One feed: the interactive tab's statusline `rate_limits.five_hour` and `seven_day` (`used_percentage` 0-100, `resets_at` epoch s). `claude -p` never invokes a statusLine, and Kira starts no headless usage reader.

- For usage readings, the newest reading wins per window; the tooltip shows its age.
- hooks.Server.Compose(provider, terminalID, cwd, command, configFile) writes <server dir>/settings-<12 hex>.json (0600; hooks plus a statusLine pointing at the shim in statusline mode) and passes it to --settings. With an app settings file (P453) `ComposeInto` merges into that file instead.
- Claude Code replaces the user's own statusline for the session, so the shim runs the user's statusline command and prints its output. The command comes from `claude.status_line` in the agent settings only (P453), passed as KIRA_USER_STATUSLINE. No Claude settings file is read or written.
- The shim forwards a payload containing rate_limits at most once per 30 s per terminal, in the background, as a `KiraUsage` body (`{"hook_event_name":"KiraUsage","statusline":<payload>}`) to POST /hook at `KIRA_AGENT_HOOK_SOCKET`: the local listener, or the runner relay for a runner or host agent. The relay journals it and replays it after a desktop restart, so a running agent keeps reporting across restarts. The throttle stamp lives in `${TMPDIR:-/tmp}/kira-usage-<uid>/<terminal id>`.
- The codec decodes `statusline.rate_limits` only; nothing else of the payload is kept. `harness.Hooks` routes the resulting `EventUsage` to `HookOptions.OnUsage`, never to the tracker or the event push.
- Usage states are ok, waiting (nothing yet: Usage: –, hint "Start a Claude Code session to see usage") and off.
- A usage window whose reset time has passed is dropped on read.
- The last usage numbers persist atomically to <KIRA_SPACE_HOME>/agent-usage.json (0600) and reload at start.
- Agent rules (Settings, Agent): bool leaves `agent.stopGate`, `confirmTaskCreate` (default off), `stepAgentsSpawn` (default on), read fresh through `TaskBoardDeps.AgentRules`; `kira-shell/src/settings/agent.rs` renders them through the draft and reset path. Effects in `ade.md` and `task-files.md`.
- Setting agent.usageEnabled (default on): when off, no statusLine is injected into new launches, the usage item is hidden, and Get returns off; it applies only to launches after the change.
- Usage display: `kira-core/src/agents.rs` (60 s poll while shown, the push replaces the value) and `kira-shell/src/agent_usage.rs` (a status bar item; tooltip rows for session window and weekly, tones at 80 and 95 percent), shown in ADE mode only, in the status bar left group; the bar labels are `5h` and `7d` from `format.relative.*`, the long names stay in the accessible name and tooltip. The bar splits label (muted) from value (medium weight, foreground, tone colour at 80 and 95 percent) with a subtle `·`; tooltip values use the same weight and tone.
- Usage limit tests: flows/usageflow (statusline through the real shim and socket), `TestUsageAfterRestart` (runner agent keeps reporting after a desktop restart) and tests/ui/agent-usage.spec.ts.

### Worktree setup

- A worktree is created by a run creating branches, Start, Take over in a new worktree, or Add existing branch; the repo's prepare script then runs with its timeout.
- Worktree setup has states preparing, ready and failed; the full output of the prepare script is stored.
- Until the worktree is ready, pipeline steps for that branch wait (waiting for worktree setup) and Start/Take over are not offered.
- Retry setup reruns the worktree setup and recreates the worktree.
- Attaching a remote-only branch creates a local branch from <remote>/<name> (origin preferred) that tracks it, implemented in ade/setup.go ensureWorktree (P231).
- Every start path (StartBranch, TakeOver, AddExistingBranch, RetrySetup, Bash worktree adoption) records a setup failure reason in ade_worktree_setup.note (wire WorktreeSetup.note, recordSetupFailure) (P202).
- A launch blocked by a pending setup returns E_PREPARING (ErrSetupPending), and the UI waits (useSetupWait) and starts when the worktree is ready.
- One `script_progress` control (`kira-ui/src/controls/script_progress.rs`: running, ready, failed, elapsed, actions) draws ADE's worktree setup (`kira-ade/src/setup.rs`).
- OpsState keeps worktreePrepareStatus, StartedAt, FinishedAt and LastPath; a prepare failure stays until dismissWorktreePrepareResult() is called, while success fades after 5 s.
- The Space Git window refuses worktree.prepare by design.

### Required services (P697)

- Declaration: repo file key `services`, a list of `ScriptRef` (max 10, normal Run scripts only, unique script names; a duplicate is a problem at `/services/<i>/script`). Shared files may carry it and `configsync` syncs it as one list.
- Detection counts only runs Kira started. A script with "run in ADE worktree" off is running when any `running` run of it exists, whichever task started it. A script with it on is per mine branch of the task: each branch of the task in that repo is one row; a branch with no worktree is `noWorktree`. A ref that does not resolve is `invalid` with the `findRefScript` reason. `Service.Recover` keeps `running` trustworthy after a restart.
- States: `running`, `stopped`, `noWorktree`, `invalid`. Wire: `AdeTaskService.RequiredServices(taskId)` returns `items` (`codeRepoId`, `branchId`, `script`, `scriptId`, `params`, `state`, `problem`, `runId`); built in `ade/services.go` from `TaskBoardDeps.ScriptRuns` and `RepoServices`.
- Gate (UI): `ServicesGate` (`kira-core/src/view/agent_start.rs`) holds the open ask and an in-memory skipped set per window, reads `RequiredServices` fresh per ask and draws `services_dialog`; `ensure_services` runs it before a start. A failed read never blocks the start.
- Asks before Run, session launch, branch Start, Take over, and row `!` actions. The phone never asks. Continue starts anyway and skips the task until restart; the X cancels; a row Run closes the gate and opens the script run dialog with the task, branch and params prefilled. No Cancel button beside the X.
- Read failures: the ask is advisory. A branch whose worktree or run state cannot be read is that row's `invalid` state with the error as `problem`; a failure of the whole call (task, repo or script list) makes `ensureServices` return true, so the start goes on and no caller needs its own catch.
- Tests: flow `TestRequiredServices` (adeflow, contract `ade-required-services.json`), `TestRepoServicesFile` (repoflow, contract `repo-services.json`); UI `ade-v2-required-services.spec.ts`, `repo-services.spec.ts`.

