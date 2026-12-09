# P854 findings: runner, hosts, live work

Base commit: `5c4d42a8015872a107fa72ea66a1fdb42b82b84d` (stream/v0333-p854).

Slice: ADE `runnerruns`, `runnergrants`, `hosttask`, `hostlink`, `livework`, `remoteop` and tests;
`internal/agentrunner`; `apps/kira-space/internal/hosts` (dockerhost, hostplace, hostgit, Fleet);
runner client, daemon, journal, protocol, stopcli, `kira-runner list/stop` where they touch ADE;
headless runs, adoption, stuck-resume; MCP via runner ports; Stop all, session tags, idle exit;
frontend host labels, hosts settings pane, Stop all dialog, quit confirm.

Owner decisions in `docs/history` and `docs/architecture/runner.md` (DrainGrace trade-off, Stop all
leaves Docker containers running) are not re-raised. P851 to P853 findings are not repeated.

## P854-01 Docker host agents and headless runs never reattach after restart

- Severity: important. Dimension: correctness.
- Where: `apps/kira-space/internal/appwire/agentrunner.go:90`, `apps/kira-space/internal/agentrunner/fleet.go:95-104`,
  `fleet.go:167-174`, `fleet.go:210-222`, `apps/kira-space/internal/ade/runnerruns.go:173-196`, `runnerruns.go:238-274`.
- What: TUI reattach calls the local `host.Reattach`, never `Fleet`. `Fleet.known()` returns only
  `Local` plus remotes already built through `For`; at boot none are built, so `HeldRuns` and
  `Links` see only local. `superviseAdopted` resolves its host through `hostOf`, which falls back to
  `Local` for an unplaced run.
- Scenario: user quits with "Keep running" while a task runs on a Docker host. On restart the host
  agent keeps running in its container. Desktop marks the TUI session gone and the headless run
  stuck, prunes its grants, and Resume starts a second agent on the same worktree. Its
  `runner_sessions` rows leak. Stop all for that host lists nothing.
- Fix direction: reattach through the fleet with the task's host id; have `HeldRuns`/`Links` cover
  every host that owns `runner_sessions` rows (build the remote on demand, or wait for its link);
  place adopted runs on their host before `NewRun`. Add a flow test: quit with keep, restart, host run adopted.

## P854-02 Settings Stop on a host leaves its headless runs "running"

- Severity: important. Dimension: correctness.
- Where: `apps/kira-space/internal/hosts/manager.go:459-473`, `apps/kira-space/internal/agentrunner/runs.go:167-190`,
  `apps/kira-space/internal/ade/runs.go:1075-1080`.
- What: `Manager.Stop` closes the client and stops the container with no live-work check; `Recreate`
  and `Remove` call `live()` and refuse. Closing the client makes `settle` map `ErrClosed` to
  `harness.ErrDetached`, and `settleAgent` returns early on `ErrDetached` whether or not the app is
  quitting. The run never settles, its grants are never released, and the row keeps state running.
- Scenario: headless run on host H; user clicks Stop on H in Settings. Container stops, agent dies.
  Task card shows the run running until next restart, where it turns stuck.
- Fix direction: refuse Stop while `live()` reports work (same as Recreate), or end the host's runs
  through the live-work stop path first; treat `ErrDetached` as lost when not quitting.

## P854-03 Bundle seed fallback fails above 64 MiB and buffers in memory

- Severity: moderate. Dimension: correctness, performance.
- Where: `apps/kira-space/internal/hosts/hostgit/seed.go:179-211`, `internal/runner/daemon/files.go:300-304`,
  `apps/kira-space/internal/hosts/hostplace/place.go:263-274`.
- What: fallback ships a full-history bundle through the file upload path. Daemon caps an upload at
  `fileservice.DefaultMaxRead` (64 MiB). `files.Write` also `io.ReadAll`s the whole bundle first.
  The fallback ignores the seed's `Depth`.
- Scenario: repo whose history bundles to more than 64 MiB, pack stream unavailable. Seed fails with
  "out of order or over the cap"; host task never starts. Smaller large repos spike desktop memory.
