# ADE agent runs

How ADE runs agents: sandbox, launch check, notifications, prompt routing, usage limits, worktree setup, services.

### Agent sandbox (P287)

- The agent sandbox lives in package internal/agentsandbox, shared by apps/kira-space/internal/ade and internal/scriptruns.
- ResolvePolicy expands ~/, canonicalizes paths with EvalSymlinks because Seatbelt matches real paths, and probes each worktree's git layout (ProbeGit: linked or main).
- Profile renders SBPL text with golden files in testdata/*.sb (regenerate with -update); paths enter the profile as escaped string literals, never regex.
- `Input.ContextDir` (P452) adds a `(subpath ...)` read allow for the agent context snapshot dir. Never an `--add-dir`.
- The config-file read allow (P453) is `<ConfigDir>/<run>-<n>.mcp.json` or `<run>-app.<role>.json`: the grant's MCP file and the app settings files of a smart-script run.
- The TUI side of the sandbox is in ade/sandbox_tui.go (`prepareTUISandbox`); smart scripts use `scriptruns` `prepareSandbox` and `watchSandbox`.
- The sandbox profile starts with (allow default) then denies and re-allows; the last matching rule wins.
- Sandbox `state` `remote.fetch` and `branch.push` hold `repoMutex` only for the repo open, worktree and preflight checks; the network step runs after the lock drops and queues on a per-repo ADE remote slot (`TaskBoard.runRemote`, also used by Refresh's fetch, `ForcePush`, `ReviewFetch`, host-link fetch and the rename push), because `gitsession` refuses a second remote op with `OperationInProgress` rather than waiting. A holder outside ADE (Git panel, auto-fetch) still gets the refusal. Lock order: slot before `repoMutex`. Refresh's fetch, `ForcePush`, host-link fetch and the rename push take the slot first (`holdRemoteSlot`, which marks the ctx so `runRemote` skips a second wait), so a queued caller waits without the repo lock. Sandbox push/fetch and `ReviewFetch` take the slot alone and lock `repoMutex` after releasing it. Nothing waits for the slot while holding `repoMutex`.
- Profile reads are restricted through file-read-data, never file-read-metadata, because realpath of ancestors must work.
- The profile denies file writes outside the policy, keychain writes, AppleEvents, LaunchServices, the SSH agent socket, signals to other processes, and ~/.claude config and extension writes.
- The profile never allows the Space home itself: kira.db and the tokens stay denied.
- Git rules: the worktree is read-write except its .git file; the linked gitdir is read-write except gitdir, commondir, locked, config.worktree; common objects are append-only; the run's own branch ref, lock and reflog are writable.
- The rest of the git common dir is read-only, so branch, worktree, tag, stash, remote-ref, config and hook writes fail with EPERM; allow entries never open these because the protections come last.
- The read allow takes a PATH entry's parent as toolchain root, except for entries in `~/.local`, `~/.docker` and `~/.config`, which grant the entry only. Credential files (`~/.cargo/credentials*`, `~/.docker/config.json`, `~/.config/git/credentials`) are denied after the allows, and `~/.config/git` is readable as the `config`, `ignore` and `attributes` literals only (P866).
- Sandboxed agents always read the macOS keychain; the CLI signs in from it. Keychain writes stay denied (P341).
- A step without a sandbox block defaults to access off, for every kind (`adewire.DefaultSandbox()`, P588; agent and review steps defaulted to write with network on before). A `sandbox` block without `access` starts from `adewire.WriteSandbox()` (write, network on), and rebase runs always use it. Task snapshots store the resolved access, so running tasks keep their old behavior; `workflowOutdated` shows for them until they end. Migrations 0067 (script) and 0069 (manual) rewrote those steps in stored task snapshots to off. `decorateTask` compares the live workflow hash with the hash of the re-marshalled snapshot, so a snapshot rewritten by a migration stays current.
- The sandbox covers TUI sessions with access read or write (a manual session, an `agent.spawn` session) and scriptruns smart runs in dir mode worktree.
- The sandbox does not cover setup scripts, or folder-mode scripts.
- A script step with access read or write runs under the sandbox (P510): `superviseScript` calls `prepareScriptSandbox`, wraps the command with `ExecArgv` (`gitprepare.Spec.Wrap`, `Spec.OnStart` feeds `watchSandbox`) and records the outcome through `sandboxOutcome`. A profile failure ends the run with `EndStartErr`. Without enforcement the notice uses `NotEnforcedScriptText`. A sandboxed step stays in process (`watchSandbox` needs its pid here) and ends at the quit.
- The Enforcer interface has Support, Prepare and Watch; System() is real only on darwin, elsewhere Support is Enforced:false with Reason NotEnforcedKey and Prepare still builds profile, flags and env but no wrapper.
- A manual step session with access read or write runs its TUI under the sandbox (P511); Take over of such a session re-prepares it. `InteractiveSpec.Sandbox` and `DisallowedTools` carry the wrapper: claude prefixes the sandbox words before the binary, opencode joins them with its env words. `Input.ReadFiles` lets the profile read the launch files (MCP config, context file) by literal path. `Tracker.Prepare` takes the plan from `prepareWithGrant`; the renderer still opens the PTY, and `BoundService.AgentStarted(terminalID, pid)` feeds the denial watch after `Compose`. The release is chained into `bindTUI`.
- A sandboxed TUI has no sandbox git tools: it cannot push or fetch, change agent settings or sign in again. Keychain and `~/.claude` writes are denied. The login shell rc files run before the wrapper, unconfined.
- Manual session sandbox data is stored in table ade_session_sandbox (migration 0069), keyed by session id. Access off keeps no row. `AdeTaskService.Sessions[].sandbox` carries the badge; `SessionSandbox` returns the detail. The chip sits in the TUI pane header (`ade-session-sandbox-badge`).
- sandboxtest.Fake stands in for flow tests; the flow harness defaults to a not-enforced fake so contracts do not depend on the host OS.
- With agentmcp.Spec.Sandbox, Script emits exec /usr/bin/env -u … K=V /usr/bin/sandbox-exec -f <profile> claude … after the login shell sources the user profile.
- The profile is checked with sandbox-exec -f <profile> /usr/bin/true first; a failure fails the run before claude starts.
- The sandbox env redirects build caches to <AgentDir>/sandbox-cache/ and sets TMPDIR to the run scratch.
- The second sandbox layer uses --add-dir (runs; TUI: `permissions.additionalDirectories`) and --disallowedTools (Bash(git branch:*), Bash(git worktree:*), edit tools for read); it is the only layer on Linux, where the notice says it does not stop shell commands.
- With network off, Seatbelt allows outbound loopback only to `Policy.Ports` (the MCP server and the allowlist proxy, whose port `prepare` adds) and no unix-socket connect. Docker's socket paths are denied with network on too. The path-literal and port filters are unverified on macOS (P866). HTTPS_PROXY points at an in-app goproxy CONNECT proxy that passes the Claude API hosts, chaining an upstream proxy from the environment.
- One shared /usr/bin/log stream child runs while a sandboxed run is live; events map to a run by pid ancestry (Handler.OnStart gives the root pid).
- Tracker keeps the first 50 distinct denials and counts all of them.
- A failed run with denials gets reason 'Sandbox blocked <op> <path>.'; denial and notice lines go to the run log on stdout.
- `remote.fetch` and `branch.push` run in the app, unsandboxed (TaskBoard implements agentmcp.SandboxGit via Grant.Sandbox).
- `branch.push` pushes the run's branch to the same-named remote branch (RemoteOpParams.RemoteBranch), refuses protected branches, and is refused for read steps.
- `git worktree add` through `exec` is the way to create a branch and its worktree (P775).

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
| `Stop`, no wake tool armed | `finished`: "Claude finished · name", body is `last_assistant_message` |
| `Stop` after `PreToolUse` of `Monitor` or `ScheduleWakeup` | none (session waits); `UserPromptSubmit`, `SessionStart`, `Stop` clear the arm |
| `Notification` `permission_prompt`, `elicitation_dialog`, or untyped with a message | `needs-input` |
| `Notification` `idle_prompt`, `auth_success` | none |
| run state `pending` or `running` to `done`, `failed`, `stuck` | `run-ended`; a run first seen already ended records state only |

- An agent notification is named by the ADE task title, else the code repository whose root holds the cwd, else the cwd basename.
- Terminal tabs are not persisted, so no tab title exists to use as the notification name.
- Finished notes skip while any app window (review windows included) is the key window (WindowRegistry.AnyFocused, native, checked at decision time; P359).
- Other kinds are suppressed while the owning window is focused and shows that terminal (ActiveTerminalID) or that ADE task.
- Each window reports focus through AgentNotifyService.ReportFocus, debounced 150 ms (state/agentNotify.ts).
- Agent notifications have a cooldown of 10 s per (terminal or run, kind).
- A note id is <kind>:<id> so a newer note replaces the older one.
- Settings agent.notifyEnabled (master), notifyOnFinished, notifyOnNeedsInput, notifyOnRunEnded and notifyIncludeMessage all default to on.
- SendTest ignores focus suppression and cooldown.
- Notifier.Click focuses the window and pushes kira:agent:revealTerminal or kira:agent:revealTask (EmitTo, Space only); an ADE record goes through FocusSession.
- notify_darwin.go (darwin && !server) registers the Wails v3 notifications service; its sink WailsSink lives in internal/desknotify, shared with prompt notifications (P246).
- notify_other.go returns no service, so Linux and -tags server builds post no notifications.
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
- PromptHost (packages/workbench/src/prompts/) is mounted once in each App.vue and shows the oldest prompt whose target is its window.
- A kind dialog takes entry, renders its owner's state and emits hide on Escape; hidden prompts stay in the list until the owner closes them.
- Prompt notifications are per kind, with id prompt:<kind> and thread kira-prompts; sent on open when the target window is not focused, with a count title when several wait, and removed when the last of the kind closes.
- Prompt notifications are gated by advanced.notifyPrompts, which defaults to on.
- Clicking a prompt notification calls RevealKind: reopen a window when none is open, focus the target, push reveal. Answering in the app removes the note. Notifications have no action buttons.
- Deps.RaiseOnOpen (per kind; nil means never) brings a prompt's window forward on open: Open starts RevealKind in a goroutine after releasing its locks, because Focus blocks on the main thread. Studio raises only `dbmcp`, gated by dbMcp.focusOnApproval. Space passes none.
- A raise is skipped when the target window already has focus, fires at most once per kind per 2 s (the macOS Space-switch animation, when IsFocused may still read false), and never fires on Close, Claim or Reroute. A request resolved before the goroutine runs makes RevealKind a no-op.
- Activation trace (P396): internal/shell.AttachActivationTrace and Attach log app and window activation events at Debug (scope=window); WindowRegistry.Focus logs "window raise" and Router.Open logs "prompt raise" at Info.
- shell.WindowRegistry.Focus calls App.Show first on darwin only (unhide after Cmd+H); on Windows and Linux App.Show re-shows every window, so it is skipped there. A window Studio hid on last close comes back through Show.
- Platform behaviour of a raise. macOS: unhide, un-minimise, show, activate; macOS switches to the window's Space under the default Mission Control setting "When switching to an application, switch to a Space with open windows". Windows: best effort; foreground lock usually refuses SetForegroundWindow from a background app and the taskbar button flashes; a window on another virtual desktop is not switched to. Linux: best effort; gtk_window_present, Wayland compositors usually show "is ready" instead of focusing, workspace switch depends on the window manager.
- The notification sink is internal/desknotify (Sink, WailsSink), shared with internal/agentnotify; it is Darwin only, like P238.
- The stream no longer carries credential.request or credential.provide (contract 47); the relay snapshot kira:git:credential plus GitCredentialService.Provide is the only path for Git credentials.
- Prompt routing is tested by flows/promptflow in both apps, dbmcpflow TestDbMcpApprovalRoutes and TestDbMcpApprovalFocus, Space gitflow TestCredentialRoutes, mobileflow TestMobilePairingRoutes, tests/ui/prompts.spec.ts and tests/e2e-real/prompts-two-windows-real.spec.ts; the recording sink is internal/flowtest/notifysink.

### Agent usage limits (P239, P316)

ADE status-bar item `5h 23% · wk 41%` with reset times in a tooltip. No credential read, no network
call: Kira only listens to what the agent already computes. Package `apps/kira-space/internal/agentusage`
(`Service.Ingest`, `Get`), bound as `AgentUsageService` (Kira Space only), push
`kira:agent:usage` (Space only, at most one per 10 s on a changed value). Usage is an optional provider
role (`harness.UsageReporter`): only a provider that reports it feeds the service (Claude does), and
`AgentService.Info.usage` hides the item for a provider that does not. Windows are `harness.RateWindow`
(`UsedPercent` 0..100).

| Feed | Source | Units |
|---|---|---|
| `session` | interactive tab: statusline `rate_limits.five_hour` and `seven_day` | `used_percentage` 0-100, `resets_at` epoch s |
| `run` | headless run: stream-json `rate_limit_event.rate_limit_info.unifiedWindows` | `utilization` 0..1, `resetsAt` epoch s |

- claude -p never invokes a statusLine (checked on claude 2.1.295), so headless runs feed usage limits through their output instead, via `harness.Headless.OnRateLimits` wired in appwire.
- For usage readings, the newest reading wins per window; the tooltip shows the source and its age.
- hooks.Server.Compose(provider, terminalID, cwd, command, configFile) writes <server dir>/settings-<12 hex>.json (0600; hooks plus a statusLine pointing at the shim in statusline mode) and passes it to --settings. With an app settings file (P453) `ComposeInto` merges into that file instead.
- Claude Code replaces the user's own statusline for the session, so the shim runs the user's statusline command and prints its output. The command comes from `claude.status_line` in the agent settings only (P453), passed as KIRA_USER_STATUSLINE. No Claude settings file is read or written.
- The shim forwards a payload containing rate_limits at most once per 30 s per terminal, in the background, as a `KiraUsage` body (`{"hook_event_name":"KiraUsage","statusline":<payload>}`) to POST /hook at `KIRA_AGENT_HOOK_SOCKET`: the local listener, or the runner relay for a runner or host agent. The relay journals it and replays it after a desktop restart, so a running agent keeps reporting across restarts. The throttle stamp lives in `${TMPDIR:-/tmp}/kira-usage-<uid>/<terminal id>`.
- The codec decodes `statusline.rate_limits` only; nothing else of the payload is kept. `harness.Hooks` routes the resulting `EventUsage` to `HookOptions.OnUsage`, never to the tracker or the event push.
- Usage states are ok, waiting (nothing yet: Usage: –, hint "Start a Claude Code session to see usage") and off.
- A usage window whose reset time has passed is dropped on read.
- The last usage numbers persist atomically to <KIRA_SPACE_HOME>/agent-usage.json (0600) and reload at start.
- Setting agent.usageEnabled (default on): when off, no statusLine is injected into new launches, the usage item is hidden, and Get returns off; it applies only to launches after the change.
- Frontend usage display: state/agentUsage.ts (TanStack Query, 60 s poll, push replaces the cache) and workbench/AgentUsageItem.vue (StatusBarItem; tooltip rows for session window and weekly, tones at 80 and 95 percent), shown in ADE mode only, in the status bar left group; the bar labels are `5h` and `7d` from `format.relative.*`, the long names stay in the aria-label and tooltip.
- Usage limit tests: flows/usageflow (statusline through the real shim and socket), `TestUsageAfterRestart` (runner agent keeps reporting after a desktop restart) and tests/ui/agent-usage.spec.ts.

### Worktree setup

- A worktree is created by a run creating branches, Start, Take over in a new worktree, or Add existing branch; the repo's prepare script then runs with its timeout.
- Worktree setup has states preparing, ready and failed; the full output of the prepare script is stored.
- Until the worktree is ready, pipeline steps for that branch wait (waiting for worktree setup) and Start/Take over are not offered.
- Retry setup reruns the worktree setup and recreates the worktree.
- Attaching a remote-only branch creates a local branch from <remote>/<name> (origin preferred) that tracks it, implemented in ade/setup.go ensureWorktree (P231).
- Every start path (StartBranch, TakeOver, AddExistingBranch, RetrySetup, `worktree.add` adoption) records a setup failure reason in ade_worktree_setup.note (wire WorktreeSetup.note, recordSetupFailure) (P202).
- A launch blocked by a pending setup returns E_PREPARING (ErrSetupPending), and the UI waits (useSetupWait) and starts when the worktree is ready.
- One ScriptProgress component in packages/theme (running, ready, failed, elapsed, actions slot) serves both ADE (AdeSetupProgress, AdeWorktreeSetup) and git-ui (WorktreeDialog, toolbar strip with an Output popover via PrepareOutput.vue, Cancel while running).
- OpsState keeps worktreePrepareStatus, StartedAt, FinishedAt and LastPath; a prepare failure stays until dismissWorktreePrepareResult() is called, while success fades after 5 s.
- The Space Git window refuses worktree.prepare by design.

### Required services (P697)

- Declaration: repo file key `services`, a list of `ScriptRef` (max 10, normal Run scripts only, unique script names; a duplicate is a problem at `/services/<i>/script`). Shared files may carry it and `configsync` syncs it as one list.
- Detection counts only runs Kira started. A script with "run in ADE worktree" off is running when any `running` run of it exists, whichever task started it. A script with it on is per mine branch of the task: each branch of the task in that repo is one row; a branch with no worktree is `noWorktree`. A ref that does not resolve is `invalid` with the `findRefScript` reason. `Service.Recover` keeps `running` trustworthy after a restart.
- States: `running`, `stopped`, `noWorktree`, `invalid`. Wire: `AdeTaskService.RequiredServices(taskId)` returns `items` (`codeRepoId`, `branchId`, `script`, `scriptId`, `params`, `state`, `problem`, `runId`); built in `ade/services.go` from `TaskBoardDeps.ScriptRuns` and `RepoServices`.
- Gate (frontend): Pinia store `adeServicesGate` (request, in-memory skipped set, `ask`, `proceed`, `cancel`, `run`), composable `useServicesGate.ensureServices`, TanStack Query `services/requiredServices.ts` (fresh fetch per ask; invalidated by script-run and repo-config pushes), dialog `AdeServicesGateDialog.vue` mounted in `AdeShell`.
- Asks before Run, session launch, branch Start, Take over, and row `!` actions. The phone never asks. Continue starts anyway and skips the task until restart; the X cancels; a row Run closes the gate and opens the script run dialog with the task, branch and params prefilled. No Cancel button beside the X.
- Read failures: the ask is advisory. A branch whose worktree or run state cannot be read is that row's `invalid` state with the error as `problem`; a failure of the whole call (task, repo or script list) makes `ensureServices` return true, so the start goes on and no caller needs its own catch.
- Tests: flow `TestRequiredServices` (adeflow, contract `ade-required-services.json`), `TestRepoServicesFile` (repoflow, contract `repo-services.json`); UI `ade-v2-required-services.spec.ts`, `repo-services.spec.ts`.

