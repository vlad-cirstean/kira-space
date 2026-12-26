# v0.4.6 open items

Read at `09a5859c66`, 2026-12-26. Source, git log, greps, `codegraph_explore`, `check-conventions`,
`lint:gpui-style`, dedup ratchet. No build, no spec run. `?` marks a line taken from a note and not re-checked.
Paths under `kira-*` are in `apps/kira-space-gpui/crates/`.

## A. Needs owner

Owner, 2026-12-26: "You have permission to commit the exceptions And when it s the time to remove the old app. And i ll
handle gh checks only before the pr. So only stop before the pr, everything else do and don t wait for me". So: do not
wait for the owner; stop before opening the PR. Items with a proposed default take it and are reported.

1. P968 removal: go given. Run it when the look result is in. The Mac list does not gate it.
2. P967 Mac check (owner, not waited for; record as unchecked on Mac): `P967.md` 14 steps, plus P964 Mac list, P965 "Owner Mac list", P966 Copy all and Save by hand.
   P967 questions 1 to 3 run on their defaults unless the owner says otherwise.
   Window placement, two screens (one left of and above the primary, different heights): move a window to each,
   quit, relaunch, it comes back where it was; a new window cascades from the one in front. Not compiled for macOS.
4. GitHub ruleset required checks: owner does this before the PR. List in `docs/PACKAGING.md`.
5. Optional: allow one `workflow_dispatch` of `pr.yml`. No CI run has proven P969 Part 1.
6. Four 1 MiB reads in flight: empty call p95 about 6 ms against 2 ms. Proposed: set the four-read limit at 10 ms.

## B. Ready for a writer

Owner, 2026-12-26, packaging: "Yes switch to cargo packager and the downsides are accepted. I don t really need the
singing and custom dmg either way". Use `cargo-packager` for the bundle, its own signing and its default DMG; drop
`mkdmg` and the custom signing script (`P967-packager.md`). The app must still start on Apple silicon (ad hoc
signature). This also is P967 packet D (the `package` command, `release.yml`, `install.sh` checks).

Sets are file-disjoint unless said. B1 to B6 are crate sets.

1. **ADE**: none left.
2. **Review**: none left.
3. **Editor and diff** (`kira-editor`, `vendor/gpui-component/src/diff`):
   - Large-diff memory, `P971-editor-memory.md`: step A landed. D, E, C and B (`malloc_trim` is in the bench only) are not.
     RSS is inside the 850 MiB limit. The SQL overlay marks every token, so a large SQL diff now holds more marks
     (not measured).
4. **Git**: none left.
5. **Ops** (`kira-ops`):
6. **UI kit**: none left.
7. **Pending list** (specs, `gpui-pending.json`): 2 cases stay listed, neither is writer work.
   - `graph-blank-rows` "relayout that races a scroll and a click": not a GPUI bug. The case drives the browser's
     layout `Worker` (`support/layoutWorkerProbe.ts`, spec-locked) and reads the DOM. GPUI lays out off thread from
     5,000 rows, draws rows and their sizes from the current plan each frame, and names a pressed row by commit, not
     index. `kira-git/tests/painted_row.rs` covers a click across a publish.
   - `ui-leftovers` "notes toolbar toggles expose aria-pressed": GPUI notes have no toolbar by owner decision.
8. **Look coverage** (`apps/kira-space/tests/visual`, mocks, `specs/look`): screens with no picture on either side:
   - Truncated result, Mongo and Redis consoles, set Redis key (list, sorted set and stream are pictured), file and
     diff editor.
   - Git search and rebase dialogs.
   - ADE approvals, review commits tab, board narrow, session header, launch dialog.
   - Context menus, drag, hover, terminal selection, search and scrollback.
   - DataGrip import report (only the preview is pictured).
   - Pictured, kept different: the Redis value editor is a textarea (web one-line input drops newlines); submit
     buttons show their Mod+Enter keys. The new states add unaccepted differences to item 9.
   - Seen by picture, not fixed: in the create worktree state the web shows the commit detail loading beside the
     dialog, GPUI leaves it empty (selection logic, not look); ADE workflow rows are 2 px lower; key/value rows are
     12 px narrower than the web's.
9. **Look differences** (look run of 2026-12-26): every accepted row names a value or bound, and none is dead.
   `specs/look/compare.ts` still fails with 10594 unaccepted differences over 157 states. Causes, and what needs a
   spec-locked change: `look-compare-triage.md`. CI runs only its `--self-check`.

Mid-chapter duplication review, left open:

- `apps/kira-space/tests/ui/studio/grid-commit-in-flight.spec.ts` presses F5, which does nothing on web: Refresh
  by F5 is a native menu accelerator there. `grid-connection-drop.spec.ts` has the form that drives both
  (`REFRESH_BY`).

Mid-chapter review nits left as they are:
- `kira-ade/src/plan/tip.rs` `tone: Option<Tone>` stays: `BranchTip` derives `Default` and its empty state has no tone.
- `kira-ade/src/repos.rs` controls stay enabled while a write is pending. A refused press now sends no call, so
  page and backend agree; disabling would drop the same press.
