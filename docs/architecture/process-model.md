# Process model

Processes, boot, lifecycle, resource metrics, updates and install stepping.

## Process model

Two processes for the Studio and Api modules: the **webview** running the Vue renderer, and the
**Go shell** owning the window, all app state, and now every database driver too. **As of P100,
this is the whole of Kira Studio's own process model** — the git module moved out entirely into
Kira Space, a separate app with the identical two-process shape (see Git module, [`git.md`](git.md)).

```
┌──────────────────────┐
│  webview             │
│  (Vue renderer)      │
└──────────┬───────────┘
           │
           │  control: generated Wails bindings
           │           (HTTP to /wails/runtime)
           │  data:    one "engine" stream — a held poll/send pair on
           │           desktop, a real WebSocket only in a -tags server build
           │
┌──────────┴───────────┐
│  Go shell (Wails v3) │  window, menus, SQLite, settings, op log, keychain,
│  apps/kira-space    │  pre-connect, every adapter, cache, metrics
│  main.go + appwire   │
└──────────────────────┘
```

**Why there used to be a separate engine process, and what P58f gave up to remove it.** Driver work
(socket reads, protocol parsing, row decoding) is CPU-bursty; a Node child process kept it off the
shell's window/menu handling and off the webview's frame budget, at the cost of the JSON-inflation
hop below and the packaging/vendoring machinery P58f deleted. P58 (`docs/HISTORY.md (v1 P58)`
D16) traded that process isolation for one fewer process, in-process encoding (below), and no
native-module packaging story — the real loss, not papered over: **an adapter panic used to kill
only the engine child** (`E_ENGINE_DOWN`, every connection errors, the window/tabs/settings/op log
all survive); now every adapter call runs behind a `recover()` at the op boundary
(`adapterhost.Host.safeRun`), which converts a panic into a failed op (`E_INTERNAL`) for that one
call instead of taking the whole app down — but a panic *outside* that boundary (a goroutine an
adapter spawns and never joins, for instance) still can. This does not restore the old isolation;
it converts "the app disappears" into "one operation failed" for the panics it catches.

**One process for all connections**, same as before: there was never one V8 isolate per connection,
and no per-connection Go process exists either — the adapter host multiplexes every open
connection through its own registry and cache regardless of how many are open at once.

**Keep-awake is a short-lived child process the Go shell can spawn**, beside
`internal/startupfail`'s `osascript`/`pbcopy` (`gitvsix`'s `code` spawn went with the git module, P100, and is gone entirely as of P243 Part 2). `internal/
keepawake` (repo-root as of v1.9 P116, shared by both apps rather than Kira Studio-only) composes
independent, level-shaped reasons onto one `Controller`, a set of held reasons rather than a
refcount (a refcount double-acquires the moment either source re-asserts a level it already holds).
The titlebar toggle is the manual reason in both apps. The agent reason is Kira Space only (P188):
Settings leaf `agent.keepAwakeWithAgents` (Agent pane), applied by the package-level
`bridge.KeepAwakeRecompute` against the live count of terminal-registry agent sessions. It emits `ChannelKeepAwake` only when the agent reason flips. Triggers:
terminal `Registry.OnChange`, ade board `OnSessions`, `SettingsService.OnChanged`, boot. Kira Studio
has no agent reason and no such setting (migration `0032` deletes the stored row). While the set is
non-empty, macOS runs
`caffeinate -i -s -w <our pid>` as a child process — argv-only, no shell, the only variable in the
line is this app's own pid; `-w` makes `caffeinate` exit on its own if the app crashes, so a missed
teardown can never orphan an assertion that keeps the machine awake forever. `-s` (system sleep) is
honoured only on AC power, a macOS constraint `-i` (idle sleep) does not share; the titlebar
tooltip and the Settings helper text both state this rather than promising more than `-s` delivers.
A live `caffeinate` process's assertion does not reliably survive a sleep/wake cycle (confirmed
against Orca, `stablyai/orca`), so `internal/shell.AttachSystemWake` — modelled on `AttachReopen`,
registering the listener is what makes Wails post `events.Mac.ApplicationDidWake` at all, called
from both apps' own `main.go` — re-arms the assertion (release, then re-acquire) on every resume, a
no-op while nothing is held. Every non-darwin build gets a documented no-op driver instead: the
titlebar hides its button outright rather than offering a control that does nothing, and Kira
Studio's titlebar toggle is its only reason.

