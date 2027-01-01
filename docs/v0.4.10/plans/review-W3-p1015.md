# Review W3: P1015 (route everything through the doors)

- Base: `f8acee0707`, parent of `a811e5a17c`, first P1015 commit.
- Tip: `ff5c22db43`.
- Commits: `a811e5a17c`, `f4613d5da2`, `4e56cc452e`, `3f2dbf583b`, `0e1126fc5c`, `b94692062c`, `5341d18743`,
  `4d787cbd7c`, `df9c498277`, `4a608195c1`, `c68a8d690c`, `74d03ea7f0`, `6565fe4672`, `ddc415536c`, `d0cc2d2403`,
  `21aca5aae9`, `dcb693d9d3`, `93467021e1`, `9fa1a33278`, `b776fceb08`, `788c3a7959`, `205a22676f`, `daee3c7416`,
  `1ecdbec6e0`, `7adeec7f2c`, `ff5c22db43`. `bb6f4537a5` (terminal link test) lies between them and is not P1015.
- Scope: `appwire` doors, `block`, `blockcore`, `reveal`, the rerouted files of `bridge`, `dbmcp`, `ade`, `storage`,
  `internal/redact`, the guard (`tools/coremap/areas`, `internal/layeringtest`, `.golangci.yml`).
- Method: old and new source read side by side, callers through CodeGraph. Nothing built, linted or run.
  Scenarios come from reading, none was reproduced.
- Count: 0 important, 6 minor.

Paths below are under `apps/kira-space/internal/` unless they start with another root folder.

## Important

None.

## Minor

### M1. Door errors reach the user as raw JSON

`environments/reveal.go:88-91`, `bridge/keptvars.go:195-198`, `bridge/apiconfig.go:279-281`,
`bridge/keptvars.go:87-89`, `bridge/http.go:54-57`, `bridge/grpc.go:209-212`

`appwire/door_auth.go:17` and `appwire/door_settings.go:19` wrap the cause in `*ipcerr.Error`. Its `Error()` is
the JSON `{"code":…,"message":…}`. These callers still use `err.Error()` or `ipcerr.InternalErr(err)`, as they did
with a plain error. `connections/service.go:477` is right: it goes through `errorMessage`.

Scenario: macOS, user reveals an environment variable and leaves the Touch ID sheet open for 120 s. Before, the
window showed `localauth: the local authentication prompt did not answer within the timeout`. Now it shows
`{"code":"E_INTERNAL","message":"localauth: …"}`, because `kira-core/src/view/reveal.rs:148` prints the text as it
is. Same for a kept variable. Unlock, and a failed settings read on HTTP send, gRPC call or the kept list, put that
JSON inside the message of a second error.

Fix direction: `ipcerr.Wrap(err)` where the method returns the error; the message only where it becomes text.
`dbmcp.DoorError` and `connections.errorMessage` already do the second: move one of them beside `ipcerr` and use
it in all places.

### M2. A failed session grant loses the words that say what failed

`ade/dbmcp.go:23-26`, `block/doors.go:134-136`, `bridge/adetask.go:119-142`

`Grant` now answers `*ipcerr.Error`. `grantDbMcp` wraps it as `Kira Studio tools could not start: %w`, and
`adeTaskError` ends in `ipcerr.Wrap`, which takes the inner error out of the chain and drops the prefix.

Scenario: session server cannot start, or the grant row cannot be stored. Launch fails. Before, the user read
`Kira Studio tools could not start: dbmcp: store session grant: …`. Now only `dbmcp: store session grant: …`, with
no hint that the launch failed over the database tools. A log of the wrapped error prints JSON.

Fix direction: build the message from the inner message (shared helper of M1), not with `%w`.

### M3. Prompt texts in the block go stale

`block/texts.go:11-29`, `appwire/door_texts.go:10-29`, `block/doors.go:239-242`

Before, the MCP server held `llmprompts.Store`, which stats the file per call and re-reads it on change
(`internal/llmprompts/store.go:82`, `docs/architecture/agents.md` "Store.Resolve stats the file per call"). Now the
block holds the last text pushed. Pushes come from an in-app save, a config sync event and block start only.

Scenario: `config/prompts/llm-prompts.json` is edited in an editor or restored from a backup while the app runs.
Settings and the core's agents show the new text on the next call. Studio MCP tools keep the old text until an
in-app save, a sync event or a restart. The old path had a limit too: tool descriptions were rebuilt only when
the file's `revision` changed, so a hand edit that kept it moved per-call texts only.

Second cause, same place: two saves at once take their snapshots and store them with no order. The older one can
land last and stay. `Texts.Revision` travels but is never compared.

