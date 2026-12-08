# Spike: Kira local, coding agent on remote server

Read-only spike. Source: `/home/user/kira-space/.claude/worktrees/v0331`, HEAD `c0cf9e819` at start,
`709dd52e0` at end (another agent committing; line numbers may drift a few lines). Paths below are
relative to that worktree. Navigation via `codegraph_explore` (6 calls); every claim re-checked with
Read/Grep on the worktree.

Tags: **[read]** = verified by reading source. **[ran]** = verified by running something here.
**[unverified]** = documented or inferred behaviour, not checked.

Answer up front: yes, feasible. Hooks and Kira MCP endpoints are plain HTTP (TCP loopback or unix
socket) behind bearer tokens, so `ssh -R` carries them unchanged. Hard parts sit elsewhere:
1. Kira assumes the agent's files live on the desktop: worktrees, task folder, launch files.
2. The PTY and headless process are local children of Kira.
3. With the laptop closed, every Kira-routed op fails, and so does `finish_step`. Headless runs then
   cannot report done.

---

## 1. Agent launch

### Interactive (TUI) path [read]

1. `ade.Tracker.Prepare` checks the agent binary locally first:
   `agent.Locate(context.Background(), …)` at `apps/kira-space/internal/ade/tracker.go:326`.
2. Prepare builds `harness.InteractiveSpec`, then calls `agent.InteractiveCommand` (`tracker.go:337`).
3. The frontend opens a terminal. `Tracker.Compose` (`tracker.go:541`) adds hook env and flags
   through `harness.Hooks.Compose` (`internal/harness/hooks.go:166`, called at `tracker.go:574`), then
   appends the first prompt.
4. `terminal.newSession` runs `$SHELL -l -i -c <command>` under a local `creack/pty`:
   `internal/terminal/session.go:75` (args), `:80` (`cmd.Dir = p.Cwd`), `:81` (env =
   `os.Environ()` + session env + launch env), `:87` (`pty.StartWithSize`), Setsid.

What the Claude command carries (`internal/harness/claude/interactive.go`) [read]:
- `--session-id` or `--resume`, plus stage args.
- `--setting-sources` when hermetic.
- `--append-system-prompt-file <local path>` (`:36`): the agent context from `internal/agentctx`.
- `--disallowedTools …`.
- `--mcp-config <grant file> <app mcp file>` (`:50`) and `--allowedTools`.
- `--settings <app settings file>`. Kira merges its hooks into that file in place
  (`ComposeInto`, `internal/harness/claude/hooks/agenthooks.go`). With no app settings file, Kira
  appends `--settings <tmp hooks.json>` instead (`Compose`, same file).
- macOS sandbox words (`sandboxWords`, `:23`): `/usr/bin/sandbox-exec -f <profile>`
  (`internal/harness/headless.go:73`).
- Env: `KIRA_TERMINAL_ID`, `KIRA_AGENT_HOOK_SOCKET`, `KIRA_AGENT_HOOK_TOKEN` and
  `MCP_TOOL_TIMEOUT=2100000` (`agenthooks.go:184-189`, `:112`).
- Add-dirs ride as `permissions.additionalDirectories` in the settings, not as `--add-dir`
  (`internal/harness/interactive.go:13-16`).

OpenCode [read]:
- The MCP grant rides `OPENCODE_CONFIG` (`internal/harness/opencode/interactive.go:29`).
- Dirs and tools ride `OPENCODE_PERMISSION` (`:32`).
- Context rides `OPENCODE_CONFIG_CONTENT`.
- The hook plugin dir rides `OPENCODE_CONFIG_DIR` (`internal/harness/opencode/hooks/server.go:99`).
- Session discovery runs `opencode session list` locally (`internal/harness/opencode/session.go:27`).

### Headless (ADE workflow runs) [read]