**Hook monitoring is a shared, host-wired package (P127), now the Claude provider's optional hook role (P316).** What was Kira Studio's own
`internal/agenthooks` (P86-P126: the local HTTP listener a Claude Code hook shells out to, plus the
bridge glue that started it, composed a tab's launch and projected running sessions to the
renderer) moved to repo-root `internal/agenthooks`, then (P316) to `internal/harness/claude/hooks` — `Server` (start/stop/status, plus
`Compose(terminalID, cwd, command)` for the `--settings` flag and hook env a launcher adds to a terminal command), the
socket protocol and its documented bounds (one connection at a time, bounded event size). The
renderer-side reducer and store hoisted the same way, to
`packages/workbench/src/state/{agentActivity,createAgentSessionsStore}.ts`; the wire types both
sides share stayed at `packages/shared/domain/agent.ts` (unmoved — already shared, P86); the two
event-channel strings hoisted to `internal/appevent`. What a host app still supplies itself: the
on/off setting (if any), the bound service surface a hook's own launch reaches, and wiring
`harness.Hooks.Compose`'s result into its own `TerminalService.Open` — never `Compose`'s env
map directly, since `KIRA_AGENT_HOOK_TOKEN` must stay inside Go. **Kira Space is the first, and so
far only, consumer (P129 Part 1)** — Kira Studio dropped its own bridge/UI/settings leaves at P127
and wires none of this; the agent keep-awake reason is Kira Space-only (above, P188). Kira Space's `internal/appwire/wire.go` (`wireTracker`) starts the `harness.Hooks` hub, which starts each provider's `harness.HookHost`,
unconditionally, with no on/off setting of its own (P129 Part 1's own posture: a start failure —
`curl` missing, a bind conflict — is logged, never fatal, and sessions still spawn and track with
activity icons simply absent). `hookEvents` (`internal/harness/claude/hooks/config.go`) now also asks Claude
Code to fire `UserPromptSubmit`, the one hook event P127's own set left out — `reduceAgentActivity`
(below) is its first consumer. `AgentEvent` gains `lastAssistantMessage` (P238; Stop's reply text, bounded to 200 bytes on a rune
boundary like `message`; `packages/shared/domain/agent.ts`).

**Hooks reach only Kira Space sessions (P233).** Nothing in either app writes Claude Code hooks into
the user's `~/.claude/settings.json`, project `.claude/settings(.local).json` or any other settings
file (audited: no writer exists, and none ever did). Hooks ride `--settings <hooks.json>` plus the
`KIRA_*` env on launches Kira Space composes, from a private temp dir deleted on `Close`. The shim
exits 0 before any request unless `KIRA_AGENT_HOOK_TOKEN` and `KIRA_TERMINAL_ID` are set, so a
`hooks.json` or copied entry loaded in the user's own sessions is inert. For an agent on the runner
(P842 Part 12) the same shim posts to the runner's hook relay: `KIRA_AGENT_HOOK_SOCKET` and
`KIRA_AGENT_HOOK_TOKEN` name it, and `docs/architecture/runner.md` has the rest. MCP registration
(Settings > Studio MCP) is a separate, explicit user action that edits
`~/.claude.json` through the `claude` CLI and is out of this rule. Real-flow proof:
`flows/claudeflow` (fake HOME, seeded settings, byte snapshots).

**Hook event order (v0.3.11).** `harness.Hooks` hands events to `eventQueue`: one lane per terminal, drained by
a goroutine that exits when the lane is empty (cap 1024 per lane), so `OnEvent` runs in arrival order per
terminal and a slow handler (notification, main-thread probe) delays only its own terminal. Hooks answer
with content only for a main-session `Stop` and a `SessionStart` with source `compact`
(`harness.Answerable`): `hookhttp.Handler` calls `HookOptions.Answer` synchronously, encodes non-empty text
through the provider codec, and does not deliver a blocked `Stop` (not a turn end). The wait is bounded (shim
`--max-time 3`, request header `X-Kira-Hook-Timeout: 2`) and fails open: no text, a timeout or a lost reply lets the
agent proceed. Every other event replies 200 empty and the shim prints nothing. The 200 goes out
after the event is queued, so an accepted event can be lost if the app crashes. `Hooks.Stop` closes
the listeners, then drains the queue; `appwire` stops it before `Tracker.Close`. Tests call
`AgentHooks.Flush()` to wait for every lane. The Tracker learns a stopped session's id in the background
(`learnAsync`, awaited by `Close`).
Agent CLI resolution (`harness.locate`) runs the PATH and candidate lookup fresh on every launch; only the
login-shell probe result is cached, per name, PATH, SHELL and candidates when no `CLIDeps` seam is set. A hit is
stat-checked; a miss is never cached.

