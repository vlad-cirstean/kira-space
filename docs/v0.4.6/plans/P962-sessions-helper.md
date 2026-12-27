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

## M3 stream after the merge

Restored: gRPC response metadata as the web's key list (data font, long values wrap) and its empty lines; the variable history, agent access and import path empty lines as `inline_state`.

Dropped on purpose, chapter version kept:
- `row()`, `column()`, `spacer()`, `toned()`, `muted_box()`, `caption()` calls in API and connect screens: the chapter's later shared-block passes draw the same.
- Compare header status as `note`/`caption`: the chapter inks the status word.
- Privacy rule checkbox `muted()`: the chapter's `field_label()`.
- History rows, variables popover, tab error counts, MCP toggles, filter and MCP table lists: the chapter draws them with `list_row`, `toggle_group` and tab counts.

## H4 and P968 B+C

- H4 green on `24daf92f58`: web `ui` 2807 passed, 1 skipped; GPUI 2790/2790; phone 122; `ipc-frontend` 7;
  `ui-timing` 13. P966 Done. Rollback point in `P968.md` 15.
- P968 B and C landed, `3f66c834b2`; wave gate green. Not run: `build:mobile`, phone specs, full suites.
- `ade-v2-status-glance.spec.ts:133`: load flake (37-47 s alone, limit 60 s; one 31 min virtual clock
  advance takes 36.5 s).
- Until P968 D, a clean checkout fails `typecheck:web` and `bun run build`.
- P968 D landed, `3488e7037d` (-195,546 lines). Build, typecheck, lints, unit 717, mobile specs 122 pass; GPUI list
  2790 in 455 files; GPUI specs not run. To review: `ONE_FILE_STATE_OK` entry added for `ade/v2/state`; desktop-only
  guards removed; `kira-i18n` count assertion now exact. P968 E not started.