- `ade/runs.go:1044` calls `harness.Headless.RunHeadless`.
- Claude runs it through `procgroup.RunSession` (`internal/harness/claude/headless.go:223`), which is
  `exec.CommandContext` with Setsid (`internal/procgroup/session.go:38,49`).
- Kira writes the prompt to stdin and parses stream-json from stdout live.
- Env adds `MCP_TOOL_TIMEOUT` (`headless.go:199`).
- The task folder joins `AddDirs`, with Edit/Write allows (`apps/kira-space/internal/ade/taskfolder.go:88`;
  TUI equivalent at `:104`).

### Local-machine assumptions [read]

| Assumption | Where |
|---|---|
| Local PTY under Kira's process tree | `internal/terminal/session.go:87` |
| Local child process, stdout pipe | `internal/procgroup/session.go:49` |
| Binary located on desktop PATH | `ade/tracker.go:326` |
| Local files passed by path: grant mcp.json (0600, holds bearer) | `internal/agentmcp/mcp.go:539,546` |
| Local files passed by path: settings, hooks.json, shim, context file, sandbox profile | sections above |
| Hook shim hard-codes the desktop curl path and socket path (not env) | `internal/harness/claude/hooks/shim.go:60-61`, `agenthooks.go:43` |
| Unix sockets in `os.MkdirTemp` dirs | `internal/localsock/localsock.go` (`Listen`) |
| Worktrees under `$HOME/kira-space-wts/<repo>/<wt>` on desktop | `apps/kira-space/internal/ade/worktreedir.go:18,20` |
| Task folder (notes, handovers, proofs) is a desktop dir the agent writes directly | `ade/taskwatch.go:31`; `ade/detailssubmit.go:570` (casts to `*store.Local` for the path) |
| fswatch on task folder, task root, watched folders, repos | `ade/taskwatch.go:109`, `ade/idlewatch.go`, `ade/folderwatch.go`, `gitclient/watcher.go:108` |
| Sandbox is macOS Seatbelt; on Linux only permission flags | `internal/agentsandbox/policy.go:1-2`, `launch.go:10` |

---

## 2. Kira-side services the agent calls

