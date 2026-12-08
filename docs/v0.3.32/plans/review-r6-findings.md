# Review R6 findings (round 1 of 2, chapter v0.3.32)

Base: `f4a76a6f0` (v0.3.30 merge, hotfix included). Head: `00148c632`. Scope: full diff
`f4a76a6f0..HEAD` (538 files). Reviewer: Opus. Findings only; fixer owns fixes.

Counts: important 8, nit 7, pre_existing 0.

Dimension (3) performance: one real item (R6-03, lock held across blocking I/O); the rest nit.
No finding in migrations 0124-0127 schema beyond R6-08, P844 startLaunch, P845/P846 colour/tooltip,
P848 gutter pinning, `loginshell.UserEnv` (allowlist only, no secret capture), tokenauth hashing,
frontend conventions (every changed `.vue` is `<script setup lang="ts">`, no `<style>` block).

## R6-01 Routed git ops are not scoped to the repos seeded on the host

- File: `apps/kira-space/internal/hosts/hostgit/ops.go:126-146`, `:171-177`, `:221`;
  `apps/kira-space/internal/appwire/hosts.go:57-63`.
- Issue: `Ops.run` takes `op.Repo` from the host (any process in the container can send a
  `RoutedOp` through `kira-git`) and resolves it with `Sources`, which is `CodeRepos.Get` over every
  repo registered in Kira. `pull` calls `Mirrors.Ensure` (creates a mirror for any id) and fetches
  origin with the desktop's credentials; `push` fetches host objects into that mirror and pushes
  `refs/heads/<branch>` to that repo's origin with the desktop's credentials. Nothing checks that
  the repo was ever seeded to this host or that a task of this host uses it.
- Failure scenario: agent in Docker host A (task on repo X) runs `kira-git pull` from a bare repo it
  names `Y.git` (repo id of a private repo Y never given to the host). The desktop fetches Y from
  origin with the user's credentials and streams it into the container; `kira-git push` from the
  same dir pushes any branch to Y's origin. The container is the isolation boundary; this hands it
  every repo the user has.
- Suggested fix: refuse a routed op whose repo has no task on this host (`ade_tasks.host_id` +
  repo), or whose mirror under `hosts/<id>/mirrors` does not exist yet (only `Seed` creates one).
  Use `Mirrors.Path` plus a `HEAD` stat in `pull`/`push` instead of `Ensure`.
- Severity: important.

## R6-02 `kira-git` and `pack-bridge` dial the wrong state dir in a Docker host

- File: `apps/kira-space/cmd/kira-runner/kiragit.go:24-29`, `apps/kira-space/cmd/kira-runner/main.go:68-74`,
  `apps/kira-space/internal/hosts/dockerhost/container.go:313`, `internal/runner/daemon/stdio.go:125`,
  `internal/runner/daemon/git.go:119-129`, `internal/runner/daemon/spawn.go:30-38`.
- Issue: the container daemon runs with `--state /kira/work/runner/<ver>`. Helpers resolve the
  daemon from `KIRA_RUNNER_STATE`, else `$HOME/.kira/runner/<ver>` (`/home/kira/.kira/runner/<ver>`).
  Nothing sets `KIRA_RUNNER_STATE`: not the container env (`HOME`, `USER`, `PATH` only), not
  `StartProcess`, not `runGit`'s env (extras must be `GIT_*`), not spawned sessions. Only tests set
  it (`hostgit_test.go:101` `t.Setenv`), and flow tests use a local runner as the host.
- Failure scenario: production Docker host. Every `kira-git push|pull|fetch` an agent runs fails to
  dial (no socket at the default dir). Desktop `Ops.pull`'s host fetch (`ext::... pack-bridge`) fails
  the same way. `Seeder.fill` fails 3 times, then silently falls back to the bundle, hiding the bug
  in seeding.
- Suggested fix: the daemon exports its own state dir to every child (`KIRA_RUNNER_STATE` in the
  base env of `runGit`, pack services and spawned sessions), or `Transport` uses the `--stdio`
  default dir so both resolve the same path. Add a test that runs a helper without the env set.
- Severity: important.

## R6-03 `Manager.Create` holds the manager lock across process start and a disk-full wait

- File: `internal/runner/daemon/manager.go:248-264`, `:267-299` (`recordPayload` at `:280`);
  `internal/runner/journal/session.go:179-200`, `:204-233`.
- Issue: `Create` keeps `m.mu` locked while `start` opens the journal, writes meta, appends the
  spawn record through `AppendWait` and launches the child. `AppendWait` retries forever on ENOSPC
  (`WithMaxElapsedTime(0)`), bounded only by the session ctx, which `Manager.Close` cancels after it
  takes `m.mu` itself.
- Failure scenario: disk fills, desktop spawns an agent. `Create` blocks in `AppendWait` holding
  `m.mu`. Every `Session()` lookup (Input, Attach, hook posts, Forget), `List` (idle loop, desktop
  list) and `Manager.Close` blocks on `m.mu`: the whole daemon freezes, `Close` deadlocks, hooks
  time out. Without disk full, every spawn still serialises all lookups behind a fork/exec.
