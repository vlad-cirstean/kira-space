# P962 main review round 3: findings

Scope: screens ported in `kira-review-window`, `kira-ade*`, `kira-git`, `kira-git-state`, and the
`kira-review`, `kira-ui`, `kira-shell` changes made for them.

- Base: `ad14734957`, tip of `review-P962-o-helper.md`, last P962 review that read this git code.
  kira-ade had no P962 review; its files are read whole.
- Tip: `762f22a762`. Later commits on kira-ade are not read.
- Excluded: duplication cleanup, P964, P965.
- Method: read against the Vue sources and Go services. Nothing built, run or seeded, so every
  finding comes from reading.
- Counts: 6 important, 38 minor.

Paths are under `apps/kira-space-gpui/crates/`.

## Coverage

The diff is over 15,000 added lines: kira-ade 13,607, kira-shell 7,940, kira-git 7,413,
kira-review-window 4,901, kira-ui 1,539, kira-review 781, kira-git-state 568. kira-ade and
kira-review-window came first.

Not covered:

- kira-shell: everything (`approvals`, `config_sync`, `settings`, `capture_window`, `operations`,
  `prompts`, `running_ops`, `window`, `tabs`). Most of it belongs to other slices.
- kira-ui: `list/virtual_list.rs`, `overlay/*`, `panel/*`, `picker/*`, `mark*`, `log`, `gallery`.
- kira-review: `diff_view.rs` (first part of the diff only), `file_view.rs` after about line 620.
- kira-ade: `plan/model.rs`, `plan/tip.rs`, `plan/status.rs`, `text.rs`; `activity/proof.rs`,
  `activity/steps.rs` and `activity/origin.rs` partly.
- Read but not compared with their Vue source: kira-ade `status.rs`, `activity/{audit,line}.rs`,
  `plan/{acts,card,day,drag,fold,pr_tip,said}.rs`.

## Important

### kira-app, kira-review-window

**I1. Files window discards unsaved edits without asking.** `kira-app/src/unsaved.rs:21`,
`kira-review-window/src/files/viewer.rs:104`. The viewer edits under the id
`ade-file:<branch>:<path>`. `dirty_in` counts only ids in the window's `TabsStore`, and this id is
never a tab there. Closing the window, quitting or restarting asks nothing, and the edits are lost.
The web counts the `fileEdit` store's dirty files. Fix: let a window register dirty ids that are not
tabs, and count them in `dirty_tabs` and `report`. Check what the save choice does with such an id.

**I2. "Go to file" into a new Files window can show no file.**
`kira-review-window/src/files/mod.rs:49-51`, `:79-86`, `:102`. `new` starts a Query on
`FILES_WINDOW_TARGET` and `drain` calls the same method. Go `internal/ade/fileswindow.go` `target`
hands the pending open out once. When the Query's call arrives first it takes the open, and `body`
never reads `open` from it. A later refetch can take one the same way. Fix: take `open` from the
Query's answer as well, once per answer, or read the target through one path only.

**I3. A folder clicked under the name filter opens as a file.**
`kira-review-window/src/files/pane.rs:256`, `:280`, `:371`. `is_dir` looks only in `listings`, the
folders already expanded. A folder that only the filter shows is not there, so `activate` calls
`open` on a directory: the open file is dropped, or the discard question appears for no reason. The
web checks `row.isDir`. Fix: take the kind from the drawn row.

### kira-ade

**I4. An archived task's links can be changed by keyboard.** `kira-ade/src/links.rs:370`, `:375`,
`:380`. `link_key` never checks `links.archived`, and `editable` checks only the origin. On a focused
link of an archived task, Delete or Backspace removes it for good without asking, F2 edits it, and
Ctrl+V adds links (`open_link_add` refuses, `file_line` still runs). The web allows none of it outside
edit mode, and Go `RemoveArtifact` and `AddLink` show no archived guard. Fix: refuse the three keys
while archived, and guard `file_line`, `commit_link` and `promote` too.

**I5. Taking over a second session cancels the first.** `kira-ade/src/sessions_menu.rs:48`, `:436`,
`:495`. `taking` holds one task. Taking over B while A is in flight replaces it, which drops A's task
and cancels its `TAKE_OVER` call. That call carries `stop_if_running: true`, so A's agent may already
be stopped while its terminal never opens and no error shows. The window is long: `when_prepared`
retries every 2 s. The web keeps a set of pending sessions. Fix: a map by session id, each run
removing only its own entry.