| Service | Transport | Auth | Through `ssh -R`? | What breaks |
|---|---|---|---|---|
| Agent MCP (`internal/agentmcp`): `finish_step`, space, git, review, sandbox-git tools | Streamable HTTP, stateless, `127.0.0.1:<ephemeral>` (`internal/mcphttp/mcphttp.go:53,58`; `agentmcp/mcp.go:421`) | Per-grant bearer: `tokenauth` salted hash; TokenInfo expiry 24 h (`mcp.go:414`); token sits in the 0600 mcp.json (`mcp.go:539`) | Yes, TCP `-R <rport>:127.0.0.1:<port>` [ran: generic HTTP over x/crypto/ssh forward] | Config URL must be rewritten to the server-side port. Port is ephemeral per app run, so the forward must follow it. Git tools run git on desktop worktree paths (`agentmcp/gittool.go:283` `GitRunner`, `sandboxgit.go:24` `SandboxGit`): wrong host if worktrees are remote. |
| DB MCP, ADE session pool (`apps/kira-space/internal/dbmcp/sessions.go`) | Same mcphttp, ephemeral port (`sessions.go:183`) | Per-session bearer inline in config header (`sessions.go:200`); revocation cancels in-flight calls (`dbmcp/http.go:32`) | Yes, TCP | Same URL rewrite. Tools that run things (exec, kubectl, git, curl) execute on the desktop with desktop credentials. Remote agent gets desktop reach, which may be the point. |
| DB MCP, user-installed (`claude mcp add`) | mcphttp on fixed `DefaultPort = 8766` (`dbmcp/server.go:35`) | headersHelper script reads a local token mirror file (`internal/harness/claude/mcpinstall/install.go:92`; `apps/kira-space/internal/mcpauth/helperscript.go:24`) | Yes, `-R 8766:127.0.0.1:8766` | headersHelper path and token file are desktop-local, so the server needs its own copy of the token (secret leaves desktop) or a static `--header`. |
| Cross-origin guard on both MCP servers | `http.NewCrossOriginProtection` (`mcphttp.go:71`) | n/a | Passes tunnel traffic. [ran] Go 1.27.3: Host `127.0.0.1:18766`, no Origin: 200; cross-site Origin: 403. | Nothing. |
| Claude hooks (`internal/harness/claude/hooks`) | HTTP over unix socket `…/kira-agent-*/s`, 0600 in a 0700 dir; shim = `/bin/sh` + `curl --unix-socket` (`shim.go:60-61`) | 32-byte hex token, constant-time compare (`http.go` `handleHook`) | Yes, streamlocal `-R /remote.sock:/local.sock` (needs `StreamLocalBindUnlink yes` on sshd) [ran: x/crypto streamlocal stand-in] | Shim embeds the desktop socket path and curl path literally (`shim.go:60-61`), and Kira writes the shim and hooks.json to desktop tmp. Server needs its own shim with the remote socket path. Alternative: a TCP forward plus a shim using `curl http://127.0.0.1:<rport>`. |
| OpenCode hooks (`internal/harness/opencode/hooks/plugin.js`) | `fetch('http://kira/hook', {unix: $KIRA_AGENT_HOOK_SOCKET})`, `AbortSignal.timeout(2000)`, not awaited (`plugin.js:5-34`) | Same token | Yes; reads the socket path from env, so it is remote-friendly | Plugin file must exist on the server (`OPENCODE_CONFIG_DIR`). |
| Approvals (`internal/approvals`, `dbmcp/approval.go`) | No transport of its own. The approval blocks inside an MCP tool call; the desktop UI answers. | n/a | Rides the MCP forward | Desktop UI keeps working: the approval appears on the desktop as today. |
| gitcred relay / gitaskpass (`apps/kira-space/internal/gitcred`, `gitaskpass`) | Unix socket + shim that runs the Kira binary `askpass` (`gitaskpass/broker.go:66,118`) | Token | Not needed: only Kira's own git remote ops use it, not the agent | Would break if Kira's git ops moved to the server: the shim needs the Kira binary there. |

---

## 3. Failure semantics when Kira is unreachable

### Hooks: fail-open by design [read]

- The shim always exits 0 and discards stderr (`shim.go:28,57,67`). PreToolUse exit 2 would block;
  Kira never returns it.
- curl `--max-time 2` per event (`shim.go:60`); statusline uses `--max-time 1` (`:42`). The hook
  entry timeout is 5 s (`internal/harness/claude/hooks/config.go:16`).
- With a forward that is still listening but dead, each synchronous hook stalls up to 2 s. That
  covers PreToolUse, PostToolUse, Stop and the others; about 4 s per tool call. [ran: B1/B2 hang
  until timeout] [unverified: Claude CLI hook scheduling]
- With the forward gone, curl fails in about 10 ms. [ran: C2, C3, E3]
- OpenCode plugin: fire-and-forget, so no stall [read].

### MCP calls [read + unverified]

- `MCP_TOOL_TIMEOUT` = 35 min (`internal/harness/mcp.go:11`). It lifts the CLI's 60 s default
  (comment, `agenthooks.go:110`). The per-server `timeout` is in the config too
  (`internal/harness/claude/mcp.go:41-43`).
- No retry in Kira. Client-side retry or reconnect behaviour of the Claude and OpenCode HTTP MCP
  clients is [unverified].
- Forward gone: connection refused at once, so the tool call errors at once. [ran: transport layer]
  [unverified: exact agent-visible message]
- Forward held but dead (laptop asleep, sshd has not noticed): TCP connect succeeds, then the
  request hangs. [ran: B3, D1, H] The call can hang until `MCP_TOOL_TIMEOUT`, i.e. up to 35 min,
  unless sshd `ClientAliveInterval`/`CountMax` reaps the session first. [unverified: CLI-side
  socket timeout]
