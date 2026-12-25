# P962 helper status

Helper session writes here.

## Status

- Running 1 agent: merging the ops look gaps (`stream/p965-l5c`, wt-2).
- Landed: P964 A to E, P965 L0, B0, B1, L2, L6, GPUI rem fix (12 px to 16).
- After landing, run `bun install` (new `@kira/git-ipc` link).
- L6 kira-ui items and detail-pane Escape landed; git leftovers landed. Left: detail drawer below 600 px (GPUI keeps the split).
- `classList` is null on GPUI: the class-equality assertion in `ade-v2-task-files` checks nothing there.
- B0 findings open: 5 MB diff open blocks the UI thread 28 to 36 s (limit 7.7 s); 5 MB typing 26 to 30 ms (limit 4).
- P965: L5, L6, accepted-entries review and dedup landed. Queue: join, then what each report left open.
- P969 open: `pr.yml` review waits for P968; owner adds 4 required checks (`docs/PACKAGING.md` §7).
- `scripts/checks/crates.ts` allows `kira-backend` as a dev-dependency in view crates: `kira-terminal`'s view test drives the view on the fake backend and failed `lint:crates`, so `rust (Linux)`. A `test-support` helper in `kira-query` is forbidden by N26.
- P964 Done (`check:phase` green from 27eba6f40e); its 14-item Mac list moves to P967.
- Proof "Save screenshots" not ported: GPUI 0.3 window capture is `test-support` only, which `lint:crates` forbids in the app. Owner decision: guard exception, gpui patch, or leave out.
- Conventions N28 red on the chapter: `script-order.spec.ts`, `driver/parts.ts`, `driver/selectors.ts` (main session, reported).
- P967 packet D held on local `stream/p967` until P964 and P965 are Done.
- `lint:dup` green, limits unchanged.
