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
Status: open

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
Status: open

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