- MCP server down when the agent starts: the server is marked failed and its tools are absent.
  [unverified]

### In-flight approval [read]

- `ApprovalBroker.requestChoice` selects on answer, timer (10 min, `internal/prompts/wait.go:6`) and
  ctx (`dbmcp/approval.go:542,549`).
- ctx is tied to the HTTP request (`dbmcp/http.go:77` `bindRequestCancellation`).
- When the tunnel drops and the desktop-side connection closes, the outcome is `ApprovalAbandoned`.
  The tool does not run: fail-closed (`dbmcp/tools.go:634-635`). [ran: C1, the server-side handler
  saw ctx done when the ssh client died]
- When the laptop sleeps, Kira itself is suspended. The approval resolves after wake, as timeout or
  abandon.
- ADE session release also abandons that session's approvals (`dbmcp/sessions.go:207-209`).

### Places where unreachable Kira silently lets the agent proceed

1. **All hooks.** Activity, needs-input, turn-end, background-task counts and statusline rate limits
   are lost. Kira shows a stale state and sends no "agent needs you" notification.
   (`shim.go:57,67`; `plugin.js:34`)
2. **Task-folder edits when the folder lives on the server.** `taskWatch.run` applies edits and
   raises an approval for edits touching another agent's content (`ade/taskwatch.go`, `run`). With
   no watcher in reach, writes land unattributed and ungated until a later reconcile.
3. **Sandbox on a Linux server.** Seatbelt enforcement is darwin-only. Linux has only
   `--disallowedTools`/permission flags (`internal/agentsandbox/launch.go:10`, `policy.go:2`). That is
   true with or without Kira, but a remote Linux run is always weaker than a local macOS run.
4. **Agent fallback around fail-closed tools.** If `run_query`/`exec` fail, an agent allowed `Bash`
   can try psql, kubectl or git directly on the server with server credentials. Policy only, not
   Kira-enforced. [inferred]

Fail-closed (agent blocked, not silently proceeding): every Agent MCP and DB MCP tool, including
approvals, `finish_step`, `branch.push` and `remote.fetch`.

Headless run consequences:
- `finish_step` cannot be delivered.
- Kira's stdout pipe dies with ssh, so the run's fate depends on how the server process is parented
  (see §7).

---

## 4. State and files

| State | Lives today | How Kira reads it |
|---|---|---|
| Git repos, worktrees | Desktop. Worktrees at `$HOME/kira-space-wts/...` (`worktreedir.go:20`) | `gitclient.Runner` exec (one real impl, built once at `apps/kira-space/internal/appwire/wire.go:316`), fswatch on repo (`gitclient/watcher.go:108`) |
| Diffs, review | Computed from worktree via git + file reads (`gitreview` has no FS or exec of its own; goes through gitsession/codeworkspace) | Runner + fileservice |
| Task files (notes, handovers, proofs, `TASK.md`) | Desktop task folder (`taskfiles/store/local.go:26`) | fileservice + fswatch (`ade/taskwatch.go:109`, `idlewatch.go`) |
| Agent context, mcp.json, settings, hooks shim | Desktop tmp and app dirs | Written by Kira, read by agent by path |
| Agent transcripts | Agent's own dir (`~/.claude/projects`). Kira does not read them [read: grep `.jsonl` finds only fakeagent]; resume goes through the CLI | n/a |
| Sessions, runs, DB | Kira SQLite on desktop | local |

What must run where:
- **Server:** agent process, its PTY/tmux, worktree checkout, git ops on it, task-folder writes,
  hook endpoint if events must survive.
- **Desktop:** UI, DB MCP and its connections and credentials, approvals, secrets, Kira DB.

### Seams (real counts, non-test Go lines)