- A concealed textarea hides its caret and selection: stated in `docs/architecture/known-open-items.md`.
- GPUI No repository panel has no folder-list error or Retry (web `NoRepositoryPanel.vue`): it takes the folder from
  the window's repository list, not from a load of its own, and the graph view exists only for a listed record, so
  the state is unreachable. A failed pick does show its error.

A config file write (or the form step's problem) that fails after its dialog closed is only logged, as in the web app.

Unsaved files on a system quit (owner, 2026-12-26): no drafts. Cmd+Q, menu Quit, window and tab close and an
updater restart ask. Dock Quit, logout and shutdown drop unsaved edits without asking; `on_app_quit` still writes
`Persisted` and ends the backend. It runs no `FlushBarriers`, so a tab (1000 ms) or mode (150 ms) save still in its
quiet moment is lost there too.
Owner, 2026-12-26: intended, drop unsaved work there. No fix.

## C. Waiting on other work

1. P971 main items M1, M3, M4, M6, M8, M10, gRPC schema spawn: in flight on `p971-main-items` (`wt-2`, not landed).
2. Check holes R1 to R13 (`P965-check-holes.md`; no `gpuiBlocks.ts` yet) and their sites: after B1 and C1.
   Lower the style and dedup baselines in the same pass.
3. P965 Part 2 close (goal 3): after C2.
4. P965 Part 1 close: full look compare and benches again, after B and C1. Last numbers predate many fixes;
   done-when (equal within 1 px or accepted) was far from met.
5. P966: sampled packet review. Full GPUI run done on `b85b507cbb` (2026-12-26): 2,629 run, 2,628 passed, 1 failed
   (20.1 min, 4 workers, nothing else building). The 2 pending cases are left out, so not run.
   The failure was real, fixed in `67b761cdca`: `console-large-result` "documents tab ... 10,000-document page", frame
   gap 536 ms of 500 ms (alone, 1 worker: 3 of 8 failed). The list built every document's tree on the UI thread to size
   its rows. After the fix, alone: 10 of 10 pass, 324 to 441 ms. About 200 ms of that reading is the test host taking a
   27 MB frame, so a loaded machine can still push it up.
   On `67b761cdca` the console, document and mongo specs plus the spec files changed since `b85b507cbb`: 245 passed.
   No second full run; later commits are covered by their own specs only.
6. `check:phase` and GPUI suite for commits after `ff56fc2fad` and `27eba6f40e`: after C5's writers land.
7. P962 row Done: after C6. `console-large-result` documents failure settled by `67b761cdca` (C5); huge cells stays
   load-sensitive. `ConfirmDialog` leak report dropped, not reproduced (`e7c1f7cadf`). Request entries checked
   (`requests-P962.md` "Phase close check"). Only `check:phase` from `bca85ca9` is left.
8. P967 packet D and row: after owner Mac check (A2).
9. P968: after A1, P965 and P967.
10. P969 Part 2 and P970 part (b) (docs, primitives, guards for the post-removal tree): after P968. P970 part (a) landed.
11. P970 `CLAUDE.md` Frontend text for the owner (`P970.md` 7): after P968.
12. P971 delta review, H6: last. The whole-app duplication review has no committed findings file for screen
    crates; only the `P971-*.md` plans and C1's list.
13. Vendored `gpui-component` and `gpui-base`: drop when upstream releases cover the patches.

## Checked and dropped

Review findings `review-P969-P964B1` (CI-1 to CI-4, CI-6, B1-1 to B1-3), `review-P965p2-f2` 2 and nits 11, 12,
the `review-P965-l0` important set (fix commits `a8cc5b34dd`, `c1645bc8f6`; findings not re-seeded), stale diff tab,
repo settings form, stream calendar button, masking prompt, services Run, NFC path, ADE Later family chip focus,
ops schedule target submit, git submit footer and boot error, data popover forms, look goals 1 and 2,
Review code command (served by the ADE Plan view), `menu_events` subscriptions (kept: shared UI specs push those
channels), P962 Result and known-open text, `handover/`.
Also dropped: File view fold chevron on line 1 (vendored `gpui-base` shows it on the caret's line, Monaco on hover
only; not worth another vendor patch); File view inline blame (draws after the caret line, look picture
`git-diff--git-file-blame`); deleted lines in `review/removed.rs` (red as the web's, not an error message); Automations
rows' right-click menu (the web's rows have no button either; menu key and Shift+F10 work); Docker unavailable Retry
(already `empty_state` and `action_button`, as the web's).
Completion popover font and item detail: not part of the reported size and icon differences, left as the library's.
UI kit notes: long menu scroll to highlight (`bring_into_view`), read-only `NumberInput` label, secrets heading case and
`gh-token` font (already as the web's); splitter extra frame at first mount (vendored `gpui-base` settling frame, not
visible); `field_legend` returning `Div` and `Badge` raw colours (no visible difference; `check-tokens.sh` refuses
literal colours).
Duplication review, finding 17: the history button, clear button and count button are shared. The filter bar rows stay per
view: the grid marks a failed read on its where box, the documents bar reverts on Escape, field widths differ. The count tooltip's
exact, approximate and stale words stay grid only, as the web's document toolbar has none.
