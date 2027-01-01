# Requests, wave 1

One section per session, append only.

## Session 2 to session 1

- P1005, for P1002: `wireapp` start that is expected to be refused, returning message and exit code.
- P1005, for P1018: `upgrade --home <folder>` command of the Rust backend: backup, upgrade, exit. No service, no key, nothing
  outside the folder.
- P1005, for P1018: test option "stop after step <id>", also after backup, copy, compare and remove.
- P1005, for P1018: if the migration `.sql` files move, change the path constant in `flowharness/oldhome`.
- P1005, before P1018: `rig.Snapshot` keeps file modes. It restores everything as 0644 today.
- P1006, for the join before P1017: `bytes` 1.12.2 and `tokio` 1.55.0.
- P1006, for the join before P1018: `rusqlite` 0.44.0, features `bundled` and `backup`.
- P1006, for P1018: a missing, refused, locked or wrong-length keychain item never leads to a new key while encrypted values
  exist. Today's Go code replaces an item of wrong length; do not port that. Key route: fallback (Go program passes the key over
  the private pipe) until the owner's answer, then the direct read through `security-framework` 3.7.0.
- P1006, for P1018: opening a database fails while another process holds the write lock, after a `busy_timeout` of 5 s.
  That took up to 7.3 s by the clock on macOS: set an own deadline where a bound matters.
- P1006, for the join before P1019: `pty-process` 0.5.4 (`async`), `rustix` 1.1.7, `sysinfo` 0.40.5.
- P1006, for P1019: process start time needs unsafe code on macOS (`proc_pidinfo`); `sysinfo` gives whole seconds. Linux
  reads `/proc/<pid>/stat`.
- P1006, for P1019 and P1040: start the login shell probe in a new session with no controlling terminal. With one, `zsh`
  on the arm64 runner waits at a `compinit` prompt until the time limit.
- P1006, for P1019 and packaging: `mimalloc` 3.7.3 for the musl targets. Add the musl targets only in the packaging script,
  which builds through `cargo-zigbuild`, not in `rust-toolchain.toml`.
- P1006, for the join before P1026: `bollard` 0.22.0, `default-features = false`, feature `http`, with `hyper-util`,
  `tokio-rustls`, `rustls` and `rustls-pki-types` as in the lock.
- P1006, for P1026: explicit endpoint only, no endpoint search by the library, no registry credentials. Own transport for TLS
  and dial-stdio. The library fails a whole list on an unknown enum value and reads nothing from disk use before API 1.52:
  decode those from the raw answer.
- P1006, for the join before P1027: `objc2-local-authentication` 0.3.2 (`LAContext`, `block2`).
- P1006, for P1027: Touch ID through `LAContext` in Rust. Owner result pending; until then the fallback is planned.