| Seam | Existing interface? | Size |
|---|---|---|
| Git exec | **Yes**: `gitclient.Runner{Start(ctx, gitPath, Spec) (Process, error)}` (`gitclient/runner.go:169`); `Process` has Stdout/Stdin/Wait/Close (`:155`). One construction site. | gitclient 4,314 + gitsession 9,289 + gitops 857 + gitreview 2,046 |
| File I/O | **No public one.** `fileservice.Host()` returns concrete `*Service` (`internal/fileservice/fileservice.go:106`). The inner `fsys` interface returns `*os.File` (`path.go:14`), so it cannot be remoted as-is. | fileservice 1,517; **258** `fileservice.Host()/HostPrivate()/New` call sites (by package: ade 45, configsync 45, adeflow 40, bridge 15, codeworkspace 13, taskfiles 23, gitsession 9). 76 direct `os.*` file calls repo-wide, mostly tests/harness. |
| Task files | **Yes**: `taskfiles/store.Store` (`store.go:50`), but agents need a real path (`detailssubmit.go:570` cast) | taskfiles 3,874 |
| Watch | Unexported `fswatch.backend` (`internal/fswatch/fswatch.go:91`) | fswatch 695; 6 callers (`ade` x3, `gitclient`, `configfs`) |
| PTY | **No.** Single spawn fn `newSession`; Docker exec is a second, separate PTY kind (`internal/docker/exec.go:184`) | terminal 1,611 |
| Process exec | No. `procgroup.RunSession` is a func (5 callers), `toolexec.RunIO` (8), 17 direct `exec.Command` | procgroup 140, toolexec 225 |
| Agent provider | **Yes**: `harness.Interactive`, `Headless`, `HookHost`, `MCPHost`, `SettingsHost` (`internal/harness/interactive.go:20`, `headless.go:8`, `hooks.go:12`, `mcp.go:14`, `settings.go:5`). A decorating "remote" provider can wrap command, env and files. | harness 5,948 (claude 2,229, opencode 2,343) |
| Agent MCP git | **Yes**: `GitRunner`, `SandboxGit` | agentmcp 2,238 |
| ADE engine (consumer of all above) | n/a | ade 28,551 |

An SSH/exec backend must cover:
- command exec with stdin/stdout/stderr and process-group kill;
- PTY with resize and detach-survive (tmux/dtach);
- file stat/read/write/rename/walk with version checks;
- watch (inotify on server, streamed);
- git (via Runner);
- binary locate;
- materializing launch files with 0600 perms;
- path and URL rewrite.

---

## 5. Existing remote capabilities

- **Docker module** [read]:
  - `ssh://` endpoints via docker/cli `connhelper` (`internal/docker/endpoint.go:179-185`); this
    shells out to the system `ssh` plus `docker system dial-stdio` on the far side [unverified for
    connhelper internals].
  - tcp/TLS endpoints and docker contexts from `~/.docker/contexts` (`endpoint.go`).
  - Exec PTY sessions into containers (`internal/docker/exec.go:19,184`).
  - Remote engines tick only while a window watches (`docs/architecture/docker.md:35`).
  - This is the only remote-exec path today, and it streams a PTY from a non-local process.
- **Other ssh code:** none beyond URL parsing (`apps/kira-space/internal/configsync/repourl.go`).
  [read: grep]
- **`preconnect.Supervisor`**: supervised user child process (for example `ssh -L`) with
  `ReadyCheck`/`DialReady` (`apps/kira-space/internal/preconnect/supervisor.go:37,149`; design note
  `docs/architecture/process-model.md:216`). Reusable to own an `ssh -N -R …` tunnel process.
  681 lines.
- **`localsock`**: 0700 dir + 0600 socket + token (`internal/localsock/localsock.go`). Reusable for
  forwarded endpoints.
- **mobileweb, pairing, lannet, mobileterm**:
  - LAN-only HTTP server for the phone; refuses loopback and non-LAN binds (`mobileweb/server.go:116`).
  - Device pairing broker with minted tokens (`internal/pairing/pairing.go`).
  - Terminal over WebSocket (`mobileterm`, 817 lines).
  - All of it is the inverse direction (client reaches desktop), but it is precedent for an
    authenticated remote client protocol and for remote terminal streaming.
