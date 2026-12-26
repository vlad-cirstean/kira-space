# P968 start gate audit

Tree `15584d7ba6`, 2026-12-26. Read-only check of `P968.md` §2. No Rust or Go compile, no spec run.
Ran `lint:rules` and `specLock.ts` only.

Verdict: gate closed. 3 rows unmet (1, 2, 16). Row 3 holds only on an older tree.

| # | Gate | State | Evidence |
|---|---|---|---|
| 1 | gpui-pending empty, P966 Done | **unmet** | `gpui-pending.json` holds no case (`metrics: {}`). `SPEC.md` P966 row is `Open` |
| 2 | H4 green, both drivers, one commit | **unmet** | GPUI: 2790 of 2790 on `7084ae73dd` (P966 row). Web: `79648bd80c`, 2803 passed, 4 failed, 1 skipped (`H4-web.md`). Two different trees. `repo-file-tree.spec.ts:42` fails 15 of 15, with the owner. The other 3 passed alone. 6 cases newly tagged `@desktop` wait for the owner to confirm |
| 3 | No failing non-pending GPUI spec | met on `7084ae73dd` only | `f4f24abbea`, `d9b42fe7d9`, `2d4fb8e867` changed product code later, with no full run since |
| 4 | Spec lock and N28 | met | `lint:rules` with `KIRA_CHECK_BASE` = merge base (the tip itself): green, `conventions` ran and passed, 9 members skipped on a green stamp. `specLock.ts` exit 0 |
| 5 | `tests/ipc` frontend specs on GPUI | met | `tests/ui/studio/ipc/`: 6 specs, 7 tests. Count again at H5 |
| 6 | `@web` tests settled | met | `P968-web-tests.md`: ported 104, covered 18, browser 17, rust 11, bench 8, `port` 0 |
| 7 | Look comparison finished | met | `SPEC.md`: P965 Part 1 and 2 `Done` |
| 8 | GPUI look baseline exists (A2) | met | 195 files in `tests/visual/__gpui__`, last changed `2d4fb8e867`. Comparison not rerun |
| 9 | `tests/e2e-real` successors | met | `specs/real-{repo,docker,db,grid,windows}.spec.ts`; `terminal.spec.ts:335` holds keystroke order |
| 10 | P967 packet D | met | `package` is `sh scripts/package-app.sh`; `release.yml:103` runs `bun run package` |
| 11 | Owner Mac list | not a gate | Record as unchecked on Mac |
| 12 | Owner "go" | met | `open-items.md` A, A1. Quote goes in the first removal commit body |
| 13 | Parity review findings closed | met | See below |
| 14 | P965 hand-off: baseline choice, examples | met | Text dumps. Packet X landed: no `examples/{grid,editor}`, no `cmd/{gridsidecar,g1measure}`, no `AppProcessSet`; `N26_POC_ALLOW` holds only `harness/src/lib.rs` |
| 15 | Other writers out (§0) | not provable from the tree | `wt-1`, `wt-2`, `wt-4` are clean with no commit outside `HEAD` |
| 16 | Rollback commit id recorded | **unmet** | None in `P968.md` §15 or `SPEC.md`. Orchestrator writes it before the first B or C commit |

## Parity review (row 13)

Checked at each finding's site, by source read and grep. No finding was reproduced.

- `review-parity-d.md` D1 to D20: closed in code. D4 leaves no `mouse_position()` in a press; the four
  callers left are drag, tooltip, edge and scroll. D6 opens from the band root (`kira-ade/src/plan.rs:1047`).
- `review-parity-d-rest.md` G1 to G9, R1 to R4, E1 to E8: closed in code.
- Areas both files list under "Not read" were never compared. No finding, so not a gate item.

`P968.md` §0 also lists "B1 fix and H6" beside the parity review. `open-items.md` C8 puts both under P971.
They are not Step D findings and not a §2 row. This audit did not check them.

## To open the gate

1. Owner answers `repo-file-tree.spec.ts:42` (tag `@desktop` or fix the web app) and the 6 tagged cases.
2. Run web `ui` and GPUI `ui` on one commit, both green. Covers rows 2 and 3.
3. Mark P966 Done.
4. Write the rollback commit id in the P968 Result.

`open-items.md` C4 is stale: it says H4 has not run.

## Preparation before the gate

§2 allows packet A before the gate and forbids removal commits. §10 gives no allowance for B, C, D or E.
Packet A (§15: A1 to A4b, second pass), A2 and X have landed. No preparation is left. Nothing else was done.