- Fix direction: honour `Depth` when bundling (`--depth`/shallow bundle), stream the upload in
  chunks, and give the seed path its own cap or a streaming transfer.

## P854-04 Host may run receive-pack into the desktop mirror

- Severity: moderate. Dimension: security.
- Where: `internal/runner/client/git.go:236-244`, `apps/kira-space/internal/hosts/hostgit/mirror.go:91-107`.
- What: `ServePack` serves host-initiated reverse pack streams for both `git-upload-pack` and
  `git-receive-pack`. The reverse direction only needs upload-pack (host fetches from the mirror).
- Scenario: agent in the container opens a reverse stream with receive-pack and force-updates any
  ref in the desktop mirror (later routed pushes ship it to origin) or pushes objects until the
  desktop disk fills.
- Fix direction: allow only upload-pack for host-initiated streams; refuse receive-pack with
  `CodeBadRequest`.

## P854-05 Routed push accepts any branch, main included

- Severity: moderate. Dimension: security.
- Where: `apps/kira-space/internal/hosts/hostgit/ops.go:166-219` (push at 189).
- What: `check` validates only the branch name's format. `push` fetches the host's branch into the
  mirror and pushes it to origin with the user's credentials, whatever branch it is.
- Scenario: agent on a host requests a routed push of `main` (or a protected release branch); desktop
  pushes it with the user's identity, bypassing the task-branch flow.
- Fix direction: restrict routed push to branches of tasks placed on that host; refuse the repo's
  default branch.

## P854-06 Nil release stored for adopted sessions without grants

- Severity: moderate. Dimension: correctness (latent panic).
- Where: `apps/kira-space/internal/ade/runnergrants.go:63-69`, `apps/kira-space/internal/ade/runnerruns.go:273`.
- What: `restoreGrants` can return a nil release with no error when the session has no grant rows.
  `setAdoptedRelease` stores it; `superviseAdopted` calls `ad.release()` unconditionally on settle.
- Scenario: adopted headless run whose grants were never written (or already pruned) finishes;
  supervisor goroutine panics with a nil func call and takes the app down.
- Fix direction: store a no-op when release is nil, or guard the call.

## P854-07 One HeldRuns error aborts all adoption; GetRun miss leaks rows

- Severity: moderate. Dimension: correctness, resources.
- Where: `apps/kira-space/internal/ade/runnerruns.go:178-188`, `apps/kira-space/internal/ade/hosttask.go:223-225`.
- What: `HeldRuns` returns `errors.Join` across hosts; any one host error makes `ReattachRuns` log and
  return, so every live local run is then treated as stuck and its grants pruned. A `GetRun` error
  `continue`s without dropping the session row; host setup runs (`"setup-"+sb.ID`) have no run row,
  so their `runner_sessions` rows are kept forever and pin journal GC.
- Scenario: one host offline at boot; local headless runs still alive on the local runner get marked
  stuck, and Resume double-starts them.
- Fix direction: return per-host results and adopt what is reachable; drop (or stop) sessions whose
  run id has no row, or give setup runs a separate tag that adoption skips and cleans.

## P854-11 Host remove leaves its mirrors and task caches on disk

- Severity: moderate. Dimension: resources.
- Where: `apps/kira-space/internal/hosts/hostplace/place.go:115`, `place.go:199`,
  `apps/kira-space/internal/hosts/manager.go:509-531`, `apps/kira-space/internal/bridge/hosts.go:185-204`.
- What: a host keeps desktop state under `<KiraSpaceHome>/hosts/<id>/`: `mirrors/` (a full mirror
  per repo) and `taskcache/<task>/`. `HostsService.Remove` deletes the container, volumes and record;
  nothing deletes that dir. Host ids are fresh per add, so nothing ever reuses it.
- Scenario: user adds a host, runs tasks on two large repos, removes the host. The mirrors (GBs)
  stay in KiraSpaceHome for good; repeating add and remove piles them up.
- Fix direction: on a successful remove, delete `<Home>/hosts/<id>/` and drop that host's `stores`
  entries (see P854-09).

## P854-12 Host left running in state error has no Stop