- **keepawake** (`internal/keepawake`): today's answer to laptop sleep is to hold an OS power
  assertion. It does not help with a closed lid on battery [unverified].

---

## 6. Tunnel experiment

- System `ssh`, `sshd` and `autossh` are **not installed**.
- Installing openssh via apt was **denied** by the permission classifier.
- Substitute: a Go program on `golang.org/x/crypto/ssh` v0.59.0 (module cache).
  - Server side: an sshd stand-in implementing `tcpip-forward` and
    `streamlocal-forward@openssh.com`.
  - Laptop side: a client doing `-R` (TCP and unix).
  - Service: a local HTTP server standing in for Kira.
- Code and results: `scratchpad/tunnel/main.go`, `run.sh`, `results.txt`.

The forwarding semantics are the SSH protocol's. OpenSSH-specific behaviour (`ClientAliveInterval`,
`ExitOnForwardFailure`, `StreamLocalBindUnlink`, autossh) is emulated, so it is **[unverified for
OpenSSH]**. Kernel-level facts (G, H) are real.

| Case | Result [ran] |
|---|---|
| A: TCP and unix forward, remote curl | `kira-ok` both, about 10 ms |
| B: client SIGSTOP (laptop asleep, no FIN), no server keepalive | TCP and unix both **hang** to curl max-time (5.0 s); connect-only also hangs (listener alive, channel open never answered) |
| C: in-flight `/slow`, client SIGKILL | curl rc=52 "Empty reply" in 1.0 s; Kira-side handler saw ctx cancelled; new connects **refused** at once (rc=7, 10 ms); unix socket file removed |
| D: in-flight `/slow`, client frozen | hangs full 20 s (no keepalive) |
| E: server keepalive 1 s x 3 (ClientAlive analogue), client frozen | +1 s hang, +2 s reset, from +3 s **refused** at once; forwards torn down at about 3 s |
| F: reconnect loop (autossh analogue) | forward back 0.55 s after drop |
| G: stale unix socket path | rebind: `EADDRINUSE`; connect: `ECONNREFUSED`; after unlink, bind ok. OpenSSH sshd needs `StreamLocalBindUnlink yes` or a reconnect fails to rebind [unverified for OpenSSH; kernel behaviour ran] |
| H: listener alive, owner not accepting | connect succeeds in 0 ms, recv hangs: this is why a held-but-dead forward hangs instead of refusing |

Recommended OpenSSH settings [unverified, documented]:
- Client: `ssh -N -o ExitOnForwardFailure=yes -o ServerAliveInterval=15 -o ServerAliveCountMax=3 -R …`
  inside a reconnect loop (autossh `-M 0` or Kira-supervised).
- Server sshd: `ClientAliveInterval 10`, `ClientAliveCountMax 3`, `StreamLocalBindUnlink yes`.
- Expected: about 30 s of hang/2 s-hook stalls after the lid closes, then fast refusals.
- On reconnect while the old session still holds the port, `-R` fails. `ExitOnForwardFailure` plus
  the loop retries until sshd reaps it.

---

## 7. Architectures

### A. Reverse tunnel of existing endpoints + remote-exec backend in Kira

- **Server needs:** sshd, the agent CLI, tmux, git, repo checkout.
- **Kira:**
  - owns one ssh connection (ControlMaster) with `-R` for agent MCP, the DB MCP session port and the
    hook socket;
  - launches the TUI as `ssh -t host tmux new -A -s kira-<term> 'cd <cwd> && env … claude …'`;
  - copies launch files to the server (0600);
  - rewrites URLs and socket paths;
  - generates a server-side shim;
  - runs git through an ssh `gitclient.Runner`;
  - reads worktree files over ssh.
