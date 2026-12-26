# v0.4.6 open items

Read at `3a2e9d9cc2`, 2026-12-26. Source, git log, greps, `codegraph_explore`. No build, no spec run. `?` marks a
line taken from a note and not re-checked. Paths under `kira-*` are in `apps/kira-space-gpui/crates/`.

## A. Needs owner

Owner, 2026-12-26: "You have permission to commit the exceptions And when it s the time to remove the old app. And i ll
handle gh checks only before the pr. So only stop before the pr, everything else do and don t wait for me". So: do not
wait for the owner; stop before opening the PR. Items with a proposed default take it and are reported.

1. P968 removal: go given. Run it when the look result is in. The Mac list does not gate it.
2. P967 Mac check (owner, not waited for; record as unchecked on Mac): `P967.md` 14 steps, plus P964 Mac list, P965 "Owner Mac list", P966 Copy all and Save by hand.
   P967 questions 1 to 3 run on their defaults unless the owner says otherwise.
   Window placement, two screens (one left of and above the primary, different heights): move a window to each,
   quit, relaunch, it comes back where it was; a new window cascades from the one in front. Not compiled for macOS.
4. GitHub ruleset required checks: owner does this before the PR. List in `docs/PACKAGING.md` §7 and
   `P969-plan.md` §5.
5. Optional: allow one `workflow_dispatch` of `pr.yml`. No CI run has proven P969 Part 1.
6. Four 1 MiB reads in flight: empty call p95 about 6 ms against 2 ms. Proposed: set the four-read limit at 10 ms.
   In work on `fix/latency-four-reads`, not landed.

## B. Ready for a writer

Owner, 2026-12-26, packaging: "Yes switch to cargo packager and the downsides are accepted. I don t really need the
singing and custom dmg either way". Done (`scripts/package-app.sh`, `release.yml`).

1. **P966 review findings** (`review-p966-sample.md`), still in the tree:
   - M7: `kira-shell/src/config_sync/review.rs` `diff` keys the held `DiffView` by module and file only; preview
     texts changed by Deactivate are never set (`DiffView::set_texts` exists).
   - L3: `kira-data/src/proof/shot/run.rs` wraps one save failure in `failed()` twice.
   - L6: `config_sync/review.rs` Deactivate and Pull share one action slot.
   - L7: `sqs-poll-visibility.spec.ts` "moving window focus never polls" is still `@web`.
2. **Duplication review** (`review-duplication.md`, numbers are its findings), still open:
   - 2: connect's `file_dialog.rs` does not use `ConfigPane` (`kira-editor/src/config_pane.rs`).
   - 6: commit walk read twice; `kira-git-state/src/review.rs` `read_walk` still applies pages on the UI thread.
   - 7: `HashMap<WindowId, _>` globals in `kira-data/src/lib.rs` (two) and `kira-ops/src/automations/flow.rs`
     have no removal; `kira-git/src/lib.rs` has its own `on_window_closed`.
   - 11: `kira-ade/src/setup.rs` still runs its own 1 s timer loop.
   - 16: hand-built refresh buttons beside `paged::refresh_button`; `paged::halt_button` is a second Stop.
   - 17: two `filter_bar` (grid, documents).
   - 18: console saved queries and filter history keep own saved-list actions.
   - 19: `kira-data/src/grid/menu.rs` keeps local menu item helpers.
3. **Pending list** (specs, `gpui-pending.json`): 2 cases listed. P966 wants the list at zero and P968 gates on it.
   - `graph-blank-rows` "relayout that races a scroll and a click": not a GPUI bug. The case drives the browser's
     layout `Worker` (`support/layoutWorkerProbe.ts`, spec-locked) and reads the DOM. GPUI lays out off thread from
     5,000 rows, draws rows and their sizes from the current plan each frame, and names a pressed row by commit, not
     index. `kira-git/tests/painted_row.rs` covers a click across a publish.
   - `ui-leftovers` "notes toolbar toggles expose aria-pressed": GPUI notes have no toolbar by owner decision.
     `P968.md` 5.3 drops it at removal.
