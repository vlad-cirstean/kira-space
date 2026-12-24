# Handover, 2026-12-23

Cold start on the Linux box. Read `docs/WORKING_AGREEMENT.md`, `CLAUDE.md`, `../SPEC.md` (intro holds the owner decisions),
then this file. Branch `chapter/v0.4.6`. Delete this directory when the items below are done.

## Where we are

- P952 to P959 Done. P960 (GPUI base layer, row Open in `../SPEC.md`) is built: crates `kira-query`, `kira-i18n`, `kira-core`,
  `kira-app`, `kira-ui`, `kira-gallery`, `kira-css` under `apps/kira-space-gpui/crates/`. Waves 1a, 1b, 2a, 2b are joined.
  Early review round fixed (`../plans/review-P960-core.md`, base `8a926251c`).
- Widget specs (`apps/kira-space/tests/ui/widgets`): 94/94 on web, 91/94 on GPUI (`wfix2.md`).
- P960 NOT done: (1) closing review, one Opus reviewer over the four dimensions of `docs/WORKING_AGREEMENT.md` "Code review",
  scope everything since the early review's base `8a926251c`; (2) one Sonnet fixer; (3) freeze of `kira-ui`, `kira-core`,
  `kira-query` (`../plans/P960.md` "Review and freeze"); (4) mark P960 Done in `../SPEC.md` with a Result.
- P961 and later NOT started. Owner: do not start the next phase until told.

## Next, in order

1. Closing P960 review: findings file under `../plans/`, committed before the fixer starts. Reviewer may start on the join's pinned tip.
2. Fixer, then one wave gate (not one per step).
3. Freeze, SPEC row Done with Result. The handover files in this directory feed the Result.
4. Ask the owner before opening P961. Then Opus plan first; at most 6 writers (`../plans/P960.md` "Compile gate").

## Standing rules changed this session

Check pipeline: commit is the fast gate; push, join and wave gate are the heavy gate; stamps are shared by worktrees; join
runner exports `KIRA_CHECK_BASE`; rebase, never cherry-pick; one wave gate after the fixer. Rules: `docs/WORKING_AGREEMENT.md`
"Checks". Where each check runs, stamp rule: `docs/architecture/check-pipeline.md`. Rationale: `../plans/check-strategy.md`.
Hook and stamp usage: `docs/DEV_ENVIRONMENT.md`. Speed work: `lint-speed.md`.

## lint:dup

Rust duplicate dedup landed: streams A, B, C and the join. New crate `kira-css` (tokens read by build script and harness), timer
moved to `kira-ui` (below `kira-core`), `Debounce::call_after`. Baseline `rs.prod` lowered from 49 to 30 in
`scripts/dedup/baseline.json`. Never raise it.

## Open items

- 3 GPUI widget spec failures, detail in `wfix2.md`:
  - forms "a textarea takes multi-line text": guard `text no mark records` in `kira-testhost/src/shaped.rs` fires on the editor's
    never-painted measurement string. Guard not loosened.
  - forms "Space flips the focused checkbox": needs a host `Focus { node }` command (`protocol.rs`, `app.rs`, kept focus handle
    on the record `Node`, `gpui.ts focus()`). Spec-locked: own commit with a lock row.
  - splits "the divider is a focusable separator": needs a gpui-base patch or a replacement handle.
- W items skipped in P960: W1, W3 to W7, W9 to W11, in `../plans/P960.md` "Left for later phases".
- V1 leftovers (`V1.md`): `FrameParts` empty in `Shell`, update status-bar item not drawn, `NoRelease` placeholder,
  `operations_visible` missing (layout wire has none), per-window stores owned by P964, terminal glue owned by P961, palette
  command list has no caller. Shift+F10 / menu key on a tab not bound (`wfix.md`).
- Rust gallery pages hardcode their rows; sharing `gallery.json` needs a `kira-ui` change (`V2.md`).
- Twin rows left out on purpose: guards U135 (`Kbd` in `Button`), U28 (`Switch` outside settings panes), U4 (`ToggleGroup`
  outside `SecondaryTabs`); details in `V2.md`.
- `canonical_path` lacks NFC normalisation (`C2.md`, `C3.md`).
- Other leftovers: "Left" sections of `C2.md`, `C3.md`, `U2.md`, `U3.md`, `a1.md`.
- Owner items: latency limit (four 1 MiB reads in flight, empty call about 6 ms p95 against 2 ms,
  `docs/architecture/known-open-items.md`); darwin licence reviews are baselined.

## Not verifiable on the Mac: run on Linux

- Look compare (`apps/kira-space-gpui/specs/look/`): needs lavapipe, Xvfb, ImageMagick. Never ran (`V2.md`).
- The 22 macOS-WebKit-only web failures in `../plans/P959-red.md` (focus, Tab order, clipboard). Expected green on Linux.
  If not, investigate.
- Real-app close flush: `ui-settings.json` written on window close (`../plans/P960.md`, wave 1 close-flush check). The Mac
  refused Apple events.
- Heavy batch H2 onwards, at their points in `../SPEC.md`.
- A real `git push` pre-push full run. Here it was run from stamps only.

## Go backend

Stays until after P968. No Rust move this chapter. Go-side fixes for P967 and P968: `../plans/audit-go-to-rust.md`.

## Environment

- The Mac ran 6 parallel writers; the Linux box is faster.
- Setup per `CLAUDE.md`: rtk and CodeGraph (`scripts/codegraph-setup.sh`, `docs/DEV_ENVIRONMENT.md`).
- Sidecar tests: build tag `kiratest` (`docs/DEV_ENVIRONMENT.md`). Sidecar integration tests are Linux only.
- Compiles and gates go through `scripts/build-gate.sh` (needs `flock`; macOS has none, so the Mac ran unguarded).
- Owner decisions beyond `../SPEC.md`: continue without asking on minor choices; small saved settings go in a file in the data
  directory, start empty; dates and numbers follow the system locale, words stay English.
