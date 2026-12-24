# P962 review: packet C1 (connection dialogs, paste, import, filters, tree)

Branch `stream/p962-c`, tip `e678ff33`, base `00530bdb`. Commits `844e5de8`, `8b5128ec`, `60e02003`, `237b502b`, `18639615`, `b685c75a`,
`b3318b78`, `e7d2174e`, `bbd19a10`, `394a2b02`. All findings state: open.
Files without a crate are `apps/kira-space-gpui/crates/kira-connect/src/`. Other crates are under `apps/kira-space-gpui/crates/`. Web paths are
under `apps/kira-space/frontend/src/studio/` unless they start with `packages/`.

Counts: critical 0, important 5, minor 11.

Method: every C1 file read in full against its web twin. Key input layout read in the `gpui-base` 1.1.0 and vendored `gpui-component` sources.
Reuse: `primitives.md`, `families.ts`, `codegraph_explore`. Clone blocks measured with the `lint:dup` settings on exported trees of base and tip.
No Rust compiled, no test run: every failure below comes from reading.

The branch moved during the review. `02ad05f8` (after the tip) was only measured for clones, not reviewed.

## Asked judgments

- **`kira_ui::mark::painted(&value)` (`paste_panel.rs:209`): "secrets stay Secret" holds.**
  - Without feature `record` it does nothing. Only `kira-testhost/Cargo.toml:16` turns `record` on.
  - With it, the text goes to a thread-local set in the test process. The set answers "is this string known"; it is never listed, logged or
    put in the element tree. The mark's value is the bullets.
  - The test host already logs every shaped string, and the input shapes the plain text under the cover. The call exposes nothing new. Without
    it, the "unrecorded text" probe would print the pasted text in a failure message.
  - Cost: the set keeps those lines until `reset()`. If the same line leaks elsewhere in that test, the probe does not report it. The spec must
    assert on the row marks for that, not on the probe.
  - Condition: the shipped binary must not be built in one cargo call with `kira-testhost` (`--workspace` joins features). Else pasted text stays
    in memory for the life of the process. Build with `-p`.
- **Editor sync (`file_dialog.rs:152,203-212,966-978`): correct.** The editor is written only when the draft differs from the last text both sides
  agreed on, so a render between a keystroke and its `Changed` event no longer restores old text. `Editor::set_text` skips equal text and does
  not report its own change: no loop, no false dirty. One edge stays, same as web: an `apply` answer that lands after typing in the YAML tab
  replaces the typed text.

## Important

- **C1-1** `paste_panel.rs:130,171`. Failed Apply forgets the chosen candidate. `submit` takes the password out, then `parse_now` clears `picks`.
  Paste a block with two passwords, choose the second, press Apply, server refuses. The panel is back on the first password; Apply again sends the
  wrong one. Web keeps `picks` (`project/credentialPaste/CredentialPastePanel.vue`, `retain`). Fix: re-read in `submit` without clearing `picks`.
- **C1-2** `paste_panel.rs:228,241`. The input inside the 112 px box is one line high. `Textarea` gets no height, plain mode has `rows: 1`
  (`gpui-base` `input/base/mode.rs`), and the box is not a flex parent. Paste five lines, press the eye: one line shows, the rest needs scrolling
  inside that line. Web shows the block. Specs miss it: the mark reports the whole value. The hidden state is safe, because the cover fills the
  box and the input is shorter. Fix: `.h(relative(1.))`.
- **C1-3** `file_form.rs:189-190,234-238`. YAML tab never says the draft is broken. `unclaimed` is dropped on that tab, and `file_problem` is the
  saved file's. Type `port: [`: no line marker, no message, Save stays enabled (`file_dialog.rs:539`). Web passes `draft.problem` to the editor
  (`packages/workbench/src/config/ConfigFileDialog.vue:180`). Fix: `Editor::set_diagnostics`, as `kira-shell/src/settings/llm.rs` does.
- **C1-4** `filters_dialog.rs:392-404,495-497`, `filter_tree.rs:104,117,176`. Each render rebuilds kinds, rows, targets and preview over every cached
  node, clones each path twice, and `state` walks the whole subtree again per row. `own_hidden` is a linear `Vec::contains`. Web memoises all four
  and uses sets. 20,000 cached nodes with 5,000 hidden paths: about 10^8 string compares per frame, on each scroll step and keystroke. Fix: hash
  sets for the hidden values, and keep the derived rows until tree, draft, query or expansion changes.
- **C1-5** duplication, `lint:dup` `rs.prod` 108 against 62 before C1 (baseline 30). See "Clone blocks and seams". Blocks merge.

## Minor

- **C1-6** `file_secrets.rs:122-134,182-203`. A typed secret can be lost. Typing does not bump `asked`. Press the eye on a saved password, type a
  new one before the answer: `show_secret` writes the saved value over it and marks it `revealed`, so Save never sends the new one. Web shows
  the typed text first (`packages/workbench/src/components/SecretInput.vue`, `shown`). Fix: in the answer, stop when `typed(cx)` is some.
- **C1-7** `dialogs.rs:218-234`. Dialogs draw in fixed order, not layer order. With "Update credentials" or "Filters" open, choose Import DataGrip
  in the native menu: the import is the top layer but is not drawn, and Escape does nothing in the dialog the user sees. Fix: draw the top layer.
