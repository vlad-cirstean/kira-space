# Closure audit, P961 to P964

Read at `480e1c1707`, G3 at `8583f99a72`, 2026-12-25. Source, git log and grep only. Nothing built, linted or run.
Work in `../wt-1` and `../wt-2` that has not landed is not counted.
Paths under `kira-*` are in `apps/kira-space-gpui/crates/`.

Verdict: no row can be marked Done yet. One critical review finding is still open in code (P962, O-1).
Blockers shared by all four rows are listed first.

Limits: every critical and important finding of P964 was checked in code. P962 has about 60 important findings:
round 3, the round 2 helper packet and most of F1, AB1 and stream O were checked in code, the rest only by
their fix commits. Minor findings were sampled. Findings files are not updated after fixes, so their "open" lines prove
nothing.

## Shared by all four rows

- **G1** `bun run check:phase <start>` is recorded green for none of the four. Last recorded run (P963, base `bca85ca9`)
  was red. Needs one run on a quiet box after G2. Size small, plus what it finds. Owner: join runner.
- **G2** `lint:dup`: last recorded `rs.prod` 2036 against limit 30, `family.cache` 107 against 106, `ts.test` 14403
  against 14380 (`requests-P963-wire.md`, P963-9). Later commits removed clones; current value not measured. Decision of
  2026-12-25 to skip `use` lines is not in `scripts/dedup/` yet. Size medium to large. Owners: `scripts/dedup`, then each crate.
  Seams for the clones: `kira-core/src/view/{dialog_host,tree_panel,config_secrets}.rs`, `PageHost` in `kira-data`.
- **G3** Spec lock (N28): served. `6518ef41c8` exempts the three decided commits after a read of their diffs.
- **G4** Result sections: P961 has one marked Open; P962, P963 and P964 have none. Size small. Owner: orchestrator.

## P961: Wave 1

Done: heavy widgets, shell and board built; H2 run and recorded; review rounds 1 and 2 have no open critical finding.
WebKit rows were run in P964.

Open:

- D-11, `kira-git-state/src/graph_view.rs`: plan and lanes are built off the UI thread from 50,000 rows only; below that each
  page rebuilds in place. Listed in `P965.md`. State in the Result that it is not important, or fix it. Size small to medium.
- Speed of graph and terminal against P957 was never recorded for H2. `kira-bench` now has both subjects.
  Size small: one run on a quiet box, or name P965 in the Result.
- G1, G2, G4.

Moved: look compare beyond grid and console, S-1 contrast claim (P965); `Windows` cache never drops an entry, no spec
presses Format (P966); T-1 and T-2 (P970); Mac-only checks (P967).

Stops Done: G1, G2, the Result, and a written home for D-11 and the two speed numbers.

## P962: Wave 2

Done: all slices landed, the review, thread, uncommitted-diff and port slices included. Checked fixed: round 3 I1 to I6,
helper H-1 to H-6, AB-1 to AB-3, O-2, O-5, A1-1.

Open review findings, confirmed in code:

- **O-1, critical, data loss.** `kira-review/src/file_view.rs:535-560` (`enter`). Sets `saved` and the base hash from a
  fresh read, but never puts that text in the editor. File changes on disk while its tab is in front; Edit, type, Save: old
  text plus the edit overwrites the newer file with no conflict. Web sets the text (`useFileEdit.ts:205`).
  Rereading on tab return narrows it, does not close it. Fix with the existing `sync` (`file_view.rs:479`), after
  `begin`. Add a UI spec case for both drivers. Size small. Owner: `kira-review`.
- **O-3, important.** `kira-review/src/diff_view.rs:187-204`. A failed reread sets `State::Error` and keeps `shown`; the next
  good read of the same diff returns early, so the error stays. Overlapping reads have no order guard.
  Size small. Owner: `kira-review`.
- **O-4, important.** `kira-review/src/file_view.rs:304-311`, `kira-git/src/file_tab.rs:53,73`. A restored `revealLine` goes
  through `reveal`, which focuses the editor. Restored tabs take focus. Size small. Owners: `kira-review`, `kira-git`.
- **O-6, important.** `kira-core/src/work/blame.rs:39` `BlameStatus` has no user; repository files show no blame in the status
  bar (web `BlameStatusItem.vue`). Extend that owner; the Files window already reads `FileView::blame_byline`.
  Size medium. Owners: `kira-git`, `kira-shell`.
- **O-7, important.** `kira-review/src/file_view.rs:432,439`. Every change and caret move copies the whole text on the UI
  thread, up to 8 MiB. Size small to medium. Owners: `kira-review`, `kira-editor`.

Open scope:

