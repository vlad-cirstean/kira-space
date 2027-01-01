# Requests, wave 3

One section per session, append only.

## Session 2

- P1017, before its writers start: workspace dependencies `bytes` 1.12.2, `cbor2` `=1.3.2`, `serde_bytes` 0.11.19, `crc32c`
  0.6.9, `backon` 1.7.1 (`default-features = false`, features `std` and `std-blocking-sleep`). For tests `proptest` 1.12.0,
  `tempfile` 3.27.0 (P1019 adds it too) and the `tokio` feature `test-util`, as dev-dependency only.
- P1017, same time: path dependencies `kira-runner-proto` and `kira-runner-journal`. Session 2 creates both crates.
- P1017, for P1019's opening commit: move `kira-base::uvarint` in it, not later in stream B. Both runner crates start on it.
- P1017, for P1019's opening commit: P1017 adds layer `runner` to `scripts/checks/crates.ts` right after it. Tell session 2
  when it is on the chapter branch.
- P1017, for P1019's `kira-process::run`: `Stdin::File` and `Sink::File` take the file by value, and `run` drops its copies
  right after the start. P1017 passes pipe ends there and needs the end of file when the child leaves.
- P1017, for P1019: tell session 2 when `run` is on the chapter branch. P1017's last step (`ProcessLink`, `Service`) waits for
  it and must land before P1021.

### P1016 (answered before P1022, not needed to finish the phase)

1. `kira-service` takes `Door*` channels from the upstream pump, hands them in order to one handler, passes none to a
   window.
2. Door calls are answered while `DoorLife.Start` is pending.
3. `Relay` sends Start again after each restart, before it lets app calls through.
4. P1018 to P1020 open no `data.db` and take no `data.lock`.

### P1018's assumption

Confirmed: the Go data program takes no `app.lock` and opens no `kira.db` (only the `kiratest` split mode attaches
`kira.db` for test reads).
