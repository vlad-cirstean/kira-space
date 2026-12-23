# Handover, paused 2026-12-23

Work stopped by the owner to resume on another machine. Nothing runs. Delete this directory once both patch sets are landed.

Read `docs/WORKING_AGREEMENT.md`, `CLAUDE.md`, `../SPEC.md` (intro holds the chapter's owner decisions), then this file.

## State

- `chapter/v0.4.6` is the only pushed branch. P952 to P958 done.
- P959 open. P960 open, started in parallel (owner).
- Two streams sat on local branches the pre-push hook refuses. They are patch files here:

| Dir | Base | Content | Verified | Applies on this tip |
|---|---|---|---|---|
| `p960/` (5) | `814c037f5` | P960 step 0 | `rust-check` passed, then one edit to `kira-core/src/timer.rs` checked by fmt, clippy, hooks | yes |
| `p959-b/` (4) | `fe37d77ea` | P959 Rust test host | pre-commit hooks only; no Rust test, contract or scenario run | conflict in `docs/architecture/gpui-testing.md` only |

Apply with `git am --3way docs/v0.4.6/handover/<dir>/*.patch`. In the doc conflict keep both sides' sections.

## Next, in order

1. Set up: `bun run setup`, `bun run build:test`, `bun run build:mobile`, `sh scripts/install-cargo-shear.sh`,
   `scripts/codegraph-setup.sh`. Rust is pinned by the toolchain file.
2. Apply `p960/`, run `sh scripts/rust-check.sh`. Apply `p959-b/`.
3. P959 Rust host:
   - Rewrite `crates/kira-testhost/src/views/probe.rs` to match
     `packages/workbench/src/testing/ui/driver/contract/probe/index.html` (test ids differ almost everywhere; add `leak` button).
   - Items in `../plans/P959-gpui-gaps.md`: `close` returns written `storage`, call ids unique per process, per-side borders,
     heading `level`, state attributes on owner marks.
   - `grid` view leaks `TableState<GridDelegate>` and `SelectionEvents` on close. Fix at the cause, never filter the report.
   - Do the reuse search (skipped so far): `codegraph_explore` plus `docs/architecture/primitives.md`. Check
     `kira-testhost/src/legacy.rs` against `harness/src/hook.rs`.
4. `bun run test:ui:gpui` on the driver contract (42 cases), then with `--blank` (every case must fail), then GPUI grid and
   gutter scenarios. Fix in Rust or the GPUI driver only.
5. P959 step 3 rest (`../plans/P959.md`): H1 batch, first pending list, spec lock, remove `scripts/spec-conversion`, close row.
   Full web UI suite last ran before the review fixes (2,506 passed, 1 failed then fixed, 1 skipped).
6. P960 wave 1a (Q1, L1, C1), then 1b (C2, C3, A1), then review; wave 2 after P959 lands. See `../plans/P960.md`.
7. P961 onwards per `../SPEC.md`.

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
  (`docs/architecture/known-open-items.md`). The asserted one-read case also failed once under load (2.27 ms).

## Box-specific, do not carry over

Cloud box was Linux, 4 cores: `node_modules` overlay mounts for worktrees, Xvfb and lavapipe, shared cargo target in
`~/.cache/kira-cargo-target`. On macOS: `bun install` per worktree, no Xvfb. Only one macOS build has ever run (CI run 1:
window, table, editor); terminal, graph, Mermaid and global shortcut never built there.