- Severity: moderate. Dimension: correctness, resources.
- Where: `apps/kira-space/internal/hosts/dockerhost/backend.go:65-69`, `apps/kira-space/internal/hosts/manager.go:273-287`,
  `apps/kira-space/frontend/src/workbench/settings/HostsPane.vue:58`.
- What: `Backend.Start` runs `Ensure` (container started) then `Check`; a `CheckError` or a runner
  refusal (`StateFailed`) goes through `m.fail` to `StateError` with the container still running.
  `STOPPABLE` is `connected`, `reconnecting`, `offline`; `error` is missing, so the pane offers Start
  (fails again) and Remove (deletes volumes and sign-in), never Stop.
- Scenario: custom image lacks `curl`. Start fails with "image has no curl" and the container idles
  until the user removes the host or runs `docker stop`. With a runner refusal the container can still
  hold an older daemon's agents, which the user cannot stop from Kira.
- Fix direction: add `error` to `STOPPABLE` (`Manager.Stop` handles any state), or stop the container
  when `Check` fails.

## P854-13 Host task cache rewrites its whole index per file

- Severity: moderate. Dimension: performance.
- Where: `apps/kira-space/internal/hosts/hoststore/offline.go:63-70`, `offline.go:77-85`,
  `apps/kira-space/internal/hosts/hoststore/watch.go:109-130`, `watch.go:134-154`.
- What: `putFile` and `putInfo` re-marshal and rewrite the full `index.json` on every call. `sync`
  fetches every uncached small file one by one (a Stat plus a Read round trip each), and each fetch
  rewrites the index. With up to `proto.MaxListEntries` (4000) entries a cold sync costs O(n²) bytes
  written. `refresh` also re-reads any file the cache already holds, whatever its size (up to the
  64 MiB read cap), on every change event.
- Scenario: task folder with a few thousand small files; first open after a reconnect writes hundreds
  of MB of index. An agent appending to a large cached file in the task folder makes every change
  event re-transfer the whole file.
- Fix direction: batch index saves per sync/refresh (save once at the end); apply the `SmallFile`
  limit to cached files too, dropping bytes that grew past it.

## P854-08 Live-work links carry no host name

- Severity: nit. Dimension: correctness (UI).
- Where: `apps/kira-space/internal/agentrunner/host.go:413`, `host.go:424`, `host.go:443`,
  `apps/kira-space/internal/livework/summary.go` (merge), `packages/workbench/src/prompts/StopWorkPrompt.vue`.
- What: `Links` builds `livework.Link` without `Name`. Summary keys names by host, so the Stop host
  dialog title falls back to generic text and errors show the host UUID.
- Fix direction: set `Name` from the host record when building links.

## P854-09 Place store cache never pruned

- Severity: nit. Dimension: resources.
- Where: `apps/kira-space/internal/hosts/hostplace/place.go:186-209`.
- What: `stores` map gains an entry per host id and keeps it after the host is removed.
- Fix direction: drop the entry on host remove (or on client change).

## P854-10 Shipped per-terminal dirs on hosts never cleaned

- Severity: nit. Dimension: security, resources.
- Where: `apps/kira-space/internal/hosts/hostplace/ship.go` (ShipRoots, shipped `.kira/<terminal>/`).
- What: files shipped per terminal (tokens included) stay in the container after the session ends.
  ShipRoots flatten by basename, so two roots with the same basename collide.
- Fix direction: remove the terminal's shipped dir when its session ends or the run is dropped; key
  shipped paths by full root, not basename.

## P854-14 Hosts pane error alert is sticky and hides newer errors

- Severity: nit. Dimension: correctness (UI).
- Where: `apps/kira-space/frontend/src/workbench/settings/HostsPane.vue:46-55`.
- What: `failure` chains mutation errors with `??` in fixed order and no mutation is ever `reset()`.
  A failed Build keeps showing after later actions succeed, and it masks a newer Stop or Remove error.
  The alert never names the host.
- Fix direction: reset the other mutations when one starts (or show the latest error), and include
  the host name.

## P854-15 `kira-runner` default home misses the host container's runner

