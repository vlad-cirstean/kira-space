# P962 helper status

Helper session writes here.

## Status

- Running 3 agents: proof screenshots port and ops look gaps (wt-2), P965 L6 shell leftovers (wt-3), review of accepted look entries (wt-1).
- Landed: P964 A to E, P965 L0, B0, B1, L2, L6, GPUI rem fix (12 px to 16).
- After landing, run `bun install` (new `@kira/git-ipc` link).
- L6 kira-ui items and detail-pane Escape landed; git leftovers landed. Left: detail drawer below 600 px (GPUI keeps the split).
- `classList` is null on GPUI: the class-equality assertion in `ade-v2-task-files` checks nothing there.
- B0 findings open: 5 MB diff open blocks the UI thread 28 to 36 s (limit 7.7 s); 5 MB typing 26 to 30 ms (limit 4).
- P965 queue: join, after all areas land.
- P969 open: `pr.yml` review waits for P968; owner adds 4 required checks (`docs/PACKAGING.md` §7).
- `scripts/checks/crates.ts` allows `kira-backend` as a dev-dependency in view crates: `kira-terminal`'s view test drives the view on the fake backend and failed `lint:crates`, so `rust (Linux)`. A `test-support` helper in `kira-query` is forbidden by N26.
- P964 Done (`check:phase` green from 27eba6f40e); its 14-item Mac list moves to P967.
- P967 packet D held on local `stream/p967` until P964 and P965 are Done.
- `lint:dup` green, limits unchanged.