**`reduceAgentActivity`'s own phase lattice gained a fourth value, `waiting` (P129 Part 1 §4.8).**
`AgentActivity` gained `wakeArmed` (sticky across a turn, set when a `PreToolUse` names `Monitor` or
`ScheduleWakeup` — the two tools an agent uses to arm a wake-up rather than end its turn for good)
and `at` (every event's own receipt time, including one that leaves `phase` unchanged). `Stop`
resolves to `waiting` instead of `idle` when `wakeArmed` was set, then clears it; `UserPromptSubmit`
(the new hook event above) is the one reliable "working" start for a turn that answers in plain
text with no tool call, and always clears whatever `wakeArmed` the previous turn set. A
`Notification` carrying `idle_prompt`/`auth_success` leaves `phase` (and `message`) unchanged — an
idle session polling for a wake-up is not "needs input." **Known limitation:** a `Bash` call cannot
arm `waiting` even when its own command is really a background watcher script, since `tool_input` is
never decoded (P86's own privacy rule, restated in [`known-open-items.md`](known-open-items.md)) — only `Monitor`/
`ScheduleWakeup` by name can.

**Background work and subagents (P610).** `SubagentStop` is a registered hook event. The `/hook`
handler decodes `agent_id` and `background_tasks` as `id`, `type` and `status` only; `command` and
`description` stay undecoded (P86 rule). `AgentEvent.Background` counts tasks with status `running`
or `pending`, set on `Stop` and `SubagentStop` only. On `SubagentStop` the stopping subagent's own
entry is skipped: the payload still lists it as running. An event with `AgentID` set is a subagent
event: it never arms a wake and never posts a finished note, and moves the reducer phase only for a
non-idle `Notification` (enters `attention`, and posts a needs-input note) or a `PostToolUse` that
leaves `attention`. Whether Claude tags a subagent's permission prompt with `agent_id` is unverified
against real `claude` (`TestHookBackgroundTasks` does not pin it). A main `Stop` with `Background > 0` posts no finished note. In the reducer an `idle`
phase with `background > 0` shows `working`; `waiting` wins over background work. `SessionStart`
and `SessionEnd` reset the count. Pinned by `TestHookBackgroundTasks` (real `claude`).

**The renderer talks to Go over two planes.** The **control plane** is the Wails-generated
TypeScript bindings under `apps/kira-space/frontend/bindings/…/internal/bridge/` (git-ignored, regenerated by
`wails3 task common:generate:bindings`, which `scripts/setup.sh` calls), which `apps/kira-space/frontend/src/studio/bridge/control.ts` calls as plain
typed async functions — `AppService.Info()`, `ConnectionsService.List()` — resolving under the hood
to HTTP calls against the local `/wails/runtime` endpoint driven by `/wails/runtime.js`
(`@wailsio/runtime`). That specifier is a literal URL the app itself answers — Wails serves its own
runtime bundle there — not a package the build resolves, so `vite.config.ts` marks `/wails/*`
external. Vite's dev server still has to resolve it at transform time, which is what
`apps/kira-space/frontend/wails/runtime.js` is for: a file at exactly that path under the Vite root, so the
rewritten import URL stays `/wails/runtime.js` and `wails3 dev`'s asset server (which answers
`/wails/*` itself and proxies only the rest to Vite) keeps serving the real bundle. Every call is
wrapped in one `unwrap()` normalizing a Go-side error into
the `{message, code}` shape the renderer already branched on.

**The control plane has its own undocumented size behaviour, measured once (P3) rather than
inherited by accident.** A bound call's serialized argument body over 512 KiB
(`@wailsio/runtime`'s `CHUNK_THRESHOLD`) is sliced into 512 KiB pieces and `await`ed **serially**,
one `fetch` per chunk — and the Go side (`pkg/application/transport_http.go`) refuses an assembled
body over **64 MiB** outright (`"assembled body too large"`), after holding it simultaneously as a
JS string, a `Uint8Array` and a Go `[]byte` before `encoding/json` ever parses it. So a 20 MiB
file base64-encoded (~26.7 MiB) would cross as 54 sequential round trips before a byte reaches Go,
and a 50 MiB file could not cross the control plane at all — a hard ceiling with no `E_TOO_LARGE`
of its own to explain it. This is exactly why the HTTP request body's file modes (P3: form-data
file fields, the binary body) and the pre-existing S3 object upload both cross the wire as a short
local **path** instead of the file's own bytes: Go opens and streams the file itself
(`internal/httpclient/body.go`'s `buildFormData`/`buildFile`, mirroring `internal/adapters/s3/
transfer.go`'s `openUploadBody`), so an upload's size stays bounded by the filesystem, not by this
512 KiB/64 MiB arithmetic, and a multi-GB file becomes one ~200-byte control call rather than hundreds.

The **data plane** is a single named
stream, `"engine"`, opened once per page load by `apps/kira-space/frontend/src/studio/bridge/port.ts` via
`Stream('engine')`, carrying binary FlatBuffers frames for bulk payloads (grid pages, tree
results) — requests are still plain JSON text (P11 D3); only responses and events are binary.

**The data plane is not a WebSocket, on the build that ships (P4 F2, F3).** `Stream`
wraps Wails' own transport, and which transport that is depends on the build tag. A desktop build
(what this app ships) has no local listener at all: the frontend holds open `GET
/wails/stream/poll` (up to 20 s) until the Go side has a frame to deliver, and posts outbound
frames to `POST /wails/stream/send` — both over the asset server's custom URI scheme, deliberately,
so no local TCP port is open for another process on the machine to reach. `WailsSocket` wraps
that poll/send pair in the same `readyState`/`onmessage`/`send()` shape a `WebSocket` has, which is
why the frontend code reads as if it were talking to one — but a real, on-the-wire `WebSocket` only
exists in a `-tags server` build (`apps/kira-space/tests/e2e-real/studio/` builds with that tag; the
packaged app does not), where the identical application code runs unchanged over a real
`net.Listener` instead.

- The Go data plane is a server: HandleDataFrame in apps/kira-space/internal/adapterhost/dataframe.go parses only each inbound frame's op (and connectionId for connection-scoped ops) to route it, then answers every op in-process via adapterhost.Dispatcher.
- Data-plane responses and events are encoded as one FlatBuffers Frame with file identifier "KIF1", whose offsets/truncated vectors are [uint] so decodeFrame in packages/shared/protocol/frame.ts reads each chunk's four buffers as zero-copy typed-array views, not base64 decode-and-copy.
- Requests from renderer to Go still travel as plain JSON text; only responses and events are FlatBuffers.
- The engine is the Go process itself, so ping is answered locally and the status pill's pid is the process's own os.Getpid().
- cache:stats and cache:clear are answered locally, merging both caches' counters while reporting the configured budget once, not doubled.
- adapterhost.Session owns a single bounded queue (64 frames / 32 MiB) drained by one goroutine into the renderer's Send, so exactly one goroutine calls the renderer connection's blocking Send.
- enqueueResponse blocks for room on a full queue instead of dropping, because a dropped response could never settle its pending request, which has no client-side timeout.
- Only enqueueLocal's unsolicited events (cache:stats) drop on a full queue, since the next one supersedes it.
- For a single oversized response, dataframe.go's respond refuses a payload over maxDataFrameBytes - 4096 with a visible error before building the frame, strictly inside Wails' 64 MiB hard cap (streamMaxFrameBytes).
- For sustained throughput the transport-level bound saturates first: Session's 32 MiB/64-frame queue sits in front of Wails' smaller 8 MiB/256-frame per-connection window, acting as a shock absorber; the producer blocks only once the queue backs up.
- Inbound (renderer to Go) has no app-level queue; Wails' limit (256 frames / 8 MiB) answers 429 rather than blocking, because the held poll request is the transport's scarce resource.
- The control plane stays JSON while data-plane responses and events are FlatBuffers; gRPC cannot run over the custom-URI-scheme transport the app ships on.
- FlatBuffers was chosen over Arrow IPC because Arrow pays a 400+ byte schema tax on every independent frame, needs four hand-built accommodations, and its JS package is 51.4 KB gzip; FlatBuffers sends no schema, costs +0.01–1.7% over raw bytes, and its JS runtime is 2.7 KB gzip.
- Cap'n Proto was rejected: comparable wire overhead but no public untyped builder in its JS tooling and a thinner ecosystem.
- internal/page's encode cost came from custom MarshalJSON boundaries plus encoding/json re-scanning; removing both Marshaler boundaries is byte-identical on the wire, 6–15x faster to encode, and cuts allocation from 2.3–3.8x frame size to 1.00x.
- The network-split answer is the -tags server build tag, which runs the same StreamSession application code on a real net.Listener with Stream as a WebSocket, hidden behind the Send([]byte)/Receive() ([]byte, error) seam.
- The server build tag provides no authentication, and three flows still assume Go side and user share a machine: FilesService.ChooseSave's native dialog, the OS keychain in internal/secrets, and internal/preconnect's locally-supervised processes.
- P4's hand-built binary envelope proposal is superseded by FlatBuffers (P11), since a generator-enforced alignment rule beats a comment enforcing one; no hand-built envelope remains to build.
- Each app's internal/appwire owns the object graph; Build(Options) wires every service and returns *Wired, whose Bound() is the registration list and BeforeFlush and Teardown are the ordered shutdown.
- appwire Options carries the OS seams main.go owns (DB, repos, emitter, dialogs, keep-awake driver); Studio adds cipher, authorizer and MCP installer; Space adds browser, git Locator, mobile assets, LAN seams, GhLocator and TrackerGrace.
- main.go keeps the Wails app, windows, menu and startupfail; Space's appwire also has BindShell (window hooks) and StartMobile. Production and both flowharness packages call the same Build.

- Kira Studio's Go side lives in apps/kira-space/; Wired.Bound() registers 30 bound services under apps/kira-space/internal/bridge/, with main.go building application.New options from appwire.Build.
- Kira Studio's Bound() binds no git-related service; GitClientsService moved to Kira Space as of P100 and was deleted there in P243 Part 2 with the Connected editors pane.
- Kira Space's Bound() binds a separate set of 37 services, counted by the application.NewService entries in Bound() in apps/kira-space/internal/appwire/appwire.go (P452 AgentContextService, P453 AgentSettingsService, P454 AgentPortService, P474 RepoConfigService, P476 GitService).
- TerminalService and WindowsService are per-app embeddings of one shared Go type each: internal/windowsvc.Service (Ensure/SetMode/OpenNew) and internal/terminal.BoundService (Open/Write/Resize/Close/DefaultCwd), living once at repo root (P128).
- Each app's bridge Windows/Terminal service is a one-line struct embedding the shared type, so Wails' FQN, derived from the embedding type's package, reads WindowsService.Ensure / TerminalService.Open without a binding-name shim.
- Kira Space's WindowsService gained Ensure/SetMode in P128 §2.2; it previously bound only OpenNew.
- Behind Kira Studio's services: internal/storage (repos plus forward-only SQL migrations), internal/tree/service.go (children/describe/definition cache-aside), internal/preconnect (pre-connect script supervisor state machine), repo-root internal/secrets (keychain), internal/adapterhost, internal/adapters, internal/oplog.
- Pre-connect readiness: Supervisor.Start takes a ReadyCheck. When the connection's target is loopback with an explicit port (connections.readyAddr), Start probes a TCP dial every 100 ms while the script lives and returns once it connects (60 s timeout kills the script); every other target keeps the 2 s settle window. A fixed window raced slow tunnels (kubectl port-forward, ssh -L): Connect dialed before the port listened.
- Per-connection `preconnectDelaySec` (0-300, 0 = off) is a floor: connect waits until both the delay and the readiness rule hold. An exit-0 script still waits out the delay; a failing script or Cancel ends it at once; the 60 s timeout starts at delay end. It sizes the wait for non-loopback tunnels and floors a port that already listens before the script runs.
- The script's startup wait runs as the op kind 'preconnect' (Backend.RunPreconnect, command = script text, nil connection id for a dialog Test). It ends before the 'connect' op starts, Cancel in the Operations panel aborts it, and Re-run is disabled for it. `op:start` carries `delayMs` for a delayed preconnect (live only, not in `op_log`); the Operations panel counts it down in the command cell.
- internal/oplog holds the op-log event type and its two topics, relocated from the deleted internal/enginehost (P58f D9); repo-root internal/metrics is shared with Kira Space since v1.9 P116.
- Multi-window (P8): the tab set and active tab (tabs.window_key) and the window's rectangle (windows.bounds_json) are per-window; a second window is reachable via Window → New Window (⇧⌘N).
- Tab moves (P722): `TabsService.Move` has three destinations (target window, new window, drop point). One transaction re-keys the row (`TabsRepo.Move`, `ErrTabOwnedElsewhere`). Incognito tabs travel without a row. The record rides the call and the target's inbox; the target pulls via `Inbound` after a `kira:tabs:inbound` nudge, appends and activates. The source settles saves first and closes when empty and not the sole window. Forget on window close is the package function `bridge.ForgetTabWindow`.
- Tab moves take a list (P727): `Move` carries `tabs`, at most 100 per call and 16 MiB of terminal snapshots in total, re-keyed in one transaction (`TabsRepo.Move`). Any refusal, storage fault or ownership clash moves nothing and deletes a window the call created. Exactly one inbox entry per call has `focus`: the source's active tab, else the first (Go sets it, a caller's value is ignored). The target appends entries in source order and activates only the focused one.
- Tab multi-select (P727): the `tabSelection` store keeps a set and anchor per `TabStripHost.selectionScope` (`workbench`; the proof strip has none). Cmd/Ctrl-click toggles (first toggle seeds the active tab), Shift-click ranges, plain click and Esc clear, pinned tabs never join. A selected tab's menu offers close and move for the set; `tab.close` closes the set when the active tab is in it. Sortable has no MultiDrag in `vue-draggable-plus`, so it drags the grabbed chip and the strip applies the set on drop: out of the window through one `Move`, inside the strip as one block (`moveBlock`).
- Tab drag-out (P722): Sortable fallback `pointerup` outside the viewport sends one `Move` with client coordinates. Go computes the screen point as `Bounds()` plus client inset (never `screenX`), hit-tests a whole-window drop zone in MRU focus order (`WindowFocus`, ephemeral and hidden windows skipped), and a miss opens a window under the cursor. `kira:windows:changed` feeds the move-target query. Sortable sets `ignoreNextClick` at drag start; a release outside the window fires no click, so `sortableReorder` dispatches one.
- Runs terminals move live (P722): `Registry.Reown` re-keys `byWindow`, the session's own key and the coalescer target. `Hold`, `Adopt` and `Release` bracket the move; events carry cumulative `end`. The renderer snapshot (`@xterm/addon-serialize`, capped at 4 MiB by halving scrollback) is the only scrollback replay; the backend keeps none.
- `Registry.Unown(key)` holds a window's agent terminals and reowns them to no window (reattach state); `WindowOpenerDeps.BeforeClose` hooks run after the flush ack and before `Terminal.CloseWindow` so a closing window can hand terminals over instead of losing them (review window agent pane).
- `connections.Service.MarkLost` (P590): a connected state whose adapter stopped answering is torn down and set to `error` with `backend.studio.connection.lost.error`. No-op while a connect or teardown is under way.
- App-wide state shared by all windows: connections and live state, settings, op log, all three cache tiers, metrics readout, keychain, pre-connect supervision, panel layout, because they belong to the one process and database.
- The API panel's collections, saved requests, variables and environments are app-wide (P112): one SQLite store, broadcast on every mutation via kira:api:dataChanged (Emit, not EmitTo), cached in the renderer as TanStack Query entries with staleTime Infinity that the broadcast invalidates.
- The local-authentication grace grant (P14) is app-wide, but the action it gates stays per-window: each window's edit dialog still requires its own explicit Show password press, which succeeds without a prompt while a grant is live.
- The window key travels as ?window=<key> on the frontend URL, read synchronously at module load in packages/workbench/src/lib/window.ts, before hydrateTabs() runs; the shell mints a UUID per window and sets URL "/?window="+key and Name key.
- An absent or unrecognised ?window= falls back to the key "main" (as in tests/ui and tests/e2e-real).
- bridge.WindowsService.Ensure is called once at renderer boot to register a window key (needed for -tags server builds with no native shell); on the native shell it is always a no-op because main.go already creates the windows row.
- Closing one of several open windows deletes its windows row, cascading its tabs via tabs.window_key ON DELETE CASCADE; closing the last window leaves the row so the next Dock click or relaunch reopens the same workbench with tabs.
- ApplicationShouldTerminateAfterLastWindowClosed is false (P56), keeping the app running after the last window closes.
- Menu commands are delivered only to the focused window, while state changes (e.g. connection-state change, settings update) are broadcast to every window.
- internal/appevent.Emitter (appcore.Emitter is a plain alias) has three delivery shapes over DispatchWailsEvent: Emit (broadcast), EmitTo(windowKey, …) (exactly one window by key), and EmitFocused (the focused window).
- Emit broadcast is used for the seven state-change channels and for the quit handshake's flush-before-close signal, which every window must answer; EmitTo is used for the per-window close-flush handshake; EmitFocused is used for the menu's twelve signal channels.
- Broadcasting a menu command was a real regression in the Wails port, fixed in P8: Cmd+W closed a tab in every open window and a menu-driven Run could execute a console statement in a window the user wasn't looking at.
- In the -tags server build, EmitTo broadcasts to every browser window (internal/shell/emitto_server.go, P231); the native build is unchanged.
- App-wide CPU/footprint metrics (internal/metrics/, shared by both apps via NewAppTicker(appName, agentRoots)) find the app's own processes by executable-path substring match, not a pid-tree walk, because native webview helpers are not ppid children of the shell and a tree walk would under-count.
- Agents are a second, disjoint group: the descendant trees of the root pids tracked in `procroots.Agents` at the four spawn sites (headless Claude and OpenCode runs, RunStructured, agent terminals), walked over the one process table listed per tick. Agents win over helper matches (a Linux bwrap sandbox counts once, as an agent). Descendants reparented to launchd/init after their agent exits drop out. Sample carries App, Agents, Scripts and totals.
- Scripts are a third, disjoint group: descendant trees of root pids in `procroots.Scripts`, tracked at three spawn sites (script-run terminals, headless script runs, DB pre-connect scripts). Precedence Agents > Scripts > App. Smart scripts run an agent CLI and count as Agents.
- The metrics anchor needle is each app's own shipping executable name ("Kira Studio" or "Kira Space"), and HelperNeedles is ["com.apple.WebKit", "webkitgtk", "bwrap"].
- Process matching does one full process-table scan per 60 s (CachedPIDs), revalidated cheaply on every 5 s tick in between rather than a full scan per tick.
- On darwin the memory metric is ri_phys_footprint read via proc_pid_rusage(pid, RUSAGE_INFO_V2) per pid per tick, matching Activity Monitor's "Memory" column, rather than pti_resident_size (RSS), because summing RSS counts shared pages (dyld shared cache, WebKit framework text) once per process.
- On non-darwin platforms the memory metric sums RSS.
- The status bar CPU readout uses the normalized convention (0…100, share of the machine's whole capacity, matching Activity Monitor's CPU-load pane), not the per-process "% CPU" column's unnormalized per-core sum (0…100×N).
- The normalized status bar CPU figure is up to logicalCPUs times smaller than Activity Monitor's per-process % CPU column; this is expected, not a bug. The status bar shows the App + Agents + Scripts totals; the hover tooltip (AppMetricsItem) is a TooltipDetails with a Cores row, an App/Agents/Scripts/Total table of CPU, memory and processes, and the 5s interval hint.

- A normalized CPU percentage is a share of total core-seconds, not of compute capability, so four E cores at 1 GHz and four P cores at 4.5 GHz can both read 400%.
- The app matches Activity Monitor's CPU accounting, which ignores core frequency and P/E asymmetry; the limitation is in the underlying % CPU/ri_user_time accounting and cannot be fixed by reading something else.
- The old Node-engine-over-stdio hop JSON.stringify'd every frame; a TypedArray serialized as an object keyed "0","1",…, which is why a reviveChunks decode step existed.
- P58a M2 measured the Node engine's index-keyed JSON inflating a chunk 10.872x on the wire and 40.9x in transient heap, versus 1.334x and 6.86x for Go's base64 encoding (P58 D5).
- P11 replaced base64 with a FlatBuffers frame decoded as zero-copy typed-array views, adding +0.01–1.7% over raw buffer bytes with no transient heap copy on decode; no kind uses base64 today.
- The status bar is 22px (`--kira-statusbar-h`); every item is a StatusBarItem (icon, tone, text, `tip` slot) in the interface font. Kira Space's left group is update, environment, agent usage (`5h N% · 7d N%`, ADE only); its right group is agents (`ade/v2/status/`: robot count of running sessions from `useSessions`, warn on input, click opens the most urgent session: the one waiting longest of the most urgent kind), ops (`ICON.runs` glyph, count), metrics.
- The update check and in-app install (P66, P119) are shared by both apps. The status bar's left group can show an update-available item, placed first so module items (environment, agent usage) never shift it.
- UI of a stepped update (P653): the status-bar item and dialog show the target version. When the target is not the newest release, the tooltip adds a `Newest version` row and the dialog adds a note naming the newest and saying the app updates one minor at a time. The popup raises once per target and Later silences that target only (store key kira.appUpdate.dismissedVersion holds it). After a step the app relaunches with an empty cache, checks again and raises the next target, so a catch-up is a chain of clicked steps.
- Clicking the update item, or a new version becoming available while the app is open, opens a modal UpdateDialog.vue with an Update button. P119 deliberately replaced Kira Studio's click-opens-the-release-page behavior with this dialog.
- Repo-root internal/appupdate.Checker, moved out of Kira Studio's internal/ at P119 so Kira Space can share it, reads the release index (P707): one GET of `https://github.com/vlad-cirstean/kira-space/releases/latest/download/kira-space-releases.txt`, a web redirect with no REST API rate limit, replacing the `/releases` listing. It imports nothing under either app's internal/ except its own leaf internal/releaseline, whose `ParseIndex` is strict: any malformed line, duplicate, other header or file over 1 MiB fails the whole check (fail closed), as does any non-200 status. The index lists only eligible releases with size and sha256, built at publish time (`releaseline.FormatIndex`); the checker uses tag, asset name and size, never a download URL. No API fallback: an app that reads the index only runs once v0.3.22 (which carries one) is latest.
- The update checker does not depend on githost/github (it needs an authenticated gh CLI, the wrong precondition for a check run for every user) or internal/httpclient (the user-facing request builder); it only restates their GitHub API version header value.
- When buildinfo.Version is a dev sentinel (0.0.0, 0.0.0-dev, 0.0.0-unknown), the update check is suppressed entirely (no request, cache write or goroutine) and InstallUpdate refuses. Only tagged release builds reach the network or install.
- Each app's renderer polls for updates hourly after the first window mounts, off the boot critical path. Go caches the answer for 6 hours after a successful check and 30 minutes after a failed one, and singleflight collapses concurrent callers, so Go sets the real network cadence.
- A failed update check (network error, non-200 status, or rate limit) is silent: no item, no error dialog, no console output, only a debug-level log, and the previous result stays. A manual Check shows the failure cause; 429, or 403 with `X-RateLimit-Remaining: 0`, shows `rate limited`. An index with no release is malformed, so a check fails rather than reporting no update.
- An agent terminal's end carries its exit code and `CloseCause` (`terminal.BoundService.AgentExited`, set by `appwire`; `CauseNone` means the process ended by itself, `CauseUser` a Close or Stop). `ade.Tracker.Reconcile` reads it when the grace window passes: a non-zero code with `CauseNone` is a crash and reaches `TaskBoard.OnTUICrashed`, which restarts a crashed task orchestrator (see ade.md, Orchestrator role).
- Updates step one minor at a time (P653, rule in internal/releaseline.NextStep, shared with the retention tool). An eligible release is published, not a prerelease, plain vX.Y.Z, with the platform asset uploaded and non-empty. For running version C the target is the highest eligible release in C's own major.minor line when newer than C, else the highest eligible release of the next line that has one (empty minors are passed over; P931). So an install lands on each minor's last patch, which holds that minor's migrations, and never jumps a minor. Every patch of a minor carries the upgrade from the previous minor's last patch (one linear migration chain, compat code dropped only at a minor bump), so the next minor's .0 is never a required stop. Updaters before v0.4.2 took the next line's lowest eligible release; retention keeps it for lines up to v0.4. Target is always strictly newer than C, so no downgrade is offered. C may be unpublished or a prerelease. A running version newer than everything published gets no update. `Result` and the wire `UpdateStatus` carry `targetVersion` (the offer) and `newestVersion` (highest eligible), both without a `v`. A clean install is not stepped: install.sh without --tag takes the index's newest release. Retention (P656) deletes releases outside its keep set whole and keeps their tags; the index is a publish-time snapshot, so a deleted release stays listed until the next publish. `install.sh --tag=<deleted>` and a tag never published both fail with `not a published release`. Step targets are never deleted.
- On Update click, internal/appupdate.Installer re-checks availability from cache, then Stage(tag) (v plus the target) fetches scripts/install.sh fresh from main (never bundled, so installer bugfixes reach every installed version) and checks its first two lines for the marker '# kira-install-contract: 2' to guard against captive-portal HTML and incompatible future scripts. Marker 2 dropped the `--app` flag (Kira Space is the only app), so an app older than this contract refuses the script with the contract error and must be reinstalled by hand once. P653 added the optional `--tag=vX.Y.Z` without a bump (adding a flag is compatible): the script resolves that tag in the release index instead of the newest release, with the same size, digest and bundle-version checks. install.sh reads releases from the index (P707) and downloads `releases/download/<tag>/<asset>`; it never calls `api.github.com` (docs/PACKAGING.md §7).
- Stage writes the install script to a 0700 temp file and spawns it detached with Setsid (own session and process group, surviving app exit) using --wait-pid=<this process>, --notify-fd=3 and --tag=<target>.
- The install script prints 'staged <tag>' to fd 3 and closes it once the new bundle is verified. Stage reads that line, refuses any tag other than the requested one (`installer staged <x>, want <tag>`), and returns, and the app quits only then, because the swap into /Applications needs the app's bundle closed. The script then waits for the pid to exit, replaces the bundle, relaunches, and cleans up.
- Cancel (effective only while idle before hand-off) and the 15-minute backstop timeout signal the whole process group via internal/procgroup.Kill, never just the script's pid, so children like hdiutil and cp are not orphaned.
- Every install run appends to ~/Library/Logs/<app name>/install.log, truncated once past 1 MiB, and UpdateStatus.installLogPath gives the dialog this path to show on a failed install.
- The renderer never sends or receives a URL: UpdateService.Status, Check, InstallUpdate and CancelInstall are all nullary, and Go decides where the script comes from and what it does.
- scripts/verify-packaging.sh check S10 (scoped to apps/, packages/, internal/) enforces that no app code downloads a release asset itself, and only scripts/install.sh may; the sole allowed hit is the checker's index URL. S11 pins the one raw.githubusercontent.com reference, the two sides' shared contract marker and the asset names (install.sh's ASSET equals appupdate's macAsset, INDEX_ASSET equals releaseIndexAsset).
- The repo was renamed from vlad-cirstean/kira-studio to vlad-cirstean/kira-space in v0.3.3. Builds up to v0.3.2 still fetch the old raw.githubusercontent.com and api.github.com URLs; GitHub's rename redirect serves them only while no new repo takes the old name, so never recreate vlad-cirstean/kira-studio.
- `appupdate.RepoURL` (composed from `repoOwner`/`repoName`) is the one source of the repo URL. `AppService.Info` returns it as `repoUrl`; Settings About opens it through `LinkService.OpenExternal`. `InstallScriptURL` keeps its own literal (`verify-packaging.sh` S11 pins it). `site/` keeps its own `REPO_URL` (Astro build, no Go).
- The App menu About is Wails' `NSAlert` (name, description, version) and cannot hold a link, so the GitHub link lives in Settings About.
- Self-update runs a shell script downloaded at click time with the user's privileges from the main branch of a public repo, so anyone who can push to main can change what every user's Update click runs. Branch protection on main is therefore a security boundary; TLS and the contract marker guard transport and compatibility, not authorship. Since P330 a chapter PR from this repo squash-merges itself once `pr.yml`'s required checks pass, with no review, so push access to a `chapter/v*` branch is the same boundary.

## Window close hold

- A window with unsaved file edits holds its own close (P861). The frontend reports its count through `LifecycleService.SetUnsaved(windowKey, count)` (`useUnsavedClose`, fed by `useFileEditStore.dirtyCount`; count 0..100000, else Contract). `CloseFlushCoordinator` keeps the count per window (`SetUnsaved`, `Unsaved`, `Release`, `Drop`).
- A close of a window with a count above 0, outside a quit, is held: the coordinator emits `kira:window:closeHeld` to that window instead of flushing and closing. The window asks to discard; Discard calls `LifecycleService.CloseDiscarding`, which releases the hold and closes through the normal flush. Cancel does nothing, so the window stays open.
- Quit: `QuitStatus.unsaved` is the sum of every window's count and counts as live work for the quit gate (`LiveFn`). With only unsaved edits the prompt offers Discard and quit; a quit never holds each window separately (`AttachCloseFlush` takes `Quitter.Quitting`). `OnWindowClosing` drops the window's count.