Fix direction: watch the file in the core and push on change, or state the new rule in `agents.md`. Order pushes
under one lock around snapshot and call; comparing `Revision` alone would refuse a restored older file.

### M4. Constants written on both sides have no shared home

Verdict on the defaults the phase left open: they should get one. `internal/door` is a leaf both sides import, and
already holds shared values (`door.AuthGranted`). `cmd/genwire` writes its Rust types, so check there whether
constants can go along; the Rust core needs the same values after P1022. By cost of a drift:

- Session server name: `dbmcp/sessions.go:21`, `ade/dbmcp.go:16`. Rename it on the block side only, and the allow
  rule of a launched agent matches nothing: each Kira Studio tool call raises a permission prompt, and an
  unattended agent stops. The grant already carries the name (`door.Grant.Name`), so the rule can be built from it
  where a grant is at hand. Worth doing first.
- Git operation names: `ade/gitintercept.go:28-35` against `execcmd/git.go:22-28`. Not named in the Result. If one
  drifts, `onNetwork` answers false, and a slow push holds the repo lock against every other task. For `push` the
  `push.useForceIfIncludes` protection is lost as well. No test compares the two lists.
- Approval kinds: `dbmcp/approval.go:31-38` against `out.ApprovalKinds` (`door/out/out.go:35`). Nothing reads
  `out.ApprovalKinds`, so the list can be wrong and no check says so. Not named in the Result.
- Approval wait: `dbmcp/approval.go:28` (10 min) against `prompts.AnswerWait`. Call timeout: `dbmcp/sessions.go:27`
  (35 min) against `harness.MCPCallTimeout`. Raise one alone, and the agent CLI cuts a call still waiting for its
  answer.
- Expensive query default: `bridge/dbmcp_api.go:17` against `storage/model/settings.go:165`. Used only when the
  settings cannot be read. Cheapest drift.
- `dbAudit` channel and payload: `block/block.go:278-282` against `bridge/adewire`. A test pins the channel name,
  none the payload. Low risk.

Fix direction: constants in `internal/door`, used by both sides. `ApprovalKinds` built from them, and the door
registers from that list (M6).

### M5. A door error turns the redirect protection off

`dbmcp/doors.go:174-187`, `dbmcp/exec_redirect.go:26-29`

`ProtectedFiles` answers an empty list and `WriteProtected` answers false on any door error. In process this equals
the old behaviour: the only errors are "git is not ready yet" and a failed probe, both open before. No user is hit
today. On the wire the same two methods also see transport and handler errors.

Scenario, once the block runs as its own program against the Rust core: `DoorGit.ProtectedFiles` fails for one call
(handler error, connection loss). `exec` with `> state.yaml` in the task folder then overwrites a file Kira owns,
with no refusal and no log line.

Fix direction: refuse the redirect on an error other than `E_UNAVAILABLE`, and log it. Do it before P1022.

### M6. Leftovers

- `dbmcp/sessions.go:23` `SessionAllowTool`: no Go reader left; it hides that `ade` has its own copy (M4).
- `storage/repos/runnergrants.go:62` `Prune`: no caller left, both sides use `PruneKind`.
- `door/out.go:215,227` `Argv` of `GitPlanArgs` and `GitRunArgs`: sent, never read by the core, which uses `Command`.
  Two forms of one command on a door let the block and the core disagree later.
- `appwire/door_approvals.go:12-13`: comment speaks of an in-process broker that registers itself. None does now.
  Kinds register on first `Put` instead of from `out.ApprovalKinds`, which the plan named.
- `bridge/connectionconfig.go:21-24`: doc comment of `ConnectionConfigService` now sits on
  `ConnectionConfigChangedEvent`.

## Read, nothing found

- Guard: strict, no known list, both directions. Imports, table names and, by type check, declarations of the
  mixed folders. Exceptions (`Composition`, `CoreMayName`, `Shared`, `SplitTables`) are few and each has a reason.
  `appwire` may name all of `block`, `blockcore` and `bridge`, so the guard cannot stop a direct call from there.
  Read by hand: `appwire` only hands the block's services to the binding list and uses `blockIn` for its own calls.
  `block-no-core` in `.golangci.yml` names fewer packages than the Go test; the test is the real guard. The type
  check sees only files of the host's build, as its comment says.
- Parity: op log order and settling, cancel of database, exec and early operations, git run under the repo lock,
  grants and release, restore and prune per kind, startup and quit order, scratch and audit sweeps, settings save
  (windows told once), exec rules failing closed, reveal gate denying an unknown outcome.
- Performance: no new cost that matters. Settings are read once per call, as before.
- Duplication: `internal/redact` is moved code with its `primitives.md` row and `redact` family. Beyond M1 and M4
  no second copy of an existing primitive.
