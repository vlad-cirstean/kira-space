# Agents

Agent provider harness, hermetic launches, LLM prompt registry.

## Agent harness (P316)

The agent CLI sits behind one interface, so a second provider needs no caller change.

- `internal/harness` holds the neutral contract. `Provider` is one value with these required roles:
  `Locator` (find the CLI), `Interactive` (the PTY launch, resume, first prompt), `Sandboxed` (what the OS
  sandbox opens and denies) and `MCPHost` (MCP config, tool names, user servers, installing Kira's
  servers). Names (`Label`, `ProductLabel`, `HeadlessLabel`, `Command`), `Models` (aliases and a default)
  and `ModelLabel` are plain methods.
- Optional roles are found by type assertion, so a provider compiles without stubs: `Headless` (a streamed run with an MCP report, ADE
  steps and smart scripts; `harness.HeadlessOf`), `HookHost` (hook events for interactive sessions;
  `harness.Hooks` starts every host and composes launches by provider id), `UsageReporter` (feeds
  `agentusage`), `SessionLocator` (finds the id of a session the agent assigned itself), `CostCapper`
  (`CapsCost()`; `harness.CapsCost(p)` is false for a provider without it), `ContextKeeper` (P452),
  `Isolator` (P455, `harness.PrepareIsolation`) and `ConfigMerger`. `JSONInstaller` is optional on the
  `MCPInstaller` a provider returns, not on the provider (`internal/agentport/claude_export.go`). A provider without hooks has no
  activity icons and no finished/needs-input notes; without usage, no usage item; a smart script or a
  step with a cost cap on a provider without one is refused (`agentBlocker`, `backend.core.agent.noCostCap.body`); a script with `Smart.NoCostCap` runs there.
- `SettingsHost` (P453, optional) takes the app's agent settings: `SettingsSchema` (the provider's section of
  `settings.yaml`, self-contained JSON Schema), `RenderSettings(AgentSettings, LaunchKind) (NativeConfig, error)`
  and `KiraAdds`. `AgentSettings` is resolved env, enabled MCP servers, `Allow`/`Deny`, user hooks minus the
  provider's `skip_hooks`, and the provider's raw section. `NativeConfig` is files (role, name, bytes, `Inline`
  for a provider that takes bytes through env), env and not-applied notes; it writes nothing. `AppConfig` is the
  same after Kira wrote the files (0600): `Files` by role, `Inline`, `Env`. It reaches `InteractiveSpec.App` and
  `HeadlessSpec.App`; `Launch.ConfigFile` is the settings file the launch uses.