### kira-git

**I6. A comment on an uncommitted file opens the wrong diff.**
`kira-git/src/review_comments_pane.rs:195-198`. The row always calls `files.select`, the committed
file. The origin is at hand (`:223`). The user reads the committed diff of that path, or nothing opens
when the path has no committed change. The web opens the working file when the origin is `working`.
Fix: call `ReviewView::select_file` (`review_pane.rs:102`) with the comment's origin.

## Minor

### kira-review-window/src/files

- **M1.** `viewer.rs:89`. `close` runs only on a file switch. When the window closes, its entry stays
  in the shared `FileEdit` and `FileBuffers`. Fix: release it in `on_release`.
- **M2.** `pane.rs:190`, `:212`. Each filter change and folder read pushes a subscription that lives as
  long as the window. Fix: keep it beside its query.
- **M3.** `pane.rs:195-215`. The result list empties between two filter queries. The web keeps the
  previous one. Fix: draw the last answer until the next arrives.
- **M4.** `pane.rs:133`. Focus rereads folders that are collapsed, and does not reread the open
  read-only file. Fix: read expanded folders and the shown file.
- **M5.** `search.rs:197`, `:386`. `Rc::make_mut` can copy all matches per batch, and `results`
  rebuilds every row and key, up to 10,000, per render. Fix: append to a plain vector, build rows only
  when a batch lands.
- **M6.** The Files window has no pane notice for a remote host, and does not keep the markdown reading
  choice per branch. The web has both.

### kira-review-window/src/review

- **M7.** `mod.rs:79-92`. Every window activation asks the host again for change requests, sync,
  removed and uncommitted files. The web skips a change request read younger than 60 s. Fix: same age
  check.
- **M8.** `mod.rs:95`, `:130`. `read_board` clones the whole Board on every notify. Fix: borrow it.
- **M9.** `sync.rs:105`, `:129`. Fetch and update do not reload the change request state, so the header
  pill stays old. Fix: reload it when they succeed.
- **M10.** `header.rs:66`. The base label lacks the web's remote base tooltip.
- **M11.** `removed.rs:195`. `lines` builds every line of a removed entry, up to 64 KiB, per render
  with no height limit. The web caps it at `max-h-40`. Fix: cap and scroll.

### kira-ade

- **M12.** `plan/branches.rs:389`. The temporary-branch checkbox throws its error away. Fix: send it
  through the view's usual call helper with `error_text`.
- **M13.** `repos.rs:236`. Clicking the settings file already shown asks to discard unsaved text. Fix:
  return when `file == picked_file`.
- **M14.** `repos.rs:314`. The dialog title "Import repository…" is hard-coded English. Fix: a catalog
  message.
- **M15.** `links.rs:467-485`. All `AddLink` calls start at once, so order is not kept. A failure drops
  the calls after it, whose links may or may not be filed. Fix: start each after the previous answers.
- **M16.** `links.rs:601`. `promote` runs through `file_line`: it overwrites text typed in the add
  field, and its error shows only in the add popover. Fix: use `write_links`.
- **M17.** `links.rs:216-230`. Selecting another task replaces `Links` and cancels a write in flight
  with no word. Fix: keep the write outside the per-task state.
- **M18.** `links.rs:376`. `focus_after` stays set after a refused delete, so a later unrelated removal
  moves the focus. Fix: clear it on error.
- **M19.** `plan.rs:536`, `:593`, `:601`, `:669`, `:672`. `board`, `sessions`, `repos` and
  `change_requests` clone whole reads, called per card and per menu item. `PlanModel::build` runs per
  notify and again in several handlers. Fix: hand out `Rc` or borrows, and keep the model until its
  inputs change.
- **M20.** `activity.rs:279-310`. The audit trail and handovers are cloned each render. Fix: share by
  `Rc`.
- **M21.** `plan/flow.rs:373`. A partly failed archive prompt shows only a toast. The web also sets the
  task's action error, which stays. Fix: set it.

### kira-git and kira-git-state

- **M22.** `kira-git-state/src/review_comments.rs:118-119`. A successful `reload` leaves the old
  `load_error`, and the pane draws the error first. One failed read hides the comments until the branch
  changes. Fix: clear it on success.
- **M23.** `kira-git-state/src/review.rs:126`. Showing the Comments pane does not reload. The web
  reloads then and on `refreshReviewComments`, which nothing here handles. Comments written elsewhere
  stay unseen. Fix: reload on both.
