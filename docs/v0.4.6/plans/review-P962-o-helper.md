# Review P962 stream O, second packet

Base `b71d4fe55` (tip of `review-P962-o1.md`). Tip `7d97bbe51c169634a0624cc24cea7723d6405cae`.
Line numbers are at the tip. Source read only: nothing built, linted or run.
Commits: 218515fce df8f23522 9fa60a654 20f54b77e 65646b260 bfac83007 bba93ff8a 8d2c1ac8e 8134d36f8
b70e8398c d4e336275 6d9d3bfa7 095d5372b b179161c5 c9c909017 084955c65 ba322846b a4a5c1bd8 ad1473495.
Paths are under `apps/kira-space-gpui/crates/`. Items open in `requests-P962.md` are left out.

Counts: 1 critical, 6 important, 14 minor.

## Critical

- **O-1** `kira-review/src/file_view.rs:500-527` (`enter`). Sets `saved` to the fresh disk text and begins the session
  with the fresh hash, but never puts that text in the editor. Web: `if (m.getValue() !== fresh.text) m.setValue(fresh.text)`.
  Failure: file changes on disk after the tab opened; Edit, type one character, Save. Old text plus the edit
  overwrites the newer content, the hash matches, no conflict shows. Silent data loss. O-2 makes it common.

## Important

- **O-2** `kira-review/src/file_view.rs:148-152`, `:309`. Text loads once, at build; focus rechecks the disk only while
  editing. The frame keeps a view as long as its tab, so a file read in read mode stays at its first read until
  the tab closes. Web re-reads on each tab switch. Blame is asked again on repository change, so it then names
  commits for lines of another text. A file shown as missing (`gone`, `:569`) never comes back either.
- **O-3** `kira-review/src/diff_view.rs:80-99`. A failed reread sets `State::Error` but keeps `shown`. The next good read
  of the same diff returns early at `:97`. One failed focus reread of an uncommitted diff leaves "open diff
  failed" until the file changes. Overlapping reads have no order guard: an older answer can land last.
- **O-4** `kira-review/src/file_view.rs:302`, `:356-358`. Reveal on load focuses the editor. The caret line is persisted as
  `revealLine` (`kira-git/src/file_tab.rs:133-135`), so a restored file tab takes the focus. Web's mount reveal does not.
- **O-5** `kira-git/src/file_tab.rs:147-152`. Reveal passes `line` only; `column` and `end_column` are dropped. A search
  hit or terminal link lands at the line start with nothing selected. Web selects the range.
- **O-6** `kira-review/src/file_view.rs:199-203`. Blame runs only with `inline_blame` on, and `kira_core::work::blame::BlameStatus`
  has no user. The status bar never shows blame. Web shows it there even with inline blame off. Web's hover
  card (subject, author, date) is missing too.
- **O-7** `kira-review/src/file_view.rs:397`, `:404-406`. Each change and each caret move calls `editor.text(cx)`, which copies the
  whole rope (`gpui-base` `value()` is `text.to_string()`), then compares it or counts newlines from the start.
  Files go to 8 MiB: every arrow key copies up to 8 MiB on the UI thread. Not measured.

## Minor

- **O-8** `file_view.rs:751`. Reading view of an always-editable (local) Markdown file shows `saved`, not the unsaved buffer.
  Web uses the live text.
- **O-9** `file_view.rs:562-567`, `:710-722`. `follow_discard` ends the session. In `Mode::Always` the editor stays writable, so
  later typing is never dirty and never saved. A failed read keeps the draft dirty; web ends it. Latent:
  `discard_drafts` has no caller at the tip. Fix before one lands.
- **O-10** `file_view.rs:691`. `check_disk` guards on `busy`, not `saving`; web's `busy` includes saving. A focus read taken
  before a write and answered after it can sync the old text over the saved buffer.
- **O-11** `file_view.rs:602-611`. When the probe after a save conflict fails, only its error shows, with no conflict strip.
  Web sets `changed`.
- **O-12** `file_view.rs:153`, `:418-423`. Each keystroke notifies the shared `FileEdit`; every kept `FileView` observes it and
  notifies itself, whether or not `dirty` changed.
- **O-13** `kira-git/src/file_tab.rs:73-95`. Repository record is looked up once, at build. A revision tab without it returns
  `None`, where web says the repository is not open; a worktree tab without it has no blame for its life.
  Whether startup can hit this order is not verified.
- **O-14** `kira-review/src/multi_diff.rs:120`. `relative(0.6)` sits in an auto-height section, so it likely resolves to the 240 px
  minimum, against web's 60vh. By reading only.
- **O-15** `kira-review/src/multi_diff.rs:135`. Every section header is built per draw, unvirtualised: slow for a commit of
  thousands of files.
- **O-16** `kira-core/src/restore/dialog.rs:350-370`. Ungrouped rows still get a blank heading and a `restore-group` mark; web
  omits both.
- **O-17** `kira-core/src/restore/dialog.rs:408-412`, `:206-219`. Unavailable toggle has no chevron or expanded state; select all
  and none have no icons. `Choice` (`restore.rs`) has no counterpart of web's `unsupportedReason`.
- **O-18** `kira-data/src/grid/cell.rs:95-99`. A Revert for a page no longer loaded shows the "edit not staged" error, though
  the user asked to drop the edit.
- **O-19** `kira-data/src/celleditor.rs:473-483`. A format error at the end of the document (cut JSON) gives an empty range at
  `len..len`, so no mark can show. Web's behaviour here not compared.
- **O-20** Duplication: `kira-git/src/repo_list.rs:131`, `kira-review/src/model.rs:44`, `kira-studio/src/mask/review.rs:87` and
  `kira-api/src/panel.rs:266` still trim and lower-case a filter by hand beside `kira_core::behaviour::query::Needle`.
  `families.ts` has no guard for it. `kira-studio` may be unable to use the core seam; not checked.
- **O-21** `docs/architecture/primitives.md:127`, `:132`. Two rows for the same restore seam. Merge them.

## By dimension

1. Architecture, maintainability, security: O-9, O-12, O-21. No security finding.
2. Correctness and parity: O-1 to O-6, O-8 to O-11, O-13, O-14, O-16 to O-19.
3. Performance: O-7, O-12, O-15.
4. Duplication: O-20, O-21. `codegraph_explore` (FileView, FileIo, RestoreDialog, EditorLanguage, Needle, FileEdit)
   found no second file view, restore dialog or path-to-language map. Dirty state is held in both `FileEdit` and
   `FileBuffers`; one setter writes both, so not filed.

No finding in b179161c5, c9c909017, 65646b260, 8d2c1ac8e, 8134d36f8, df8f23522, 084955c65, a4a5c1bd8
within what was read.

## Not read

Review stopped early on request.
- 218515fce: `suggest.rs`, `input.rs`, `tooltip.rs`, `frames.rs` changes; `field_table.rs` read to line 520 only.
- bba93ff8a and bfac83007: only `tree_panel.rs`, `tree/row.rs`, `sticky.rs`, `virtual_list.rs`, `panel_search.rs`,
  `confirm.rs`, `context_menu.rs`. Other files of those commits unread.
- Non-Rust changes of all commits (specs, `packages/workbench/src/testing/ui/codeEditor.ts`), except the doc rows cited.
- AB-1 to AB-22 fixes were read as diffs, not ticked off one by one against `review-P962-ab1.md`.
