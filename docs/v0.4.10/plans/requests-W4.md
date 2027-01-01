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