- `ConfigMerger` (P453, optional on a hook host) folds Kira's hooks into that file: `harness.Hooks.Compose(provider,
  terminalID, cwd, command, configFile)` returns the command, the hook env and an error. Claude's `ComposeInto`
  prepends Kira's entry to every event and wraps `statusLine`; a read or write error fails the launch.
- Claude maps `RenderSettings` to `--mcp-config` (app file joins the grant's), `--settings` (hooks, permissions,
  `model`, `statusLine`) and env. A headless render keeps the owner's `defaultMode`, `allow` and `deny` and drops `statusLine`
  (`claude -p` never runs one). A smart run takes the app settings file but never its `mcp` role: the ticked MCP set stays the owner's per-script choice. An isolated run with user MCP servers and app settings gets one merged `--settings` file.
  `disableAllHooks` stays only on isolated runs that tick a user CLI server with hermetic off (P444); hermetic runs tick app servers and take app settings.
  Details in "Agent settings (P453)".
- A missing optional role is handled per caller. Smart scripts refuse: `plan` sets
  `Preview.Blocker` to the `harness.MissingRole` text (`backend.core.agent.missingRole.body`), which covers
  Start, schedule and resume. `MissingRole` matches `harness.ErrUnsupported`.
- `Interactive.InteractiveCommand` returns a `harness.Launch{Command, Env, SessionID}`. `Env` is for a CLI
  that takes config through the environment; it never crosses the bridge. `Tracker.Prepare` keeps it on the
  pending intent and `Compose` returns it ahead of the hooks env. Continue in terminal has no `Compose`:
  `scriptruns.ResumeCommand` returns `{command, token}`, the token is `""` when `Env` is empty, else a
  single-use `LaunchTTL` token the terminal open sends back as `agentLaunchToken`;
  `ScriptLauncher.BeginAgent` checks it against the command and returns the env, a stale or mismatched
  token is the `backend.core.scriptRun.expired.body` conflict. `SessionID` is `""` when the agent assigns it
  after launch.
- A normal script's terminal launch token (`Start`, also what `Restore` issues) lives `LaunchTTL` (60 s), single-use, in memory. The window opens the terminal when it opens the tab, not at view mount, so a restored script starts at the restore click.
- Hook events carry a neutral `harness.EventKind` (`SessionStart`, `SessionEnd`, `UserPromptSubmit`,
  `PreToolUse`, `PostToolUse`, `Notification`, `Stop`, `PermissionRequest`); the values equal the wire strings, so the bridge
  and frontend see no change. A main `UserPromptSubmit` of a provider that echoes prompts
  (`harness.PromptEchoer`; Claude) sets `PromptSeen` and the mail refs found in `prompt`; the text is kept
  nowhere. Probed on claude 2.1.358: `prompt` holds the launch message and a short paste verbatim; a long
  paste (200 lines) arrives whole, wrapped in `<pasted_content id="…">` tags, its lines intact. So a ref on
  its own line is receipt. The provider maps its own names (Claude: table in `claude/hooks/http.go`,
  unknown names dropped) and sets the Go-only flags `Wakes` (tool start that arms a self-wake) and
  `NeedsInput` (notification asks the user). `agentnotify` and `Tracker.HandleEvent` read only kinds and
  flags. The frontend still reads Claude's `WAKE_TOOLS` and `notification_type` rules itself.
- Two providers ship: `internal/harness/claude` and `internal/harness/opencode`. `providers.New` is the
  single registration point (claude, opencode, then any extra). Everything provider-specific lives under
  its package: argv, stream parsing, MCP config shape, sandbox profile needs, hooks, installer and error
  texts. `harness.ResolveCLI` (`internal/harness/locate.go`) is the shared locator both use: PATH, the
  login shell, then the provider's candidate paths; each provider adds its own names and candidates.
- Rust: providers live in `kira-svc-agents` (hook role `hooks::HookHost`), the hook endpoint in
  `kira-svc-agenthooks`, the run sandbox in `kira-svc-sandbox`, the agent MCP server in
  `kira-svc-agentmcp`. The hook request checks and HTTP loop are `kira-local-http`, shared with the
  runner daemon. `kira-svc-agents` `service.rs` serves `AgentService`, the installer doors and the
  shared server and model lists; `kira-svc-agentcfg` `service.rs` serves `AgentSettingsService` and
  `AgentContextService`, writes each settings file's docs at start and watches the folders. The backend
  starts the MCP server, the sandbox's allowlist proxy and the hook endpoint before terminals and stops
  them after. The MCP server keeps a runner's grants as rows of kind `agent` in `runner_grants`. No launch
  reaches them yet: no hook token or grant is composed, the hook endpoint answers nothing and drops events,
  and the MCP server has no space or orchestrator tools. `kira-headless` swaps in the fake sandbox enforcer
  when `sandbox.mode` is `fake` and serves `Test.Sandbox` and `Test.InjectDenial` from it.
- OpenCode (CLI 1.19.5, P449) implements Locator, Interactive, Sandboxed, MCPHost, Headless, HookHost,
  SessionLocator and CostCapper (no cost cap). It has no UsageReporter. Facts about the CLI live in `opencode/facts.go`, each marked verified or
  UNVERIFIED with its probe id; Known open items lists the unverified ones.
  - Interactive: `opencode [-s <id>]`. One owner per config layer: the MCP grant rides `OPENCODE_CONFIG`,
    extra directories ride `OPENCODE_PERMISSION`, the agent context rides `OPENCODE_CONFIG_CONTENT`
    (`{"instructions":["<ContextFile>"]}`), and the hook plugin rides `OPENCODE_CONFIG_DIR` (hooks dir
    with an `opencode.json` loading `plugin.js`). No `-m`; `opencode.model` rides `OPENCODE_CONFIG_CONTENT`
    (P453); app `mcp_servers` ride a 0600 per-run file the grant joins in place (`OPENCODE_CONFIG`). Hermetic adds `XDG_CONFIG_HOME` and `OPENCODE_DISABLE_CLAUDE_CODE_PROMPT=1` as `/usr/bin/env`
    words (see "Hermetic launches (P455)").
    OpenCode assigns the session id itself, so `FindSession` runs `opencode session list --format json`
    in the worktree and takes the one session created after the launch that no other record owns. Several
    candidates yield no id (unknown), never a guess. Kira never opens OpenCode's database or config.
  - Headless: `opencode run --format json`, prompt on stdin, `--dir`, `-s` to resume, `--pure` unless the
    run loads project config. A run without user config (isolated without user MCP, `ConfigNone`, or
    hermetic) redirects `XDG_CONFIG_HOME` to a directory of symlinks that omits `opencode` and unsets the
    layer variables it does not set (`runEnv`, `scopeOf` in `headless.go`). A run without project config adds
    `--pure`, `OPENCODE_DISABLE_PROJECT_CONFIG=1` and `OPENCODE_DISABLE_CLAUDE_CODE=1`. A hermetic run with
    project config adds `OPENCODE_DISABLE_CLAUDE_CODE_PROMPT=1`. `OPENCODE_CONFIG` carries the MCP grant (several configs, including the app's mcp file, merge into
    `<last>.merged.json` beside the last one, removed on exit and by `Store.Sweep`); `OPENCODE_CONFIG_CONTENT` carries the permission document plus `instructions` when the run has a `ContextFile`.
  - Tool names stay in Kira's vocabulary (Claude names, `mcp__server__tool`) all the way to the provider.
    `permissionDoc` translates them to OpenCode permission keys (`srv_tool`, `srv_*`) and fails the run
    naming any entry it cannot translate, so a step's `allowed_tools` and `rebaseBuiltins` need no mapping
    at the caller. Pattern maps keep insertion order: OpenCode takes the last match.
  - Hooks: a Kira plugin (`opencode/hooks/plugin.js`, loaded by a `file://` plugin spec) posts to a
    unix-socket HTTP server guarded by a per-process token; plugin event names map to neutral
    `EventKind`s in `hookEvents`. No wake events.
  - `docs/DEV_ENVIRONMENT.md` lists the dev install and the probes that need no model key.
