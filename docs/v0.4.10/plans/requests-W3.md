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