- Suggested fix: reserve the id under the lock (placeholder entry), run `start` unlocked, publish or
  drop the entry after. Or use a non-blocking `Append` for the spawn meta record and fail the spawn
  on ENOSPC.
- Severity: important.

## R6-04 Blocking PTY input stalls the whole control stream, hook replies included

- File: `internal/runner/daemon/conn.go:84-116`, `:173-184`; `internal/runner/client/session.go:57`, `:74`;
  `internal/runner/client/conn.go:194-208`.
- Issue: each daemon stream is served by one goroutine. `Input` runs `Session.Write` inline, which
  blocks while the PTY or pipe buffer is full. The desktop sends `Input`, `Resize`, `Signal`, `Ack`
  and `HookReply` for every session on the one control stream, under one write mutex.
- Failure scenario: an agent stops reading stdin (busy in a long tool call, or suspended) and the
  user pastes a large block. `Write` blocks; the control-stream reader stops; smux's window fills;
  `Conn.Send` blocks holding `wmu`. Input to every other session, `HookReply` (pending
  `PermissionRequest` decisions then deny after the timeout), `Spawn` and `List` all hang.
- Suggested fix: hand `Input` to a per-session writer goroutine with a bounded queue (drop with an
  async `Error` when full), or carry input on a per-session stream.
- Severity: important.

## R6-05 Headless runs on a Docker host get desktop paths and the whole desktop environment

- File: `apps/kira-space/internal/agentrunner/runs.go:56-61`; `apps/kira-space/internal/ade/runs.go:1016-1022`;
  `internal/harness/claude/headless.go:110-126`, `:193-202`.
- Issue: `runnerRunOf` sends host-task headless runs to the host's runner. For a remote host
  `Run.Run` only swaps the shell word and moves `o.Env` to `AddEnv`. `o.Env` is
  `gitprepare.BuildEnv(withAppEnv(os.Environ(), ...))`: the desktop's full environment (`HOME`,
  `PATH`, `TMPDIR`, `SSH_AUTH_SOCK`, any exported tokens, app env secrets). `AddEnv` is appended
  after the host base, so desktop `HOME`/`PATH` win. The script names desktop files: `--mcp-config`
  (agentmcp config under the desktop config dir), the app MCP file, `--settings`, context file,
  `AgentBin`. Nothing ships them (only the TUI path calls `Ship`, and strips desktop-only vars with
  `withoutDesktopPaths`).
- Failure scenario: a host task step runs headless. In the container `HOME=/Users/<me>`, claude
  finds no login and the MCP config path does not exist: the run fails or runs without
  `finish_step`. Every desktop env secret is copied into the container env. Flow tests pass only
  because the "host" there is a local runner on the same filesystem.
- Suggested fix: build the remote spec like the TUI path: `Ship` the files the script names, send
  only the run's own variables (gitprepare vars, app env the user set, hook/MCP vars), never
  `os.Environ()`. Or refuse headless runs on hosts until then (`runnerRunFor` returns nil and the
  step fails with a clear message).
- Severity: important.

## R6-06 Recreate trusts a link it cannot see and kills running host agents

- File: `apps/kira-space/internal/hosts/manager.go:346-363`, `:391-409`.
- Issue: `live` returns false when `e.client` is nil or not `StateConnected`. `Recreate` treats that
  as "no live session" and force-removes the container.
- Failure scenario: desktop restarts; host agents survive in the container; `e.client` is nil until
  something calls `Client`. Or the link is `reconnecting`/`offline` (docker exec dropped). User
  clicks Recreate: agents are killed mid-turn with no `ErrSessionsLive` refusal. `Remove` has the
  same blind spot, softened by the task-count check in `HostsService.Remove`.
- Suggested fix: when the link is not connected, start or wait for it (`Client`) before deciding;
  refuse with an error when the runner cannot be asked, instead of assuming idle.
- Severity: important.

## R6-07 A routed op that times out or never answers loops forever and blocks the queue

- File: `internal/runner/daemon/ops.go:324-373`; `apps/kira-space/internal/hosts/hostgit/ops.go:68-96`,
  `apps/kira-space/internal/appwire/hosts.go:64-71`.
- Issue: after `opRunTimeout` (30 min) `runOp` closes the stream, `requeue`s the op (`Replayed`) and
  `drainOps` returns. Queued ops wait for the next `poke` (next desktop `Serve` or a new op), and the
  same op runs first again. The desktop side keeps running: `ServePeer` gets the link context, not
  one tied to the stream, so its git push and credential prompt go on after the runner gave up.
- Failure scenario: `kira-git push` needs a credential; the askpass prompt (`hostPrompter.AskFrom`)
  waits for a user who is away. At 30 min the runner requeues; every later op stays queued until
  the next link; on reconnect the push reruns and prompts again, while the first attempt may still
  finish and push. `host_git_ops` gets the same op id written by both attempts.
- Suggested fix: on timeout mark the op failed (`finish(id, 1)` with a reason), not requeue; keep
  requeue for a broken link only. Give `ServePeer` a context cancelled when the stream closes.
- Severity: important.

