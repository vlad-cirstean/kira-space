# Handover, 2026-12-23

Read `docs/WORKING_AGREEMENT.md`, `CLAUDE.md`, `../SPEC.md` (intro holds the chapter's owner decisions), then this file.
Delete this directory when the items below are done.

## State

- `chapter/v0.4.6`: P952 to P959 done. P959 shipped the driver-neutral specs, `kira-testhost`, the first GPUI pending
  list (2,347) and the spec lock. The patch sets of P959 and P960 step 0 are landed and removed.
- P960 open. Wave 1a streams wait in worktrees under `/Users/vlad/Work/kira-space-wt/` for landing: `stream/p960-q1`,
  `stream/p960-l1`, `stream/p960-c1`.

## Next, in order

1. Land the three wave 1a streams (Q1, L1, C1), then wave 1b (C2, C3, A1), then review; wave 2 after. See `../plans/P960.md`.
2. P961 onwards per `../SPEC.md`.

## P960 notes for wave 1

- Ownership: Q1 `kira-query`; L1 `kira-i18n`, `scripts/copy/check-catalog.ts`; C1 `kira-core/src/{clock,timer,behaviour,
  commands,shortcuts,persisted,log,external,ids}`; C2 `{tabs,workspace,settings,layout,mode,windows,opened}`; C3 `{work,oplog,
  agents,approvals,dialogs,prompts,update,terminals,scripts,repos,mobile}`; A1 `kira-app`, `kira-core/src/{slices,boot}`.
- Manifests are fixed. `kira-ui` dependency is added in wave 2.
- `kira-wire` has no generic backend log method seen: C1 decides how `log.rs` works.
- Query key `Debug` output includes arguments: keep secrets out of logs.
- Empty convention blocks: N29 (L1), N30 (C1), N31 (U0). C1 adds the `clock` family and its `primitives.md` row.
- `Clock::install(start, zone, locale, cx)` also carries the locale.

## Owner decisions not in SPEC

- Continue without asking. Do not ask about minor choices; pick the better one.
- Small saved settings in the new app: file in the data directory, starts empty.
- Dates and numbers follow the system locale; words stay English.
- Never compile while tests run (`scripts/build-gate.sh`, needs `flock`; macOS has none by default).

## Open for the owner

- Latency: with four 1 MiB reads in flight an empty call takes about 6 ms p95 against the 2 ms limit
  (`docs/architecture/known-open-items.md`).
- Licence reviews of the two darwin-only build-time packages are baselined (owner approved); nothing else pending.