- **Auth:** the user's ssh keys (Kira runs `ssh`, never reads keys, consistent with the CLI
  credentials rule). Existing per-grant bearers ride inside the tunnel.
- **Desktop UI that works:** terminal view (via ssh PTY), approvals, DB MCP, activity (while
  connected), git UI (only after the Runner and file seams).
- **Laptop closed:** tmux keeps the TUI alive. Hooks fail-open (events lost). MCP fails. Headless
  runs die with the ssh pipe unless wrapped in tmux/nohup, and then their stream-json output is lost
  to Kira.
- **Size:** about 5-7 phases, 4-7k lines, because file I/O has no seam (258 call sites) and worktree
  reads, diffs and watchers all need it.
- **Risks:** events lost while away; ADE run state diverges; Linux has no sandbox.

### B. Thin `kira-runner` daemon on server, desktop as control plane (recommended target)

- **Server needs:** a small pure-Go Linux binary built from root `internal/`. It reuses `terminal`
  (creack/pty works on Linux), `procgroup`, `harness`, `localsock` hook listener, `fswatch` (fsnotify
  backend), `fileservice`, and git exec. It runs under systemd user or tmux, and speaks a narrow RPC
  over `ssh host kira-runner serve` stdio, the way Docker's `dial-stdio` works.
- **The runner owns:** PTYs (detach and reattach, scrollback ring like mobileterm), headless runs
  (buffers stream-json), the hook listener (buffers events, replays on reconnect), worktree file
  ops, watch and git.
- **The runner proxies** MCP to the desktop over the same channel, or holds `finish_step` and
  task-file writes locally and syncs them on reconnect.
- **Auth:** ssh for the transport. No new listener on the server: the runner binds only a local
  0700 socket. Optionally a pairing token per server (`internal/pairing`).
- **Desktop UI that works:** everything in A, plus live state replays after reconnect.
- **Laptop closed:** agent continues; hooks buffered; headless runs finish locally; `finish_step`
  queued; only DB MCP and approvals fail (fail-closed, the right default).
- **Size:**
  - runner and protocol: about 2-3k lines;
  - Kira-side remote provider and terminal kind: about 1.5k;
  - remote Runner, task store and file reads: about 2-3k;
  - total about 7-9 phases.
- **Risks:** needs a Linux build of shared packages (today `build:native` is darwin-only,
  `docs/PACKAGING.md:146`); protocol versioning; two code paths for terminals.
- **Not verified:** whether root `internal/` builds cleanly for linux without app deps. Layering
  rules say root `internal/` cannot import apps (`hooks/agenthooks.go:1`), but `gitclient` sits
  under `apps/`.

### C. Remote Docker engine, container as exec env

- **Server needs:** Docker. Kira already reaches it over `ssh://` (`endpoint.go:179`).
- **Agent:** runs in a container via exec PTY (`docker/exec.go:184`).
- **Kira endpoints:** still need a reverse path. Docker gives none: needs `-R` as in A plus
  `--add-host`/host network.
- **Laptop closed:** the exec stream dies with the connection. Needs tmux in the container. Hooks
  and MCP as in A.
- **Size:** about 3-4 phases on top of A's tunnel.
- **Risks:** worktree inside a volume is invisible to Kira's git UI without A's seams anyway.
  Adds isolation (a real benefit on Linux, where Seatbelt is absent) but solves no core problem.

### D. Full headless Kira on server, desktop thin client (VS Code Remote style)

- **Server needs:** the whole Go backend. Today it is a macOS-only Wails CGO build.
- **Desktop:** the frontend over a network bridge (needs auth; mobileweb is LAN-only by design,
  `server.go:116`).
- **DB credentials, keychain, notifications, editor launch, Seatbelt** all move or break.
- **Laptop closed:** everything continues, including DB MCP, if the DB is reachable from the server.
- **Size:** largest; 15+ phases; changes the product's trust model.
- **Risks:** secrets leave the laptop. The CLI credentials rule (gh, az, …) would need those CLIs
  logged in on the server.

