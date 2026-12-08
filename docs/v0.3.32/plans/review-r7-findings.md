# Review R7 findings (round 2 of 2, v0.3.32)

Base commit `f4a76a6f0` (v0.3.30 merge, hotfix included). Scope: full diff `f4a76a6f0..HEAD`, R6
fixer commits `626c5433f..23e7bdfe8` read line by line. Codegraph index belongs to the main checkout
and lacks `internal/runner`; those files were read directly.

Counts: 3 important, 2 nit. Dimension (3), performance: no finding.

## R7-01 Daemon Close still hangs on a full disk when a session is live

- File: `internal/runner/daemon/manager.go:408-416`, `internal/runner/daemon/session.go:391-402`
- Severity: important (partial fix of R6-03)
- Issue: `Close` kills children, then `awaitEnded(all, 0)` waits without limit, and only after that
  calls `m.cancel()`. On a full disk a live session's `pumpOutput` sits in `s.record` ->
  `journal.AppendWait(s.ctx, ...)`, which retries until `s.ctx` ends (`WithMaxElapsedTime(0)`).
  `finish` waits `DrainGrace`, kills the group, calls `closeRd`, then blocks on `<-drained`: the
  pump is not in `Read`, so `closeRd` does not free it. `s.done` never closes, `awaitEnded` never
  returns, `m.cancel()` never runs. The R6-03 comment "frees a start blocked on a full disk" only
  holds for an unpublished start; `TestCreateOnFullDiskKeepsManagerResponsive` has no published
  session, so it cannot catch this.
- Failure scenario: disk fills while an agent prints; user quits with "Stop all" or the daemon gets
  SIGTERM. `Server.Close` -> `mgr.Close` blocks forever; the daemon keeps its lock and sockets, the
  desktop's `StopRunners` times out, and the next desktop cannot start a daemon in that dir.
- Suggested fix: after `Kill`, `awaitEnded(all, DrainGrace+grace)`; then `m.cancel()` (ends every
  session ctx, so blocked appends fail and count as lost); then `awaitEnded(all, 0)`. Add a test
  with a published PTY session that writes output while `fullFS` is full, then `Close`.

## R7-02 Host `live` check and Stop all see only the current runner version's daemon

- File: `apps/kira-space/internal/hosts/manager.go:348-378`,
  `apps/kira-space/internal/agentrunner/host.go:315-319,381-384`,
  `apps/kira-space/internal/hosts/dockerhost/container.go:195-222,307-317`,
  `docs/architecture/known-open-items.md:364`
- Severity: important (R6-06 fix incomplete)
- Issue: a container keeps each runner version side by side (`Install` writes
  `/opt/kira/runner/<ver>/`), and `Transport` runs `--state /kira/work/runner/<ver>`, so a newer
  desktop starts a second daemon in its own dir; the old daemon keeps its sessions (it idles out
  only when empty). Yet `live` lists only the link of the current version, `Host.clientFor` returns
  that one link for every `runner_ver` of a remote host ("a host runs one daemon at a time"), and
  `Host.Links` returns one link for livework. The known open item says the update's runner copy
  "replaces the running one"; the code does not replace it.
- Failure scenario: a host agent runs, the user quits with Keep running, updates Kira, starts it.
  The old-version daemon still runs the agent. Recreate (offered as `RecreatePending` after the
  rebuild) calls `live`: the new daemon lists nothing, so `Backend.Remove(Force)` kills the agent:
  the exact harm R6-06 meant to stop. Stop all and the quit popup also miss it, and `Reattach`
  deletes its `runner_sessions` row, so nothing tracks a running, token-spending agent.
- Suggested fix: `live` also asks the container for other running daemons (for example
  `docker exec ... sh -c 'ls /kira/work/runner'` plus a lock probe per dir, or one link per
  version dir as the local `Links` does) and refuses when any holds a running session; give remote
  hosts per-version links in `clientFor`/`Links`. At minimum correct the known open item to state
  the real consequence (old daemon keeps running, Recreate/Remove/Stop all cannot see it).

## R7-03 A host task's agent silently falls back to this machine

- File: `apps/kira-space/internal/ade/runnerruns.go:55-67,287-294`,
  `apps/kira-space/internal/ade/runs.go:982,1022-1026`,
  `apps/kira-space/internal/agentrunner/host.go:177-188`
- Severity: important
- Issue: `runnerRunFor` returns nil for a smart step, a prompt over 512 KiB, a non-Streamer
  provider, or when the host runner's `MCPPorts` fails (`runnerPortsOf` logs and returns 0). The
  run then uses `LocalSpawner` on the desktop with `Dir` set to the host worktree path
  (`/kira/work/...`). Since `a769619a8` its env is also built from a nil base, so the local child
  has no `PATH`, `HOME` or user variables. `runnerRunOf` likewise falls back to the local runner
  when `Hosts.Runner` fails after `runnerPortsOf` succeeded, pairing host proxy ports with the
  local daemon. The TUI path matches: `Host.Compose` for a remote host unmarks the launch when
  `HookEnv` fails or the provider has no decoder, and the registry opens a local PTY in the host
  cwd. No path refuses with "host offline" or `notOnHost`.
- Failure scenario: host runner restarts while a step starts (MCPPorts times out). The step runs on
  the desktop in a dir that does not exist there, with an empty env; it fails with a chdir or
  "command not found" error instead of a host-offline refusal. A smart step on a host task always
  takes this path.
- Suggested fix: in `superviseAgent`, when `hostOfTask` is non-empty and `rr == nil`, fail the run
  with the host error (or `notOnHost` for smart steps and oversized prompts); in `runnerRunOf`,
  return the error instead of the local runner; in `Host.Compose` for a remote host, return the
  `HookEnv` error and refuse a provider without a decoder.

## R7-04 Recreate and Remove refuse forever when the host's runner cannot answer

- File: `apps/kira-space/internal/hosts/manager.go:356-367`, `apps/kira-space/internal/bridge/hosts.go:153`
- Severity: nit
- Issue: since `87911fbda`, `live` fails when the container runs but the runner link does not come
  up within `ConnectTimeout`. A broken image (runner cannot start, handshake refused) is the main
  reason to rebuild and Recreate, yet Recreate and Remove now wait 30 s and fail with
  `InternalErr("host x runner cannot be asked")`. Stop first unblocks it, but nothing tells the
  user, and the client `live` created keeps redialing a broken runner.
- Failure scenario: user fixes a Dockerfile that broke the runner, builds, clicks Recreate: 30 s
  spinner, then an internal error; Remove fails the same way.
- Suggested fix: map the error to a named refusal ("stop the host first") in `hostsErr`, and close
  the client `live` created when it fails.

## R7-05 `markFinished` persist can land after release's delete

- File: `internal/agentmcp/mcp.go:293-312`, `internal/agentmcp/mcp.go:577-581`
- Severity: nit
- Issue: R6-13 moved `persist(..., finished=true)` outside `s.mu`. Before, `release` (`forget`
  then `unpersist`) waited on `s.mu`, so the upsert always ran before the delete. Now a release
  that runs between the unlock and the upsert deletes the row first, and the upsert re-creates it.
- Failure scenario: a run's grant is released right after `finish_run` (stop, or agent exit) while
  the DB write is slow: an orphan finished grant row stays until the next start's `Prune`, and
  survives it when the session id is kept (a reattached TUI record), where `Restore` registers a
  token for a released run.
- Suggested fix: after the write, re-check under `s.mu` that the registration still exists and
  delete the row when it does not; or serialize persist and unpersist per grant with a small
  per-key mutex.