- Severity: nit. Dimension: correctness.
- Where: `internal/runner/stopcli/stopcli.go:51-64`, `apps/kira-space/internal/hosts/dockerhost/container.go:320`.
- What: `Home` documents `$HOME/.kira/runner` as the host container default, but container daemons
  live under `/kira/work/runner/<ver>`. `kira-runner list|stop` run in a host shell without `--home`
  or `KIRA_RUNNER_STATE` finds no daemon there.
- Fix direction: fall back to `/kira/work/runner` when it exists, or fix the comment; runner.md
  already gives the `--home` form.

## Handoff

None. `hostlink.go` (git host links) read clean; no item for P858.

## Coverage

- ADE: `runnerruns.go`, `runnergrants.go`, `hosttask.go`, `hostlink.go`, `livework.go`, `remoteop.go`,
  `recover.go`, `runs.go` settle path, and their tests.
- `internal/agentrunner`: `fleet.go`, `host.go`, `runs.go`.
- Hosts: `hosts/manager.go`, `hostplace/place.go`, `hostplace/ship.go`, `hostgit/seed.go`,
  `hostgit/ops.go`, `hostgit/mirror.go`, `hostgit/bridge.go`; bridge `hosts.go`.
- Runner: `client/client.go`, `client/session.go`, `client/git.go`, `daemon/server.go` (idle loop,
  Close), `daemon/conn.go` (handshake, peer uid, desktop slot, attach), `daemon/files.go`.
- Live work: `livework/livework.go`, `livework/summary.go`; teardown in `appwire/appwire.go:758-805`;
  `appwire/agentrunner.go`.
- Frontend: `StopWorkPrompt.vue` (Stop all dialog, host title, quit confirm path).
- Paths traced: task on Docker host, runner restart mid-run, link loss and reattach, adoption after
  restart, Stop all, quit with live work, host offline, build/recreate/remove/stop host, grants after
  restart, headless output replay, upload cap/full disk.
- Read clean: daemon peer uid and same-uid trust, idle exit, `hostgit/bridge.go` token check,
  `remoteop.go`, ADE `livework.go`.
- Dockerhost: `container.go`, `backend.go`, `cli.go`, `images.go`. The container create flags are clean:
  - no privileged mode, added capabilities or host bind mounts; only the two named volumes;
  - user `1000:1000`, `Init`, and env limited to `HOME`/`USER`/`PATH`, so no credential reaches the
    container;
  - the CLI reads no credential;
  - the build context is a 0600 temp dir, removed after the build.

  Findings P854-12 and P854-15.
- Hoststore: `store.go`, `offline.go`, `watch.go`. The offline copy is confined to its private root
  and only cached paths that passed `ValidRel` are removed. Finding P854-13.
- `stopcli/stopcli.go`: list and stop only reach running daemons, with timeouts. Finding P854-15.
- Daemon `mcpproxy.go` is clean:
  - both listeners are 127.0.0.1 only and the ports file is 0600;
  - the per-run bearer token is enforced end to end by the desktop MCP server;
  - with no desktop it answers 503 (fail closed);
  - one stream per request, no keep-alive.
- Daemon `paths.go` socket and file modes are clean:
  - sockets are 0600 inside a 0700 state dir;
  - the fallback dir is checked for owner and type;
  - state files are written 0600.
- Daemon `spawn.go` is clean on env and cwd:
  - env comes from the spec, else the user env, else the daemon env, plus `StateEnv`;
  - cwd is `spec.Dir`;
  - on a full disk the journal append blocks, so the child blocks and no output is dropped.
- Daemon `hooks.go` is clean on payload trust:
  - constant-time bearer check and a 4 MiB request cap; oversized bodies are slimmed;
  - decision hooks deny when no desktop answers or on timeout, and the timeout is capped at 1 h;
  - the token is one per daemon, not per session; that is within the same-uid trust model already
    recorded.
- Frontend: `HostsPane.vue`, `hosts/queries.ts`.
  - The shared hosts query cancels an in-flight fetch before it applies a push.
  - Build-log and ops queries are keyed so they refetch on host state.
  - Mutations rely on the server push, and every runtime op publishes, success or failure.
  - Findings P854-12 and P854-14.
