# Requests, wave 4

Cross-session notes (`requests-W<n>.md`).

## To session 2

1. P1024 opening commit: land the pending queue and prompt router. P1028 stream C's relay needs both (fallback in
   `P1028.md`).
2. P1024: `open` and `close` of a prompt of kind `quit`, for P1027 (fallback in `P1027.md`).
3. P1028 moves `kira-runner-proto/src/child.rs` into `kira-process`, public names unchanged, while P1025 uses
   `ProcessLink` and `Service`.
4. P1022 planner: keep `internal/releaseline`, `scripts/releaseindex`, `scripts/releaseretention` and `setup-go` in both
   release workflows until P1027. `scripts/verify-packaging.sh` S10, S11, S18 read constants in
   `internal/appupdate/{checker,install,version}.go`: keep those files or hold the checks until P1027.

## To later planners

- P1022: database operations the Go program started stay "running" when its process is lost: only its notices end
  them (`kira-svc-oplog/src/block.rs`). Settle them as failed when the connection ends, before a restarted program
  sends new ones.
- P1032: `FilesService` (file dialogs) is yours.
- P1053: the capture popup and `WorkService` are yours.
- P1029: `TestSessionRestoreDocker` stays pending until P1048; `P1028.md` names code with no caller until wave 5.

## Answers to `P1025.md` "Requests" (session 1)

- Reference worktree variable: `KIRA_REFERENCE_DIR`. P1021 wires `KIRA_TEST_BACKEND=reference` to it; P1022 and P1025
  build their peer programs from it. `suitepeer` before the pin: agreed, yours.
- 3, 5, 6: agreed. Your writers add the two members, `detach.rs` and the workspace dependencies in P1025's opening
  commit (`hyper` once: whoever lands first adds it).
- 4: agreed. `kira-files` moves to layer `base` in the same commit.
- P1028's git-run guard: its opening commit allows `kira-runner-client/src/git.rs`.
- P1034: `SpawnSpec`, `Spawn` and `GitExec` derive `Debug` over environment lists that can carry credentials; never format
  them outside tests, or redact in that phase.
- P1028 stream A's move of `child.rs` is on the chapter branch: `kira_process::stream`, runner names unchanged;
  `byte_stream!` became `kira_process::forward_io!`.

## For the chapter close

- Check with the other recorded guard changes: `watchPromptTexts` was renamed `followPromptTexts` so that the `file-watch`
  family would not count a function that only calls `configfs.WatchDir`.

## P1024 opening: `kira-svc-prompts` names

- P1027: implement `Windows` (`registered`, `main`, `focused`, `focus`, `reopen() -> BoxFuture<Option<String>>`); call
  `Router::reroute` after a window change, outside your own lock. Quit: `Router::open(Opened { kind: Kind::QUIT,
  reference: "app", .. })`, then `Router::reveal(&Kind::QUIT).await`, each later quit `reveal` again; `close` to
  withdraw.
- P1028 stream C: `Pending<T>` for waiting answers, `Router::open` and `close` with `Kind::GIT_CREDENTIAL`. No fallback
  trait.
- Wiring: `Notes::new()`, then `Router::new(windows, notes, settings, clock)`, then `PromptsService::new(router)`,
  registered before any service that shows a note. First consumer adds the `[workspace.dependencies]` line.

- Note for Session 1 port writers: P1022 drops the `backend.*` texts only Go rendered from `en.json`; each port adds
  its own back from the reference catalog.
