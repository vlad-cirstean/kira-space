# Docker

Docker module.

## Docker module

- The Docker backend is Go package internal/docker, using the Engine API via github.com/moby/moby/client v0.5.1 with typed Options/Result structs; ssh:// endpoints use docker/cli connhelper.
- DockerService embeds *docker.BoundService, and the module uses channels kira:docker:changed, status, stats, logs and exec.
- The desktop UI is in `apps/kira-space-gpui/crates/kira-ops/src/docker`.
- Per-container CPU and RAM show in the engine overview table, the container header and a Stats view; the side list shows none.
- Docker endpoint resolution order (endpoint.go): selected UI context, DOCKER_HOST, DOCKER_CONTEXT, then `docker context show` (cached until the client is rebuilt; TLS contexts included), default socket, then socket probe (Desktop, Colima, OrbStack).
- Docker streams are per window (windowKey); they end on WindowOpenerDeps.OnWindowClosing, service shutdown and quit, and run only while the module is visible. One exception: the restore tracker (P334).
- Stats share one engine stream per container across windows.
- Storage metrics (P252) are on demand only: DiskUsage (/system/df, verbose) and ContainerSize (inspect Size) are bound methods, and singleflight dedupes concurrent calls.
- Storage metrics use Docker API data only: no host free/total disk, no statfs, no helper container.
- Container size is session memory only, never persisted.
- Container.origin/originName are inferred from labels, first match wins, in order: devcontainer, testcontainers, kind, kubernetes, swarm, buildx (name prefix buildx_buildkit_), compose.
- A compose-based devcontainer stays grouped under its Compose project. Only Compose projects group; other origins get a row icon.
- Container edit (P253) uses bound ContainerEditSpec, UpdateContainer and RecreateContainer; the spec splits into in-place changes (limits, restart policy, name, networks) and recreate (everything else).
- baseHash is the sha256 of the canonical spec JSON; applying an edit with a stale hash returns E_CONFLICT. One lock per container (Manager.editing).
- ContainerUpdate treats zero as unchanged, so clearing a limit needs recreate; alias changes need network disconnect then connect.
- Recreate sequence: create -kira-new-<hex>, rename old to -kira-old-<hex>, stop old, rename new, start new, remove old. Any failure rolls back and returns E_RECREATE_FAILED with details {step, restored, containers}.
- On recreate, anonymous volumes are detached, not deleted, and no image is pulled. Swarm and Kubernetes containers are read-only.
- mapErr maps engine conflict to E_CONFLICT and permission denied to E_INVALID.
- Container size lives in the Stats tab, which also opens for stopped containers.
- Restore after engine restart (P334): the tracker is a backend loop owned by Manager (restore*.go), independent of windows. Ticks 15 s while the engine answers, 30 s while it does not. Remote endpoints (tcp, ssh) tick only while a window watches.
- Boot identity: Info.ID keys the snapshot. The default bridge network ID marks the boot: new on every daemon start, kept under live-restore (measured on dockerd 29.9.2).
- Snapshot rules: never written while the engine is unreachable. A stopped container leaves after a 30 s grace. Pending is frozen until Restore clears it or Dismiss. Testcontainers, buildx, kind, kubernetes, swarm and `--rm` containers are never snapshotted.
- Storage: tables docker_restore_engines and docker_restore_containers (migration 0044). Snapshots not updated for 30 days are pruned at start. internal/docker sees only the RestoreStore interface.
- Restore is click-only. A Compose project starts as one unit in depends_on order (service_healthy waits up to 60 s). Deleted containers are listed, never recreated. Boot-time restore is out of scope.
- Channel kira:docker:restore. In Space the launch restore dialog (P701) also lists the pending containers and restores them through the same call; the banner stays.
- Flow seams: docker.WithRestoreTiming, docker.WithBootProbe, wireapp.WithDockerOptions with a BootProbe (simulates a daemon restart). A real dockerd restart runs only with KIRA_FLOW_DOCKER_RESTART=1.
- Rust client (`kira-svc-docker`, not yet registered): `bollard` over an own `hyper` transport, so a proxied plain-TCP engine is asked in absolute form. Lists, inspects, disk use and events are read from raw JSON: one unknown enum value fails a whole `bollard` list, and disk use before API 1.52 decodes empty. A recreate stops the old container before it renames it.