### E. Manual, no code: ssh + tmux on server, Kira for MCP only

Steps [unverified end to end; parts ran]:
1. `ssh -o ExitOnForwardFailure=yes -o ServerAliveInterval=15 -R 8766:127.0.0.1:8766 server`.
2. On the server: `claude mcp add --transport http kira-studio http://127.0.0.1:8766/mcp --header "Authorization: Bearer <token>"`.
   Token comes from Settings > Studio MCP. It has an expiry (`StudioMcpServerPane.vue` "expired,
   regenerate").
3. Run claude in tmux.

Result:
- DB MCP tools and approvals work; approvals pop on the desktop.
- No ADE, hooks or activity.
- Laptop closed: DB MCP tools fail fast once sshd reaps the session; agent keeps working otherwise.
- **Size:** 0 lines. Optional docs page.
- **Risks:** bearer token copied to the server (plain text in `~/.claude.json`).

### Recommendation

Do E now, then build toward B in thin slices. Skip A as a destination: it leaves `finish_step`,
hook events and headless output on the wrong side of the tunnel. Its file seam cost (258 sites) is
the same work B needs anyway.

Phased path:
1. **E as documented recipe** (docs only; dev-environment or architecture note). Owner validates the
   value on a real server with real OpenSSH timings (§6 settings).
2. **Remote TUI session, Kira-driven** (about 1.5k lines):
   - "remote host" setting;
   - Kira-supervised `ssh -N -R` tunnel (reuse `preconnect.Supervisor`) for the agent MCP port,
     DB MCP session port and hook socket;
   - a decorating remote provider over `harness.Interactive`/`HookHost`. It copies launch files over
     ssh, rewrites URLs and socket paths, emits a remote shim, and wraps the command in
     `ssh -t host tmux new -A`;
   - cwd is a server path; no Kira git or file UI for that row.
   - Delivers: interactive agent on server, approvals and DB MCP on desktop, activity while
     connected, survives lid close.
3. **`kira-runner` v0**: hook buffer + replay, PTY detach/reattach. Replaces raw tmux and lost events.
4. **Headless runs on runner**: buffered stream-json, local `finish_step` queue.
5. **Git over runner**: `gitclient.Runner` impl over the RPC channel; repo watcher events from the
   runner.
6. **File seam**: introduce a public FS interface for worktree and codeworkspace reads (start with
   codeworkspace 13 + taskfiles 23 + gitsession 9 sites, not all 258). Remote `store.Store` for the
   task folder.
7. Optional: container exec (C) on top for Linux isolation.

### Open questions for the owner

1. Which server OS? Linux means no Seatbelt sandbox, only permission flags (`agentsandbox/launch.go:10`).
   Is that acceptable, or must remote runs be containerized (C)?
2. Must DB MCP and exec tools act from the desktop (credentials stay on laptop), or should some
   move to the server?
3. Laptop closed: acceptable that DB MCP and approvals fail-closed while code work continues? Should
   headless runs pause or fail when they need an approval?
4. May a Kira bearer token live on the server (in mcp.json or `~/.claude.json`)? Current tokens:
   24 h agent grants, per-session DB tokens.
5. Ship a Linux `kira-runner` binary (new build and release target), or stay ssh + tmux only?
6. Where do worktrees and the task folder live for remote rows: server only (Kira UI reads
   remotely), or mirrored to the desktop (sync conflicts)?
7. One server or many? Does a ssh-config host alias suffice as identity?
8. Is OpenCode in scope too? Its plugin already reads the socket from env; Claude's shim needs a
   rewrite.

### Could not verify

- OpenSSH behaviour itself: no sshd here; install denied.
- Claude and OpenCode CLI behaviour on MCP connect failure, mid-call reset and hook stalls. Real
  CLI not run, per instructions.
- connhelper internals.
- Linux buildability of shared packages.
- All size figures are estimates (line counts of existing code are real).
