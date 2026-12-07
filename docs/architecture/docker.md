# Docker

Docker module in Kira Studio.

## Docker module (P200, Kira Studio)

- The Docker module is registered in Kira Studio only.
- The Docker backend is Go package internal/docker, using the Engine API via github.com/moby/moby/client v0.5.1 with typed Options/Result structs; ssh:// endpoints use docker/cli connhelper.
- DockerService embeds *docker.BoundService, and the module uses channels kira:docker:changed, status, stats, logs and exec.
- The Docker frontend is package packages/docker-ui (@kira/docker-ui), with server state on TanStack Query.
- Live logs virtualize unless Wrap is on; with Wrap on, the last 2000 filtered lines render. The log buffer cap is 20 000.
- Docker exec uses TerminalHostView with storeId 'docker-exec'; the Terminal tab opens no session until New session is clicked.
- Per-container CPU and RAM show in the engine overview table, the container header and a Stats view; the side list shows none.
- The overview table (ContainerTable.vue) virtualizes through `useVirtualRows` with `scrollMargin`: the engine overview is the scroller and other sections sit above the table.
- Docker endpoint resolution order (endpoint.go): selected UI context, DOCKER_HOST, DOCKER_CONTEXT, then `docker context show` (cached until the client is rebuilt; TLS contexts included), default socket, then socket probe (Desktop, Colima, OrbStack).
- Docker streams are per window (windowKey); they end on WindowOpenerDeps.OnWindowClosing, service shutdown and quit, and run only while the module is visible. One exception: the restore tracker (P334).
- Stats share one engine stream per container across windows.
- ModeDef.tabStrip: false hides the tab strip.
- Storage metrics (P252) are on demand only: DiskUsage (/system/df, verbose) and ContainerSize (inspect Size) are bound methods, and singleflight dedupes concurrent calls.
- Storage metrics use Docker API data only: no host free/total disk, no statfs, no helper container.
- Disk-usage query keys sit under ['docker-disk'], outside ['docker'], so Refresh, container actions or live-sync invalidation never trigger a walk; queries use enabled: false plus manual refetch().
- The engine-wide last disk-usage result persists per engine scope in localStorage (kira.docker.diskUsage, newest 5 scopes kept) with its timestamp; container size is session memory only, never persisted.
- Container.origin/originName are inferred from labels, first match wins, in order: devcontainer, testcontainers, kind, kubernetes, swarm, buildx (name prefix buildx_buildkit_), compose.
- A compose-based devcontainer stays grouped under its Compose project and its row shows the devcontainer icon. Only Compose projects group; other origins get a row icon (OriginIcon.vue).
- The Compose icon is lucide Boxes in Compose blue (#00b4ff), because no allowed icon library ships a Compose mark.
- Container edit (P253) uses bound ContainerEditSpec, UpdateContainer and RecreateContainer; the spec splits into in-place changes (limits, restart policy, name, networks) and recreate (everything else).
- baseHash is the sha256 of the canonical spec JSON; applying an edit with a stale hash returns E_CONFLICT. One lock per container (Manager.editing).
- ContainerUpdate treats zero as unchanged, so clearing a limit needs recreate; alias changes need network disconnect then connect.
- Recreate sequence: create -kira-new-<hex>, rename old to -kira-old-<hex>, stop old, rename new, start new, remove old. Any failure rolls back and returns E_RECREATE_FAILED with details {step, restored, containers}.
- On recreate, anonymous volumes are detached, not deleted, and no image is pulled. Swarm and Kubernetes containers are read-only.
- mapErr maps engine conflict to E_CONFLICT and permission denied to E_INVALID.
- The container Edit view uses two shadcn Tabs (In place, Recreate) with a neutral dirty dot and no per-field mode badge; an In place field whose mode resolves to recreate shows a plain hint.
- docker-ui takes `openExternal` in its context options for exec terminal links (Studio binds `LinkService.OpenExternal`).
- Container size lives in the Stats tab, which also opens for stopped containers.
- Restore after engine restart (P334): the tracker is a backend loop owned by Manager (restore*.go), independent of windows. Ticks 15 s while the engine answers, 30 s while it does not. Remote endpoints (tcp, ssh) tick only while a window watches.
- Boot identity: Info.ID keys the snapshot. The default bridge network ID marks the boot: new on every daemon start, kept under live-restore (measured on dockerd 29.9.2).
- Snapshot rules: never written while the engine is unreachable. A stopped container leaves after a 30 s grace. Pending is frozen until Restore clears it or Dismiss. Testcontainers, buildx, kind, kubernetes, swarm and `--rm` containers are never snapshotted.
- Storage: tables docker_restore_engines and docker_restore_containers (migration 0044). Snapshots not updated for 30 days are pruned at start. internal/docker sees only the RestoreStore interface.
- Restore is click-only. A Compose project starts as one unit in depends_on order (service_healthy waits up to 60 s). Deleted containers are listed, never recreated. Boot-time restore is out of scope.
- Channel kira:docker:restore; query key ['docker-restore'] sits outside ['docker']. The banner shows only inside the Docker module. In Space the launch restore dialog (P701) also lists the pending containers and restores them through the same call; the banner stays.
- The restore dialog is the shared presentational `workbench/restore/RestoreDialog.vue` (P441); docker-ui and the Runs module each wrap it with their own data and calls.
- Flow seams: docker.WithRestoreTiming, docker.WithBootProbe, flowharness.BootGen (simulates a daemon restart). A real dockerd restart runs only with KIRA_FLOW_DOCKER_RESTART=1.
- UI styling: start uses text-ok and stop text-error module-wide; selected rows use neutral bg-select; left-panel section tabs are the git module's ToggleGroup.