- `harness.Selector` resolves `Active()` from the `agent.provider` setting per use; an unset, unreadable or
  unregistered id falls back to `claude` with a warning, never an error. `For(id)` serves a stored
  conversation and returns `ErrProviderGone` for an unregistered id, mapped to the
  `backend.core.agent.providerGone.body` conflict. Settings validation accepts any well-formed id, so a
  provider can be removed without bricking the setting.
- Run binding: `ade_sessions` and `script_runs` store `provider`. New work uses the provider its caller
  names (table below) or `Active()`; resume, take over and Continue in terminal use the stored provider,
  even after the setting changes.
- Which agent starts a new conversation, in order: the launch's own pick (the plus menu's
  `StartAdHoc{provider}`), then the workflow step's `agent` key, then the Agent setting. Resumes never
  choose: they keep the provider that started the conversation.

  | Entry | Provider |
  |---|---|
  | "+" menu (`StartAdHoc`) | `provider` argument, else the Agent setting |
  | `StartBranch` (ADE Start) | the Agent setting |
  | Take over, resume, restart, Continue in terminal | the stored provider |
- Workflow step key `agent` (agent, review and manual steps with `session: true`; `""` removes it): a
  registered provider id, validated by the parser from `providers.New().IDs()`. The editor shows it in the
  step's Advanced section.
- `agentsvc.Service.List()` returns `Entry{AgentInfo, available}` for every registered provider, in
  registration order; `available` comes from `Locator.Available()` with no login shell. The desktop reads
  it as `AGENT_SERVICE_LIST` (`kira-ade` `plan.rs`, `kira-shell` `settings/agent.rs`). Space shows a provider `Select` in Settings, Agent (a missing provider is disabled), one
  plus-menu entry per installed provider when there are two or more, and an Agent select in the step
  editor. Studio has no picker.
- A provider that assigns its own session id headless too reports it through `Handler.OnSessionID`: the id
  comes from the first stream event, else `FindSession` after the run. A headless `ade_sessions` row may
  hold `''` until then; resume paths refuse an empty id (`backend.space.ade.sessionIdUnknown.body`,
  `backend.core.scriptRun.sessionIdUnknown.body`). A smart run stores the id from the same callback.
- Models: smart scripts store an alias in their own `model`
  field, validated against the union of registered catalogs.
