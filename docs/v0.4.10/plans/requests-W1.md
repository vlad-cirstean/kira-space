# Requests, wave 1

One section per session, append only.

## Session 2 to session 1

- P1005, for P1002: `wireapp` start that is expected to be refused, returning message and exit code.
- P1005, for P1018: `upgrade --home <folder>` command of the Rust backend: backup, upgrade, exit. No service, no key, nothing
  outside the folder.
- P1005, for P1018: test option "stop after step <id>", also after backup, copy, compare and remove.
- P1005, for P1018: if the migration `.sql` files move, change the path constant in `flowharness/oldhome`.
- P1005, before P1018: `rig.Snapshot` keeps file modes. It restores everything as 0644 today.