- **M24.** `kira-git/src/review.rs:256`, `:363-364`. `resume` restores neither `filter` nor `diffMode`,
  and `save` writes `sinceReview` always. A kept filter is overwritten with an empty one and Full range
  is lost. Fix: restore both, save the real mode.
- **M25.** `kira-git/src/review.rs:639`. A failed comparison has no Retry. The web retries and keeps
  the base override. Fix: add the button.
- **M26.** `kira-git/src/review.rs:462`. The base picker lists branches only. The web also offers the
  suggested bases and says why the base was chosen.
- **M27.** `kira-git/src/review_commits.rs:173`, `:417`. Opening a file or all changes drops the
  error. The other panes announce it. Fix: announce it here too.
- **M28.** `kira-git/src/review_commits.rs:177`. `bodies` walks every loaded commit and allocates its
  sha per render. Fix: walk only the expanded commits.
- **M29.** `kira-review/src/changed.rs` `checks` and `under`. Per render, each folder row rebuilds the
  whole unfolded tree to find its files, and each row is labelled though few are drawn. Cost grows with
  folders times files. Fix: compute the states once per `rebuild` or `set_reviewed`.
- **M30.** `kira-git/src/review_files_pane.rs:91`. `files_body` clones every file and state per render.
  Fix: do it when the stores change.
- **M31.** `kira-git/src/refs_popover.rs:233-256`. All four lists are cloned and sorted per render.
  Fix: sort when refs or the filter change.
- **M32.** `kira-git/src/refs_popover.rs:328`. The menu key opens the menu at the pointer, not at the
  row. Fix: use the row's bounds.
- **M33.** `kira-git/src/repo_list.rs:277`. `is_open` does not count open worktrees, though its comment
  says so. A repository open only through a worktree has no Close and a dim icon. Fix: check
  `worktree_parent_id` as well.
- **M34.** `kira-git/src/repo_list.rs:942`. A refused worktree rename is dropped after the prompt
  closed. Fix: show the error.

### Duplication

- **M35.** `kira-ade/src/plan/flow.rs:29`, `:570` repeats the retry delay and the `E_PREPARING:` test of
  `kira-core/src/view/agent_start.rs:30-43`. `primitives.md` names that owner. Fix: export the test and
  the delay from core.
- **M36.** `kira-ade/src/workflows.rs:84` `PlaybookPane` and `kira-ade/src/agents.rs:146` `FilePane`
  build the same guarded editor over `GuardedDraft`: editor sync, keep or overwrite, conflict alert,
  save key. Fix: one pane, with a `primitives.md` row.
- **M37.** The seven-character sha is cut by hand in about 15 places, with three helpers:
  `kira-core/src/tabs/kinds.rs:134`, `kira-git-state/src/store.rs:211`,
  `kira-review-window/src/review/submit.rs:80`. Fix: one public helper in kira-core.
- **M38.** Smaller pairs. `repo_label`: `kira-review-window/src/queries.rs:75` and
  `kira-ade/src/plan/model.rs:212`. Remote names from refs: `kira-git/src/ref_menu.rs:254` and
  `kira-git/src/toolbar.rs:67`. Local name of a remote branch: `kira-git/src/refs_popover.rs:123` and
  `ref_menu_at` in `kira-git/src/view.rs`. Fix: one owner each.

## Dimensions

- Architecture and maintainability: only what M17, M36 and M37 name.
- Security: nothing real found.
- Correctness: I1 to I6 and the minors above.
- Performance: M5, M7, M8, M11, M19, M20, M28 to M31. None measured.
- Duplication: M35 to M38, found with `codegraph_explore`, `primitives.md` and `families.ts`.

## Specs

Assertions changed since the base in `tests/ui` and the ade and git visual specs: no real weakening
found. Class checks became `aria-*`, `data-*` or layout checks. One narrow loss:
`ade-v2-task-files.spec.ts` no longer checks `mask-image`, but still checks that icon names differ.
`gpui-pending.json` still lists several ADE specs (notes, links, repos), so those screens have no GPUI
spec yet.

## Fixer split

- Fixer A, `kira-app`, `kira-review-window`, `kira-ade`: I1 to I5, M1 to M21, M35, M36.
- Fixer B, `kira-git`, `kira-git-state`, `kira-review`, `kira-core`: I6, M22 to M34, M37, M38.
- M37 and M38 touch files of both. Land them last.
