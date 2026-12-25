# Review round 2 findings

Base `762f22a762` (tip the last main round read; its findings are `e747c3596d`). Tip `480e1c1707`.
Diff: 971 files, +207,750/-16,561. About 186,000 added lines are the vendored `gpui-base`. Crates alone:
+16,196/-3,369. Over the 15,000 limit, so read by risk. Nothing built, linted or tested.

Paths below are under `apps/kira-space-gpui/crates/` unless they start with another root dir.

Counts: 2 important, 12 minor.

## Important

### I1. Reload of an uncommitted diff drops the comment being typed (correctness)

`kira-review/src/diff_view.rs:171-249` (`load`, `show`). Triggers: window activation and
`Repaint::Mark` with `MarkScope::Working` (`:125-155`).

`show` builds a new `DiffView` and a new `ReviewLayer` whenever the text changed. The open `Thread` goes
with the old layer: draft, caret and its running task. Find state and scroll go too.

- An agent writes the file while the user types a comment. User switches window and back. Draft is gone.
- User sends a comment, Go refuses with `E_CONFLICT` because the file moved.
  `kira-review/src/review/working.rs:152-181` (`add`) then repaints, the pane reloads, and the composer is
  destroyed before its error shows. Text lost, no message.

Web rewrites the models in place and keeps the thread with its error
(`apps/kira-space/frontend/src/views/repo/reviewDecorations.ts`, `reviewSource.ts` `reloadOnConflict`).

Fix: keep the layer and its open thread across a text change (swap the text under them), or hold the
reload while a draft is open.

### I2. Writes from the Review pane never reach open diffs (correctness)

Web `afterReviewWrite` (`apps/kira-space/frontend/src/repo/git/reviewRepaint.ts:60`) runs after every
mark and every comment write. In GPUI only `mark_lines` (`kira-git-state/src/review_files.rs:81-96`) and the
free functions of `review_comments.rs` (`:53`) emit. These do not:

- `ReviewFiles::apply_marked` / `send_next` (`kira-git-state/src/review_files.rs:437`, `:462`), the pane's
  checkboxes and mark-all.
- `ReviewComments::remove` (`kira-git-state/src/review_comments.rs:255`) and `clear` (`:294`).

Scenarios:

- Diff open, user ticks its file reviewed in the pane. Hunk marks and rail stay unreviewed. The next hunk
  click toggles from stale state.
- User deletes or clears comments in the pane. They stay in the open diff of the main window; editing or
  deleting one there errors. `kira-review-window/src/review/send_bar.rs` covers only an ADE review window.

Fix: emit `Repaint::Mark` / `Repaint::Comments` in all three places.

## Minor

- M1. `kira-review/src/diff_view.rs:171`, `parts.rs:20` (`when_read` detaches). Two overlapping `load`s
  (activation plus repaint) can answer out of order; older text replaces newer. Number the reads as
  `ReviewLayer` does with `diff_turn`.
- M2. `kira-review/src/review/layer.rs:132-165`. A repaint before the first read answers calls
  `reload_diff(false)`, which cancels `reload_diff(true)`. Comments never load and `ready` stays false. Web
  has the same gap. Carry `then_comments` over.
- M3. `kira-review/src/review/layer.rs:142-145`. A good diff read clears `Notice::Failed` set by a failed
  comments read. Retry banner goes, comments stay missing.
- M4. `kira-review/src/review/thread.rs:207-235`. After "posted to change request" shows, mode is still
  `Compose` with kind `HOST` and the body filled. Cmd/Ctrl+Enter on the card posts the comment twice. Web has
  the same gap. Return when `posted` is set.
- M5. `kira-review/src/review/site.rs:20-29`. `Reviews` never drops the entry of a closed window. Clear it
  where `kira-review-window/src/review/mod.rs:92` clears the route.
- M6. `kira-core/src/tabs/repo.rs:189-196`. `reveals` takes an entry for every tab kind, but only
  `kira-git/src/file_tab.rs` takes it out. Entries of other kinds, and of tabs closed first, stay.
- M7. `kira-editor/src/view.rs:918` (performance). `line_column` scans the text up to the caret on each
  render, release builds included. Only specs read `kira-cursor`. Gate it on `mark::RECORDING`
  (`kira-ui/src/mark.rs:27`).
- M8. Duplication: `kira-ops/src/docker/common.rs:43-58`. `line_height` equals
  `kira_core::view::tree_panel::row_height` (`tree_panel.rs:90`), and `row_height` repeats the same setting
  lookup. Found with `codegraph_explore`. Drop `line_height`; expose the density lookup next to
  `tree_panel::row_height`. No `families.ts` family covers it.
- M9. Duplication: `kira-git-state/src/review_comments.rs` `ReviewComments::{reload,remove}` and
  `review_files.rs` `send_next` repeat the request code of the free `list`, `remove` and `mark_lines` in the
  same files. Calling those also fixes most of I2.
- M10. Duplication: font name typed as `"JetBrains Mono"` in new code (`kira-ade/src/port.rs:990`,
  `kira-shell/src/approvals/script.rs`) beside `DATA_FONT`
  (`kira-ui/src/controls/tone.rs:55`). No row in `primitives.md`, no family in `families.ts`.
- M11. Doc comments left on the wrong item by inserted code: `kira-git/src/review.rs:314`,
  `kira-review-window/src/review/submit.rs:79`, `kira-review-window/src/review/working.rs:120`,
  `kira-query/src/query.rs:77`, `kira-ui/src/forms/field_table.rs:160`, `kira-data/src/paged.rs:299`,
  `kira-connect/src/panel.rs:457`. The first line belongs to the next or previous item.
- M12. Records that do not match their own rule. `apps/kira-space-gpui/specs/look/accepted.ts` says each new
  row states the GPUI value or a bound, but the rows for `editor-list`, `menu-item-(open|remove)-shortcut`,
  `run-start`, `docker-row-(name|image)`, `diagram-(bar|slice)` and the second `proof-markdown` row have
  neither, so any later drift of those props passes. `vendor/gpui-component/KIRA-PATCH.md` leaves out
  `Diff::line_edge`.

## No finding

- Security: approvals, port and import dialogs, backend launch, purge and close flush, CLI credentials.
- Test assertions: no weakened one found in the `tests/ui` diff. Class checks became attribute or computed
  style checks. The overlay checks of `ade-v2-review-since.spec.ts` moved to `support/reviewOverlays`.
- Baselines: `gpui-pending.json` only shrank (new `base` value). Every new `spec-lock/*.json` row carries a
  reason; `@desktop` allowance rose by 1, for the restart spec. No dedup or lint baseline raised.
- `specLock.ts` `@desktop` counting, CI cache keys, bench judge, `phase-check.sh`.
- Vendored `gpui-base` matches the published 1.1.0 but for `src/input/base/element.rs`, as its
  `KIRA-PATCH.md` says.
- `primitives.md` has rows for the new seams (wrap, scroll thumbs, corner, confirm, draft editor, review
  layer, desktop start, bench); `short-sha` has its family.
- Duplication elsewhere in the crate diffs.

## Not covered

- `kira-testhost`, `kira-bench`, `apps/kira-space-gpui/harness`: not read, only named here.
- `apps/kira-space-gpui/specs/look` compare code and mocks, `packages/workbench/src/testing`
  (`lookTree.ts` and others): stat only, except `accepted.ts`.
- `apps/kira-space/tests/ui`: removed assertions scanned in all files, 13 spec files read as diffs.
- Web changes that only drop unused exports: not read line by line. `bench/limits.json` values: not judged.
