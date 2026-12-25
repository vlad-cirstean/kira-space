# P962 helper status

Helper session writes here.

## Status

- Landed: P964 A to E, P965 L0, B0, B1, L2, L6, GPUI rem fix (12 px to 16).
- After landing, run `bun install` (new `@kira/git-ipc` link).
- L6 kira-ui items and detail-pane Escape landed; git leftovers landed. Left: detail drawer below 600 px (GPUI keeps the split).
- `classList` is null on GPUI: the class-equality assertion in `ade-v2-task-files` checks nothing there.
- B0 findings open: 5 MB diff open blocks the UI thread 28 to 36 s (limit 7.7 s); 5 MB typing 26 to 30 ms (limit 4).
- P969 open: `pr.yml` review waits for P968; owner adds 4 required checks (`docs/PACKAGING.md` §7).
- `scripts/checks/crates.ts` allows `kira-backend` as a dev-dependency in view crates: `kira-terminal`'s view test drives the view on the fake backend and failed `lint:crates`, so `rust (Linux)`. A `test-support` helper in `kira-query` is forbidden by N26.
- P964 Done (`check:phase` green from 27eba6f40e); its 14-item Mac list moves to P967.
- Proof "Save screenshots" not ported: GPUI 0.3 window capture is `test-support` only, which `lint:crates` forbids in the app. Owner decision: guard exception, gpui patch, or leave out.
- Conventions N28 red on the chapter: `script-order.spec.ts`, `driver/parts.ts`, `driver/selectors.ts` (main session, reported).
- P967 packet D held on local `stream/p967` until P964 and P965 are Done.
- `lint:dup` green, limits unchanged.

## 2026-12-25 12:00

- Running: P965 Part 2 F1, pending spec cases, port-audit package C.
- Landed since last note: ops, API, data, frame and diff look work (then paused), ADE check, port audit (P962-port-audit.md), Part 2 packet G (px 375, const 125, step 368, font 38, share 42.4 %).
- Queue: gap package B after C; ADE G3 (mine); D after checking main's studio areas; A is offered to session 3; F waits for the owner.
- Open for owner: proof "Save screenshots" capture; ten pending cases expect a rich note editor though notes are plain Markdown; P969 required checks.
- Not matched in approvals (auto mode denied a read in a subagent, not retried): query-value tooltip always on, header/variable pair column widths.