4. **Look coverage** (`apps/kira-space/tests/visual`, mocks, `specs/look`), no picture on either side (`?`):
   - Truncated result, Mongo and Redis consoles, set Redis key, file and diff editor.
   - Git search and rebase dialogs.
   - ADE review commits tab, board narrow, session header, launch dialog.
   - Context menus (git row menus are pictured), drag, hover, terminal selection, search and scrollback.
   - DataGrip import report (only the preview is pictured).
   - Pictured, kept different: the Redis value editor is a textarea (web one-line input drops newlines); submit
     buttons show their Mod+Enter keys.
   - Seen by picture, not fixed: in the create worktree state the web shows the commit detail loading beside the
     dialog, GPUI leaves it empty (selection logic, not look); key/value rows are 12 px narrower than the web's.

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

Proof screenshot errors are worded once (`kira-data/src/proof/shot/run.rs`): no test, as only a PNG encoder
failure doubled the text and nothing can inject one.

A config file write (or the form step's problem) that fails after its dialog closed is only logged, as in the web app.

Unsaved files on a system quit (owner, 2026-12-26): no drafts. Cmd+Q, menu Quit, window and tab close and an
updater restart ask. Dock Quit, logout and shutdown drop unsaved edits without asking; `on_app_quit` still writes
`Persisted` and ends the backend. It runs no `FlushBarriers`, so a tab (1000 ms) or mode (150 ms) save still in its
quiet moment is lost there too.
Owner, 2026-12-26: intended, drop unsaved work there. No fix.

## C. Waiting on other work

1. P962 row Done: only `bun run check:phase bca85ca9` is left. Run it after B writers land, with nothing else
   building. It also covers commits after `ff56fc2fad` and `27eba6f40e`. H3's web driver, look compare and bench parts
   are not re-run. `console-large-result` huge cells stays load-sensitive.
2. P965 Part 2 close: final audit of the three share goals and a phase check.
3. P965 Part 1 close: after C2. By-eye side-by-side pass (the `compare.ts` count is a pointer, not a gate; CI runs
   only `--self-check`) and benches again. Look lines still to judge, from `requests-P965.md` (`?`):
   - browse selected key and completion row dimmer; grid cell editor white outline;
   - `order_id`, `product_id` not cut as on web; review diff collapsed wording, context line 1, hatch;
   - compare file label size, split diff trailing line, overview ruler; links category column order;
   - Docker engine overview cards a few px shorter.
4. P966 row: after B1 and B3. H4 (web `ui` run and GPUI run on one tree) not run. Last full GPUI run was on
   `b85b507cbb`: 2,628 of 2,629, failure fixed in `67b761cdca`; later commits ran their own specs only.
5. P967 row: after the owner Mac check (A2). Packet D landed.
6. P968: go given (A1). Still open from its gate table (`P968.md` §2):
   - `P968-web-tests.md`: 74 `@web` rows not yet ported, 20 of them taken (`port (wire)`); B1's L7 spec is one;
   - packet A2, the GPUI look baseline: none committed; starts after C3 and C4;
   - pending list empty (B3), H4 (C4), P965 and P966 closed;
   - `parity.spec.ts`, `grid-copy.spec.ts`, `kira-testhost/src/legacy.rs` still read `examples/grid`;
   - rollback commit id written in the P968 Result before the first removal commit.
   Unit spec rows do not block. Two are marked "add a test": `autocomplete-tokenizers` header name,
   `slick-data-source` row positions.
7. P969 Part 2 (job shapes and committed look baseline) and P970 part (b) (docs, primitives, guards for the
   post-removal tree): after P968. P970 part (a) landed.
8. P970 `CLAUDE.md` Frontend text for the owner (`P970.md` 7): after P968.
9. P971 delta review, H6, after B2. The whole-app duplication review is committed (`review-duplication.md`).
10. P972, agent restrictions without SQL parsers: end of chapter. Plan committed (`P972-plan.md`), no code. Its
    own review and fixes follow.
11. Vendored `gpui-component` and `gpui-base`: drop when upstream releases cover the patches. Does not block the PR.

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

Done since the last read: large-diff memory (`P971-editor-memory.md`; declined step F only), P971 main items, check
holes R1 to R13, `review-mid-api.md` M1 to M3 and L1 to L8, `review-mid-data.md` F3, P966 review M1 to M6, L1, L2, L4,
L5.