- UI derivation: the bound `AgentService` (`internal/harness/agentsvc`, both apps) answers `Info()` for the
  active provider and `InfoFor(id)` for a stored one: `AgentInfo{id, label, productLabel, command,
  headlessLabel, models, defaultModel, hooks, usage}`. The frontend reads it through
  `packages/workbench/src/agent/agentInfo.ts` (TanStack Query, keys `['agent','info']`,
  `['agent','infoFor',id]`; a settings save that changes `agent.provider` invalidates `['agent']`) and
  feeds `{agent}`, `{product}`, `{headless}` and `{command}` to every catalog message as ambient defaults
  (`setMessageDefaults`), so templates need no per-call param. The phone reads `GET /api/agent/info`.
  Settings hide the hook-only notification switches and the usage switch when `hooks`/`usage` are false.
  Provider labels are plain Go strings, not catalog keys.
- Outcome and sandbox texts name the provider (`runoutcome.Agent`, `agentsandbox.Namer`).
- Still Claude-specific by nature: `internal/flowtest/fakeagent` keeps its `claude` persona (the Claude
  CLI double) beside `opencode`; real-claude tests (`apps/*/tests/claude`) test the Claude provider; the built-in tool
  vocabulary of scripts and the `--allowedTools` argv use Claude's tool names, which a provider translates
  itself (OpenCode: `permissionDoc`, P449); the `--color-agent` CSS token keeps Claude's colour value.