- **C1-8** `file_form.rs:148-153`. Mod+Enter saves only while a text input in the body holds the focus: it hangs on the input's `Enter` action.
  Tab to a switch, a colour or the footer, press Mod+Enter: nothing. The Save button advertises the chord. Web listens on the whole dialog. Web
  also saves on the editor's own save chord (`@save`); no counterpart here.
- **C1-9** `file_dialog.rs:823-826`. Row threshold `1.5` parses as `i64`, fails, and drops the key. The field still shows `1.5`, no error; the
  saved file uses the app default. Web gives `1` and shows the range error. Fix: take the integer prefix, or keep the number and let
  `threshold` (`file_form.rs:862`) report it.
- **C1-10** `filters_dialog.rs:264-283,336-365`. Click on a kind's or object's name does nothing, only the box toggles. Web wraps the row in a
  label over its whole area. `filters_dialog.rs:465` uses `form_input`; web has a `SearchField` with a clear button.
- **C1-11** `datagrip.rs:211-248,438-443,579-583`. State of an earlier import survives a new pick.
  - A failed pick or scan keeps the old preview; web clears it. The error then sits above rows of another project, and Import still runs them.
  - With the report shown, import again from the menu and fail: `render` returns the report, the error is never visible.
  - Close while an import runs, then scan another project: `confirm.reset()` does not stop the run, so the old report replaces the new preview.

  Fix: clear `preview` and `report` on failure, `confirm.abort()` in `close`.
- **C1-12** `datagrip.rs:433,501`. "Secrets unavailable" is `Info`, web `warn`. A report with a failed row is `Error`, web `warn`.
  `AlertVariant::Warn` exists.
- **C1-13** `row.rs:325-329`, `panel.rs:164`. Drag near the edge of the list does not scroll it, so a connection cannot move past the visible
  rows. The drop line also stays when the pointer leaves the rows, although a release there moves nothing. Web does both
  (`packages/workbench/src/behaviour/treePointerDrag.ts`). Same gap as D1-10. `kira-ade/src/plan/drag.rs:140` `auto_scroll` is the code to share.
- **C1-14** `panel.rs:556`. `moved` copies `kira_core::behaviour::reorder::move_block_beside(ids, &[dragged], target, after)`, which is in the tree
  and has a `primitives.md` row. Call it and compare with `ids`.
- **C1-15** `row.rs:357`. Hidden text in a zero-width box. `primitives.md` says `kira_ui::sr_only`, never a zero-sized box: zero width wraps one
  letter per line, and here it can only grow the row's content height. The `hidden-text` guard matches `size_0()` only; ask O to add `w_0()`.
- **C1-16** `filter_tree.rs:97,123`. Local `to_lowercase().contains`. `primitives.md` names `kira_core::behaviour::query::Needle` for this.

## Clone blocks and seams (C1-5)

C1 added four blocks (58 lines) and removed one (12 lines). The other 50 lines are in `kira-ade` and `kira-ui`, not C.

| Block at tip | What | Where to fix |
|---|---|---|
| `credentials_dialog.rs:8-14`, `new_dialog.rs:11-17` | imports | inside `kira-connect` |
| `datagrip.rs:23-28`, `filters_dialog.rs:21-26` | imports | inside `kira-connect` |
| `file_form.rs:131-137`, `filters_dialog.rs:523-529` | dialog close and discard wiring | inside `kira-connect`: one frame helper in `dialogs.rs` |
| `filter_tree.rs:52-60`, `kira-studio/src/tree/rows.rs:79-87` | leaf rule of a tree row | shared seam, owner A |

- Leaf rule: `pub fn is_leaf(node: &TreeNode, key_browser: bool) -> bool` in `kira-studio/src/tree/rows.rs`. Both callers use it. Already
  requested. Do not reword the copy to please the tool: the two rules must stay equal, or the dialog shows children the tree does not.
- `02ad05f8` measures 68. The first three blocks are gone, the leaf rule is left. With `is_leaf` C adds 0, and `rs.prod` is 50.

Two repeats the tool does not see yet, because the second user is not written:

- `config_form.rs` belongs in `kira-core` (requested, open). D2 and F3 need it.
- `file_dialog.rs` and `file_form.rs` hold the port of `ConfigFileDialog.vue` and `useConfigFormDraft.ts`: base text, decode and apply calls, problem
  routing, tabs with error badges, conflict bar, editor sync. Web shares them with the environment and run files. Not in the requests file. Ask
  O for the same split in `kira-core`, or D2 and F3 each copy it, C1-3 and C1-8 included.

## Not findings

- MCP and Privacy sections are missing in the file dialog: slice C2.
- Sticky rows, count, saved filters, "set as default", S3 upload: already requested.
- A saved filter reaches the tree only through the backend push. Works; the seam is requested.
- Checked and correct: hash guard and Overwrite, secrets sent only after the file write, a revealed value never counts as typed, five-minute re-mask,
  reveal confirm, pasted password sent once and not cached, `config_form.rs` leaves against web, Escape during a drag, DataGrip reason codes.