## R6-08 `host_git_ops` key reuses op ids across runner versions

- File: `apps/kira-space/internal/storage/migrations/0127_p842_host_git_ops.sql:4-15`;
  `apps/kira-space/internal/storage/repos/hostgitops.go:31-43`; `internal/runner/daemon/ops.go:118-119`;
  `apps/kira-space/internal/hosts/dockerhost/container.go:313`.
- Issue: `op_id` is the daemon's `ops.json` counter, and the host daemon's state dir is per version
  (`/kira/work/runner/<ver>`). A desktop update starts a new daemon with a fresh counter. `Put`
  upserts on `(host_id, op_id)` and keeps the old `created_ms`.
- Failure scenario: op 1 of the old runner ended `blocked` (needs the user). After an update, op 1
  of the new runner overwrites that row: the blocked op and its reason vanish, and the new op sorts
  by the old `created_ms`, so `ListByHost`'s newest-first page may not show it at all.
- Suggested fix: key by `(host_id, runner_ver, op_id)` (add the column; this is the chapter's own
  migration, so edit `0127` before release), or let the desktop assign its own id.
- Severity: important.

## R6-09 Known open items still say agents do not survive a restart

- File: `docs/architecture/known-open-items.md:125`, `:359`.
- Issue: "No detached runner for agent runs and PTYs (P279)" and "Agents do not survive an app
  restart (P701)" are no longer true: `main.go:134-136` wires the bundled runner, and
  `docs/architecture/runner.md` documents survival (`TestAgentSurvivesRestart`,
  `TestHeadlessRunSurvivesRestart`).
- Failure scenario: readers and later planners act on a limitation that P842 resolved.
- Suggested fix: delete both entries; keep any residual limitation (plain PTYs, Windows) as its own
  accurate item.
- Severity: nit.

## R6-10 Hosts push cancels every `['hosts', ...]` query

- File: `apps/kira-space/frontend/src/hosts/queries.ts:15-19`.
- Issue: `cancelQueries({ queryKey: ['hosts'] })` matches by prefix, so a hosts push also cancels
  in-flight `['hosts','ops',...]` and `['hosts','buildLog',...]` fetches. A cancelled query with no
  data reverts to pending/idle and is not refetched until a key change or remount.
- Failure scenario: two pushes in quick succession (state change, then another host's update): the
  second cancels the ops fetch for the current key; `HostOpsList` stays empty.
- Suggested fix: `cancelQueries({ queryKey: hostsKey, exact: true })`.
- Severity: nit.

## R6-11 Hook wait slot leaks when the durable sync fails

- File: `internal/runner/daemon/hooks.go:202-213`, `:234-245`; `internal/runner/daemon/session.go:140-149`.
- Issue: `recordWith` calls `onSeq` (registering the decision slot) whenever `seq != 0`, including
  when `AppendWait` returns a seq with a sync error. `ServeHTTP` then answers 500 without `forget`.
- Failure scenario: repeated fsync errors leave `waiting` entries that are never removed.
- Suggested fix: `h.forget(sess.ID(), seq)` on the error path when `seq != 0`.
- Severity: nit.

## R6-12 A second Attach on the same link drops the first's Detach handle

- File: `internal/runner/daemon/conn.go:126-135`.
- Issue: `attached[a.Session] = cancel` overwrites; the superseded attach's deferred `delete`
  then removes the newer attach's entry. A control-stream `Detach` for that session no-ops.
- Failure scenario: client re-attaches a session on the same link; a later `Detach` on the control
  stream leaves the stream running until the link closes.
- Suggested fix: delete only when the map still holds this attach's own cancel (compare a token).
- Severity: nit.

## R6-13 `markFinished` writes the DB under the server mutex

- File: `internal/agentmcp/mcp.go:283-303`.
- Issue: `persist` (SQLite upsert) runs with `s.mu` held; every token lookup (`registered`) for every
  agent waits on that write.
- Failure scenario: a slow or locked DB during `finish_step` stalls all MCP calls of all agents.
- Suggested fix: copy grant, hash and salt under the lock, persist after unlocking.
- Severity: nit.

## R6-14 `RunnerGrantsRepo.List` promises oldest first without ordering

- File: `apps/kira-space/internal/storage/repos/runnergrants.go:38-42`;
  `apps/kira-space/internal/ade/runnergrants.go:89`.
- Issue: no `ORDER BY`; `restoreGrants` takes `grants[0].RunID` as the session's run.
- Failure scenario: a session with several grants restores with an arbitrary run id bound to the TUI.
- Suggested fix: add `rowid` ordering (or a created column), or drop the claim and pick the run
  explicitly.
- Severity: nit.

## R6-15 Journal sync failure logs every 10 ms forever

- File: `internal/runner/daemon/session.go:194-222`.
- Issue: a persistent `Sync` error (EIO, read-only remount) re-requests a flush and logs a warning
  every `FlushGap` (10 ms).
- Failure scenario: `runner.log` rotates continuously, about 100 lines a second per session, and the
  useful history is lost.
- Suggested fix: back off the retry and log once per state change.
- Severity: nit.