- Claude declares `auto_compact_window` (100000 to 1000000 tokens, CLI 2.1.316) and maps it to `--autocompact <n>` in `Script` and `InteractiveCommand`, ahead of `--setting-sources`. Per process, so tools the agent runs do not inherit it. An old CLI without the flag fails the launch loudly. Measured with `claude -p --debug-file` (effective window = setting minus 20000): the flag alone gives 280000 for 300000. An exported `CLAUDE_CODE_AUTO_COMPACT_WINDOW=150000` wins over `--autocompact 300000` (130000). Kira does not strip the variable; see Known open items.
- **TUI extra dirs (P708, CLI 2.1.330).** A TUI `--add-dir` path not trusted in `.claude.json` `projects` (itself or a parent) opens a blocking "Adding a new directory" dialog before any hook; the default answer is "No, exit". `permissions.additionalDirectories` in `--settings` grants the same access with no dialog, also under `--setting-sources project,local`; a dir in both the settings and `--add-dir` still prompts. `claude -p --add-dir` never prompts. So `InteractiveCommand` sets `Launch.AddDirs` and writes no flag; the hook listener puts the dirs into the launch's one settings file (`ComposeInto`, else its per-terminal `settings-<id>.json`). Headless keeps `--add-dir`. With no listener the dirs are not granted (logged), never passed as a flag. Kira never writes trust into the user's `.claude.json`.
- `ContextFile` (P452): neutral field on `InteractiveSpec` and `HeadlessSpec`, path of the agent context snapshot. Only the provider maps it. Claude: `--append-system-prompt-file '<path>'` in both builders, flag name in one constant (`appendSystemPromptFileFlag`). The flag is hidden from `claude --help` but present in CLI 2.1.316 (named in the `--bare` help, strings in the binary). Rejected: `--append-system-prompt` (text in argv, visible in `ps`, size-limited), a generated `CLAUDE.md` plus `--add-dir` (also loads the dir's other files).
- OpenCode `ContextFile` (P452, verified on 1.19.5, Q-OC1 to Q-OC4): `instructions` in `OPENCODE_CONFIG_CONTENT`; the file's text reaches the model. OpenCode re-reads it on `run -s`, so it does not implement `ContextKeeper`: a resumed OpenCode session sees an edit. Observed on a stub provider with a throwaway HOME: `~/.config/opencode/AGENTS.md` and `~/.claude/CLAUDE.md` did not reach the request; the config dir's `AGENTS.md` did (P455 data).
- `ContextKeeper` (P452): optional role, `KeepsContextOnResume() bool`. Only Claude returns true: `--system-prompt-snapshot` is on by default, so a resumed conversation keeps its recorded prompt until it compacts. Feeds the editor's resume note.
- A smart script has a budget (0.05 to 25 USD) or `Smart.NoCostCap` (budget stored as 0; a bool, since a stored 0
  otherwise means the default). OpenCode has no cap, so it runs only `NoCostCap` scripts; Claude enforces a set budget.
- `Isolator` and the `Hermetic` spec fields: see "Hermetic launches (P455)".
- Add a provider: implement `harness.Provider` and any optional roles in `internal/harness/<id>`, add it to
  `providers.New`, and keep its CLI strings and error texts inside its package. No caller changes.
- Test: `flows/harnessflow` `TestOpenCodeProvider` and `TestOpenCodeHeadless` drive OpenCode against the
  `opencode` persona of `internal/flowtest/fakeagent` (`WithOpenCode()` puts it on PATH): list, per-launch
  pick, plugin events, take over, the cost-cap and tool refusals, the late id, `-s` resume and a lost
  conversation. `TestHermeticOpenCode`, `TestAgentContextOpenCode`, `TestAgentSettingsOpenCode` and
  `TestAgentPortOpenCode` cover hermetic launches, context, settings and import/export.
  `internal/harness/opencode/parse_test.go` covers the parsers and `permissionDoc`.
  `flows/harnessflow` `TestLeanProviderSeams` registers `fakeprovider.Lean` (id `fake-lean`: no
  structured, headless, hooks or usage; launches carry env; the `kira-fake-agent` persona assigns its own
  session id into `sessions.jsonl`, which `FindSession` reads) and drives env delivery, Continue in terminal
  token reuse, the late id and each missing-role path.
- Test: `flows/harnessflow` `TestSecondProviderRegistered` registers `internal/flowtest/fakeprovider`
  (id `fake`, models `fast`/`deep`, no hooks, no usage; interactive sessions run the `kira-fake-agent`
  persona) and drives a smart script, an interactive session, resume after
  a switch, unknown-id fallback and provider-gone. UI half: `tests/ui/agent-provider.spec.ts`.

## Hermetic launches (P455)

`agent.hermetic` (default false since P588, true before; per app kira.db; Space switch in Settings, Agent; Studio always on) makes a Kira
agent launch skip the user's CLI config. Config the run needs comes from Kira: app `settings.yaml`, the grant's MCP
config, project files.

- Seam: `InteractiveSpec.Hermetic` and `IsolationDir`, `HeadlessSpec.Hermetic`. A provider implements `harness.Isolator`
  to take a per-launch dir; `harness.PrepareIsolation` makes `<stem>-iso` (`IsolationGlob`) under the agent dir and
  returns its release. The release rides the caller's release chain (ADE `bindTUI`, scriptruns, headless end), not
  `Store.Track`; `Sweep` removes leftover `*-iso` dirs at start. Refused with `UserMCP`.
- Claude: `--setting-sources project,local`, env `ENABLE_CLAUDEAI_MCP_SERVERS=false` and
  `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1`, and `claudeMdExcludes` for `~/.claude/CLAUDE.md` in the app settings file (a repo under `$HOME` loads
  that file as its ancestor's project memory even without the user source, C9, found by `TestHermeticSession`).
  claude honours only the last `--settings` flag, so `agentcfg.Prepare` writes the file on every hermetic launch,
  also with no `settings.yaml`. Local-scope MCP stays (Q4). Isolated (headless) runs keep `''`;
  `ade.headlessSettingSources: user` gives `''` under hermetic. Facts C1 to C9 in `claude/hermetic.go`.
- OpenCode: `XDG_CONFIG_HOME=<iso>/xdg`, a dir linking every `~/.config` entry except `opencode`, plus
  `OPENCODE_DISABLE_CLAUDE_CODE_PROMPT=1`. Words go on `/usr/bin/env` after the login profile, with `-u` for layer vars
  the launch does not set. Probes H-OC1 to H-OC5 on 1.19.5 in `opencode/facts.go`; `TestHermeticDebugConfig`.
- Ticked MCP servers: `agentcfg.ServerSource{Store, Hermetic}`. Hermetic: servers come from `settings.yaml`
  (`<Stem>-app.mcp.json`, secrets resolved and masked), `McpServers()` returns `source: "app"` with no status, a name
  missing from the app settings blocks the run. Off: the CLI list (`source: "agent"`, P444).
- Tests: `claudeflow` `TestHermeticClaude`, `harnessflow` `TestHermeticOpenCode`, Studio `TestHermeticStudio`;
  real `TestHermeticSession`.

## Agents use Kira correctly (P824)

Kira derives nothing from agent content (links, notes, status). Every change here makes the agent's own call or edit
easier, or its error clearer.

- One source per fact. `headless.space.instructions` (MCP Instructions): when to call `state`, names the worktree helpers.
  `headless.space.suffix`: the git offers. `headless.space.files`: file rules, README holds the format. Each `state` action line starts
  with when to call it.
- Git: Bash and exec. Prompts offer Bash for any git or gh command (Kira follows switches, renames, rebases and
  worktrees made there; the task worktree folder is the default place) and exec git
  outside a sandbox, open to every task agent. Kira refuses none of it: results carry `note:` lines. Bash git is not denied;
  Kira follows HEAD moves and adopts a worktree added in Bash. Only the owner's exec rules ask or deny.
  exec's grammar is `fetch`, `pull`, `push`, `push --delete`, `clone`, `ls-remote`, `remote show`; known flags pass (`gitFlagSpecs`; a separate value argument is consumed as git reads it); a flag Kira cannot classify must attach its value (`--depth=1`), and a few that run a program or name a URL are denied. Git runs in the registered repo's or worktree's root, never in a nested repo below it.
  An undeclared registered repo is declared on its first git use. See `ade.md` "Git: Bash and exec".
- Task files. `links.yaml` is always written (`links: []` when empty); its header and the README name the entry shape
  (`taskfiles.LinkEntryExample`). `parseLinks` (agent path only) takes a missing `kind` as `link`, a missing title as
  URL host plus path (or the ref), a bare URL item as a link. Unknown keys and bad kinds name the valid ones
  (`ReportableKinds`). A restored Kira-owned file says where the text goes (`taskfiles.RestoreText`).
- Post-compaction reminder, prompt `space.compact.reminder` (vars: task folder, task worktree folder, live steps, kind note for a review or no-git-tracking task). Answered when the
  session starts after a compaction: the hook listener asks `Tracker.Answer`, whose compact handler
  (`TaskBoard.OnCompact`) renders it with `stepsBlock`, and the provider codec hands it back (Claude
  `additionalContext` of the `SessionStart` hook, lands at the tail of the compacted context; OpenCode: the plugin
  posts `session.compacting` and pushes the text into `output.context`). Any session of a task with a folder
  gets it; headless runs have no listener and get none. An orchestrator session also gets the playbooks folder and an `agent.spawn` line (vars `Orchestrator`, `Playbooks`); the same folder rides the task-files line at its start. Real test `TestCompactReminder`.
- Session start brief, prompt `space.session.brief` (task title, role, step, repo, branch and worktree, task folder, worktree folder, handover draft, playbooks, parent task; at most 8 KiB). `harness.Answerable` takes a `SessionStart` whose source is `startup` or `clear` (`compact` gets the reminder, `resume` nothing: the conversation holds it). `Tracker.Answer` calls `TaskBoard.OnBrief` (`ade/brief.go`). The `startup` of an unedited branch Start stays unanswered: its first message already says it (`PrepareArgs.Briefed`). It lands as tail text and starts no turn. OpenCode takes no answer at start, so each launch writes the text to `<stem>.brief.md` (0600, removed with the launch, swept by `Recover`) and `instructions` lists it after the agent context file. Real test `TestAdeSessionBrief`.

## Kira never blocks agent tools (P901)

Owner 2026-12-17: Kira only tracks what happens. Prompts offer, never forbid: `scripts/checks/prompts.ts` fails
a Space default with never, only through, not in Bash or change nothing; `TestSpacePromptsOffer` checks the rendered
prompts. An agent may use any tool or command the owner has not denied.
Kira adds no rule, gate, refusal or sandbox the owner did not configure (N25).
One hook answer allows: a `PermissionRequest` (`harness.EventReadRequest`) of an orchestrator's `Read` or `Grep`
inside a folder of a child task on this computer is answered `allow` (`ade.TaskBoard.OnReadRequest`), so a child
created after launch is readable without a prompt. Any other request gets no answer, never `deny`. The request
changes no activity state and records nothing. An owner `deny` rule still wins (probed on claude 2.1.358).
Kira adds no deny, disallow, permission mode or refusing hook answer to an agent's own tools (Bash, Edit, Write,
WebFetch, MCP servers, any built-in) on any launch.

One named exception (owner 2026-12-31): every task launch denies the built-in `Edit` and `Write` on the files only Kira
writes (`taskfiles.ReadOnlyFiles`: `README.md`, `state.yaml`) in the task's folder and each granted child
folder. Two parts: the rules (`ade.taskFolderDenies`, appended in `prepareWithGrant` before the owner's sandbox rules)
and the watcher, which puts the files back after any other write. The rules name exact files; the rest of the folder
stays writable.

Owner-set rules pass through unchanged. Owner-set means one of (`Agent rules` settings, `agent.stopGate`, `confirmTaskCreate`, `stepAgentsSpawn`, count too):

- the owner's own agent config files (`~/.claude/settings*.json`, project `.claude/settings*.json`, OpenCode config):
  Kira reads them, never writes them;
- Kira's agent settings file `settings.yaml` (`internal/agentcfg`): `permissions.deny`, `permission_mode` and tool
  lists render verbatim;
- a confinement the owner picked: the task's sandbox (launch menu: access, harden, network, hosts; default access `off`, network `on`), a smart script's ticked tool list (none ticked: the provider's default tools);
- approval policy on Kira's own tools (connection MCP modes, `dbMcp.execRules`, approval cards): the owner decides.

A literal rule built in Kira code is Kira-originated and forbidden. Refusals of a request to Kira's own MCP tools
(exec grammar, `state` checks) stay; they name the fix. The `Stop` hook `block` exists only with the owner setting `agent.stopGate` on (default off): it hands the gate text once and the next stop
passes; it refuses no tool. Off, the stop passes and the board shows a reminder. The stop answer is not ported yet; the phase that ports it adds the Rust guard rule.

History: `Bash(git:*)` dropped in v0.3.31, re-added as `GitBookkeepingDenies` through `--disallowedTools` in v0.3.36,
removed in v0.3.39. Guard N25 (`scripts/check-conventions.ts`) covers Go and the Rust crates
that launch or configure agents (`kira-svc-agents`, `-agentcfg`, `-agenthooks`, `-agentmcp`, `-agentport`,
`-sandbox`, `-scripts`, `-scriptruns`, `-settings`, `-terminal`, `-runner`, `kira-runner*`, `kira-assembly`,
`kira-ade`). It fails a deny-list or disallowed-tools write, a block flag or key, a refusing hook answer, a tool
rule literal, a denial function with a bare tool literal and a hard-coded sandbox. In Rust it also fails a
permission-mode write, a narrowed tool list and any `"deny"` literal. Only exact lines pass
(`AGENT_BLOCK_LINE_ALLOW`, `N25_RUST_LINE_ALLOW`, no whole-file allow). It also fails an exec default of Ask or
Deny, a forced exec prompt, and an exec-unknown default or stop gate set on (`ownerSettingHits`). An owner instruction that a path goes through a Kira tool is prompt text,
never a deny.

## App prompts (P271)

- Never vary the cached prefix per turn (system prompt, appended context file, MCP Instructions, tool list and
  descriptions); dynamic reminders append at the tail only (`SessionStart:compact`, tool results). No per-turn hook
  (`UserPromptSubmit`, `PostToolUse`) carries reminder or state text.
- `kira-agent-texts` holds every LLM prompt and LLM-facing instruction both apps send. Go `internal/llmprompts` holds only the Go block's texts (`dbmcp.*`, each once in `block.json`, which both languages embed); `kira-svc-prompts` is the popup router, not this registry.
- The registry (`apps/kira-space-gpui/crates/kira-agent-texts/src/registry`) is the only place with prompt text besides `block.json`; 140 entries, each a typed handle `Prompt<V>` with `text(source, vars)`, and `NoVars` for entries without variables.
- User-authored text (smart-script bodies, workflow step prompts), tool and server names, tool error strings and result data formatting are kept out of the prompt registry.
- Prompt kinds are system, message, suffix, instructions, tool, argument (one MCP tool property description, with Parent tool and Field), toolResult, and fragment (included via {{template}}).
- Each agent-facing rule is stated once, as a `space.rule.*` fragment (git local, bookkeeping, network, rebase base, finish, folder, links); composites include it with `{{template}}`. `RequiredFragments` keep only finish, status, folder, links, playbooks and stopAgain where listed; the git fragments are optional in an override, so one that drops them is accepted. `TestOneRuleSource` fails when another entry restates a rule phrase.
- Go `InputSchema[T]` sets each tool property's description from its argument entry, a mismatch panics at server build, and jsonschema tags are not used.
- Prompts use Go template syntax, one set per resolve, with only the funcs inc and join; an entry with no variables and no `{{template}}` in its default is literal and never parsed.
- `apps/kira-space-gpui/crates/kira-agent-texts/testdata/registry.json` holds every default and its rendered example as data; after an intended default change rewrite it with `KIRA_CONTRACT=write`. Go tests read it through `internal/flowtest/agenttexts`.
- A render for Settings Preview wraps each string variable in marker runes and splits, so resolved values carry VarText; a failed self-check returns one literal part.
- Prompt overrides are stored in <home>/config/prompts/llm-prompts.json (~/.kira-space/), written through `internal/fileservice` at mode 0600, shaped {version, revision, overrides: {id: {text, defaultHash, updatedAt}}}.
- Saving the default text removes the override; override text must be 1 byte to 32 KiB.
- A prompt change carries baseHash, and a stale one is refused with E_CONFLICT.
- If the store file is corrupt or an override no longer validates, the default is used, a warning is logged, and it is flagged in Settings (storeError, invalid); defaultChanged flags an override made against an older default.
- Validation (`validate_overrides`) requires that the template parses, every `prompt:"required"` variable is referenced, every required fragment is included, and it executes against example vars.
- There is no global prompt source: a consumer gets a `Source` (`resolve`, `revision`). The store stats the file per resolve and re-reads on mtime or size change.
- The Go block holds the overrides as the backend last sent them: in `DoorLife.Start`, then `DoorTexts.Changed` on each change (an in-app save, config sync, a hand edit of the file). It falls back to its own default for an override it cannot render, which includes one that includes a non-block entry.
- Every consumer resolves per call, so an edit applies on the next call.
- dbmcp and agentmcp rebuild their MCP server when Revision() changes.
- LlmPromptsService (List, Save, Preview) exists in both apps and emits event kira:llmPrompts:changed with {revision}; Save is all-or-nothing with per-id errors returned as an E_BAD_REQUEST payload.
- Preview with real vars renders prompts in the editor, so no TypeScript copy of a prompt exists.
- Settings has a Prompts section (`kira-shell/src/settings/llm.rs`) for the app prompts.
- The `prompts` member of `lint:rules` runs `checkprompts` (a jsonschema tag, an `mcp.Tool`/`Prompt`/`PromptArgument` Description or `mcp.ServerOptions` Instructions in Go not from `llmprompts`) and `scripts/checks/prompts.ts` over `registry.json`.
- The script fails a copy of a registry default (first 48 characters; whole text when 24 to 47) in a non-test .go, .ts, .vue or .rs file outside `kira-agent-texts`, `internal/llmprompts` and `internal/flowtest`.
- It fails a default containing a filler word (e.g. please, just, simply, basically, actually, really, very, of course, certainly, kindly, in order to, make sure, note that, it is important, you should, feel free, →) outside template actions, backticks and double-quoted spans.
- It fails an entry whose rendered example exceeds its line in `apps/kira-space-gpui/crates/kira-agent-texts/testdata/budget.tsv`; it is a ratchet, so a new prompt needs a line and a longer one a visible diff.
- Prompt defaults (P289) follow docs/WORKING_AGREEMENT.md Communication style: fragments, imperative, no filler.
- When tersening prompt defaults, keep verbatim: the secrets clauses, the dbmcp.instructions permissions and masked-columns sentences, error strings, negations, numbers, template actions, and the fakeagent match keys.
- `cargo run -p kira-agent-texts --bin prompt-sizes` prints sizes; -snapshot f.json writes defaults and sizes; -compare f.json prints before/after per id and fails on a lost protected token, with allowed losses in `apps/kira-space-gpui/crates/kira-agent-texts/testdata/allowed-losses.tsv`.
- Protected tokens checked by -compare are actions, numbers, quoted spans, identifiers, tool argument names and negations.
- The P289 terse rewrite reduced the registry from 126 entries' 30567 to 29507 characters (-3.5 %), -6.0 % over the 52 rewritten entries.
- `LlmPromptsService` and the overrides published for the Go program are `kira-svc-agent-texts`.
- Rust renders the same Go template syntax with `gotmpl`, which only `kira-agent-texts` uses. Differences from Go: `urlquery` takes one argument; a record printed whole (`{{.Files}}`) shows as a map; only an unknown field's render error has Go's line and column; output is capped at 1 MiB and a `range` at 100,000 rounds.

## Agent MCP grants on a runner (P842 Part 13)

- A grant carries `RunnerPort` when its agent runs on a kira-runner: the MCP config then points at the runner's loopback proxy and the grant persists (`agentmcp.Options.Store`, table `runner_grants`, salted hash only). `agentmcp.Server.Restore(session)` registers it again after a restart so the agent's token keeps working; the grant ends with its session. Details: `docs/architecture/runner.md` "MCP proxy, persisted grants, decision hooks".