- Repository settings form not built: the page shows identity and colour only
  (`kira-ade/src/repos.rs:637`). About 27 pending cases wait: `repo-config-file` 8, `repo-config-form` 7,
  `repo-script-picker` 7, `repo-services` 2, `ade-repos` and `ade-v2-repo-script` part. Decided 2026-12-25: rebuild, with four
  additive test-support edits. Extend `kira-core/src/behaviour/config_draft.rs`
  (`primitives.md` "Config form draft"), as the three other form dialogs do. Size large. Owner: `kira-ade`, `kira-core`.
- Stream filter has no calendar button (`requests-P962.md`, lane A). Reuse the cell editor's
  `kira-data/src/celleditor/date_picker.rs`. Size small to medium. Owner: `kira-data`.
- Task title bar `padding-left`: decided that app and driver answer it; no code in the GPUI driver yet. Size small.
  Owners: `packages/workbench` driver, `kira-core/src/view/task_bar.rs`.
- H3 never recorded: no `P962-red.md`, no Result. Needs tier A and B, web run of changed locked specs, close flush on the real
  app, speed of grid, graph, terminal, 20,000-line diff, 300-file review and 5,000-row tree. Size large. Owner: join runner.
- Pending list holds 159 cases. H3 item 7 wants a P964 or P966 reason per case; no such list exists. Size medium.
- `requests-P962.md` and `requests-P962-helper.md` still hold dozens of "Open" lines, many served. Plan wants each closed.
  Close, or move to P965, P966 or P970. Size medium. Owner: orchestrator.
- A1-3, A1-4, A1-5 (beautify, same as web today) wait for a decision to change the web too. Minor.

Moved: rest of the pending list (P966, by its own row); look requests (P965); second OS window cases (P966).
Moot: "no port dialogs", "no review threads" and "diff slices not started" in older handovers; all landed since.
Virtualised logs stay as they are by decision; the driver reads the full text.

Stops Done: O-1, O-3, O-4, O-6, O-7, repository settings form, calendar, title bar check, pending reasons, request lines, H3 with its Result, G1 and G2.

## P963: Wire correctness

Done: clause 1, generated required fields; clause 2, `jsonx.Strict` on every sidecar lane (`internal/sidecar/dispatch.go:69`,
`hostcalls.go`, `server.go`, `adapterhost/dataframe.go`, `graphplane/plane.go`, `bridge/gitgraph.go`); clause 3,
`kira-wire/tests/contract.rs:356` over the generated `RECORDED` list. Both reviews fixed. P963-10 is served: the
three crates no longer name `kira-backend`. P963-11 has fix commits (`c734931646`, `b272cba9e5`), not run here.

Open:

- P963-8: `kira-query/src/hub.rs:183` only prints a refused event. The row says mismatches fail loudly. State fed by events
  alone needs a refetch or a failed state: `kira-api/src/grpc/view.rs:150` returns on it, git change in `kira-git-state`. Reuse
  `hub::on_resync`. Size medium. Owners: `kira-query`, `kira-api`, `kira-git-state`.
- Two hand checks of the plan are not recorded: a missing field fails, a removed recorded entry fails. Size small.
- P963-3, P963-5, P963-7: `primitives.md` rows missing for `internal/jsonx`, recorded wire values with `cmd/wirerecord`, and
  `internal/reporoot`. The agreement wants the row in the commit that adds the seam. Size small. Owner: docs.
- P963-4: `docs/DEV_ENVIRONMENT.md` does not say how to re-record wire values. Size small. Owner: docs.
- G1, G2, G4.

Moved: P963-12, listed UI specs that fail without the wire change too (P966).

Stops Done: P963-8, the two hand checks, the docs rows, G1, G2 and G4.

## P964: Windows and system integration

Done: every packet landed. AC-1 to AC-6, D-1, B1-1, E-1 to E-5 and E-12 are fixed in code. Relay, application menu and
shortcut rows are in `primitives.md`. Desktop specs run in `pr.yml` job `gpui-window`.

Open:

- No important finding open. Minor findings E-6 to E-14 and the D minors were only sampled; E-9 and E-13 are fixed.
  Size small. Owners: `kira-app`, `kira-testhost`, `scripts/checks`.
- G1, G2, G4. P964 has no blocker of its own.

Moved: owner Mac list, 14 items (P967); two web-only WebKit rows (P966). Required checks on GitHub are an owner-only setting.

Stops Done: G1, G2 and the Result.

## Order that closes most

1. O-1 now, alone. Then O-3, O-4, O-7 by the same writer: same crate.
2. The `use` skip of G2, then remaining clones.
3. P963-8, hand checks and docs rows.
4. One `check:phase` run. P964 and P963 can close there, P961 with its Result.
5. Repository settings form, O-6, calendar and title bar check, then H3 for P962.
