# P962 review, task files and port: slice plan

Covers slices G1, G2 and G3 of `P962.md`, diff-tab review threads (left over from lane B) and the ADE review and Files windows, which no
GPUI slice draws. Base: `chapter/v0.4.6` at e4d9bbb7e. `P962.md` rules on tiers, packets and landing apply.

Short paths: RS `apps/kira-space-gpui/crates`, VD `apps/kira-space-gpui/vendor/gpui-component/src/diff`, FE
`apps/kira-space/frontend/src`, RV `FE/ade/v2/review`, FI `FE/ade/v2/files`, GU `packages/git-ui/src/components/review`, UI
`apps/kira-space/tests/ui`.

## 1. State of the tree

| Area | Fact |
|---|---|
| Windows | `RS/kira-core/src/windows.rs:103-130` resolves `AdeReview` and `TaskFiles`, then drops the target. No `Slice::window_content` answers either role. |
| `kira-ade-task` | Empty slice, registered in `kira-app`. Manifest already links `kira-ade-state`, `-review`, `-editor`, `-git-state`, `-terminal`, `-markdown`. No manifest edit needed. |
| Test host | Opens the app under `ade-review-window` and `ade-files-window` (`RS/kira-testhost/src/views/mod.rs:47-56`). |
| Diff | `RS/kira-editor/src/diff.rs` (409 lines): split only, no inline mode, change step, annotations or line marks. |
| Library diff | `VD/mod.rs` and `state.rs` already have annotations, gutter markers, add-annotation button, decorations, unified mode, change step. |
| Review pane | `RS/kira-git/src/review.rs`, `review_files_pane.rs`, `review_comments_pane.rs`, `review_commits.rs` (1,733 lines). No locked target, no uncommitted section. |
| Review state | `RS/kira-git-state`: `Review`, `ReviewFiles`, `ReviewComments` (list, remove, clear; no add, edit, state), `review_ranges.rs` (ported, unused). |
| Navigation | `RS/kira-core/src/work/review_nav.rs` ported, no caller. |
| Entry | `RS/kira-ade/src/plan/rowact.rs:36` opens the review window without an agent. `ask_force_push` exists in the same crate. |
| Artifacts | Web `ade/v2/artifacts/` is two helpers. The list is `FE/ade/v2/links/*` on the panel's Main tab, partly ported as `RS/kira-ade/src/links.rs`. |

Consequence of the last row: `ade-v2-artifacts*` and `ade-v2-details-files` (notes chain, links) are task panel work. They go to the
`kira-ade` writer (section 7), not to the files window.

Every `ade-v2-review*` case opens the ADE review window, thread cases included. So the window lands before the diff layer.

## 2. Reuse search

Read: `docs/architecture/primitives.md`, `scripts/dedup/families.ts`, `codegraph_explore` on each need and owner named here.

| Need | Hit | Decision |
|---|---|---|
| Window body per role | `Slice::window_content` (`kira-core/src/slices.rs:222`); `kira-data/src/proof/mod.rs`; `kira-shell/src/lib.rs:103` | Use it. No new hook. |
| Review workspace in a window | `WorkspaceStore::open_review_workspace` (`kira-core/src/workspace.rs:205`), no caller | Use it. |
| Left pane of review window | `kira-git` `ReviewView`; web mounts the same git view, locked (`RV/AdeReviewFiles.vue:172-203`) | Extend `ReviewView` with a lock and an uncommitted section. Hand it over through a slot. |
| Slice to slice view | `RepoFileSlot` (`kira-core/src/ade_pages.rs:33-44`): view built by the slice that owns it | Same pattern: `ReviewPaneSlot`. Moving 1,700 lines to a widget crate is not needed. |
| Diff tabs in the window | `Slices::tab_view` asks every slice; `kira-git/src/diff_tab.rs` answers in any window | Use as is. |
| Tab strip | `TabStripView` (`kira-core/src/view/tabs.rs`) | Add one option: rail colour for the whole strip. |
| Threads on a diff | Library `DiffAnnotation`, `.render_annotation`, `.on_add_annotation`, `.gutter_markers`, `.decorations` | Extend `kira_editor::DiffView`. No second renderer. Family `diff`. |
| Inline mode, change step | `DiffState::{set_mode, next_change, previous_change, top_visible_line}` | Expose on `DiffView`. |
| Line ranges, coverage | `kira-git-state/src/review_ranges.rs` | Use. |
| Review step across files | `ReviewNavigation` (`kira-core/src/work/review_nav.rs`) | Register from `ReviewView`; read from `DiffPane`. |
| Repaint fan-out | Web `FE/repo/git/reviewRepaint.ts` (83). `kira-query` hub carries backend events only. Family `event-bus` | gpui global entity with `EventEmitter`, in `kira-git-state`. No hand-made bus. |
| Diff reads | `DiffIo`, `RevisionDiffIo`, `WorkingDiffIo` (`kira-review/src/diff_io.rs`) | Use. |
| Task file read, write | `FileIo` (`kira-review/src/file_io.rs`), `FileView` (`file_view.rs`) with edit, conflict and reading modes | Add `TaskFileIo`. No second viewer. |
| Task file blame | `BlameSource` (`kira-review/src/blame.rs`) | Add `TaskBlame` on `ADE_TASK_SERVICE_TASK_FILE_BLAME`. |
| Tree rows | `tree::file_rows`, `virtual_list(..).sticky(..)`, `kira_ui::icon::file_icon`; keyboard list row in `primitives.md`. Families `tree`, `virtualization` | Use. Only the lazy listing model is new. |
| Pane resize | `kira_ui::panel::split_panes` with `divider_testid`, `kira-core/src/persisted.rs` | Use. |
| Stamp poll | `kira-query` refetch interval, family `polling` | Use. No timer loop. |
| Server state | `kira-query` queries, `kira-ade-state` board and sessions queries | Use. |
| Dialogs, menus, confirm | `kira-core/src/view/dialog_host.rs`, `layers.rs`, `dialogs/context_menu.rs`. Family `dialog` | Use. Register a layer. |
| Drafts of a comment | `behaviour/action.rs` `AsyncAction`; web keeps composer text in the thread | Use. `GuardedDraft` is for hash-guarded files only. |
| Agent terminal move | `TerminalStore::{prepare_move, release_move, adopt, detach}` (`kira-core/src/terminals/store.rs:350-414`), window flush barrier | Use. |
| Host head pill, forge calls | `kira-git-state/src/change_requests.rs` | Extend. |
| Task window title bar | None in GPUI. Proof, review and files windows need it; web `FE/ade/v2/window/TaskWindowTitleBar.vue` (61) | New shared seam in `kira-core/src/view`, `primitives.md` row. No text pattern marks a copy, so no `families.ts` entry. |

Three small vendor hooks are needed, since the library cannot be reached from outside for them. Each gets a line in
`KIRA-PATCH.md`:

1. `DiffState::reveal_line(path, position)`: unfolds one line. `expand_fold` is `pub(crate)` and works on a range the app cannot compute.
2. `Diff::line_number(render)`: app content or tint in place of one line number, with click (`render_gutter`, `VD/mod.rs:1716`).
3. `Diff::row_above(position, render)`: a row before a line, for hunk marks. An annotation sits below its line only, and specs want the
   mark above deleted lines. Also a flag for annotations without own padding and border (`annotation_elements`, `VD/mod.rs:2412`).

## 3. Order and disjointness

"Busy crates" are `kira-ade` and `kira-ade-task`, where a writer works now.

| Slice | Content | Crates written | Disjoint from the busy writer | After |
|---|---|---|---|---|
| R1 | Review pane slot, locked target | `kira-core`, `kira-git` | yes | none |
| D1 | Diff layer: inline, step, marks API | `kira-editor`, `vendor`, `kira-review`, `kira-git` (`diff_tab.rs`) | yes | none; specs after R2 |
| R2 | Review window frame and header | `kira-core`, `kira-ade-state`, `kira-ade-task/src/review` | only `kira-ade-task/src/lib.rs` and `kira-ade-state/src/lib.rs` (one `mod` line each) | R1 |
| D2 | Threads on committed diffs | `kira-review`, `kira-git-state`, `kira-git` | yes | D1, R2 for specs |
| D3 | Marks and coverage on committed diffs | same as D2 | yes | D2 |
| R3 | Uncommitted list, stamp, step | `kira-git`, `kira-ade-task/src/review` | new files only | R2 |
| D4 | Uncommitted diffs: marks, comments, deleted | `kira-review`, `kira-git` (`diff_tab.rs`) | yes | D3, R3 |
| R4 | Send bar, copy | `kira-ade-task/src/review` | new files only | R2 |
| R5 | Sync strip, removed section, Files button, go to file | `kira-ade-task/src/review`, `kira-git-state` | new files only | R2 |
| R6 | Change request: head pill, review dialog, line comment | `kira-ade-task/src/review`, `kira-git-state`, `kira-review` | new files only | R2; line comment after D2 |
| R7 | Agent pane and hand-off, receiving side | `kira-ade-task/src/review`, `kira-core` | new files only | R2 |
| R8 | Review code entry points, hand-off sending side | `kira-ade` | **no** | R7 |
| F1 | Files window, tree, launchers | `kira-ade-task/src/files`, `kira-ade-state` | `lib.rs` lines only | R2 (title bar) |
| F2 | Viewer, edit, blame, open push | `kira-review`, `kira-ade-task/src/files` | new files only | F1 |
| F3 | Content search | `kira-ade-task/src/files` | new files only | F1 |
| F4 | Files entry points in the panel | `kira-ade` | **no** | F1 |
| G3 | Port, force push, base, passive rows | mostly `kira-ade` | **no**, except port dialog bodies | none |

- One writer: R1, R2, D1, D2, D3, R3, D4, R4, R5, R6, R7, F1, F2, F3; R8, F4 and G3 go to the `kira-ade` writer.
- Two writers: one takes R1 then D1 to D4, the other R2 then R4 to R7 and F1 to F3. R3 goes to the second writer; its one
  `kira-git` part (the uncommitted section) is done in R1 as an API, so D4 and R3 do not meet in `review_files_pane.rs`.
- R2 adds both module lines (`mod review; mod files;`, the latter an empty file) and both role arms at once. After that
  `kira-ade-task/src/lib.rs` changes no more for these slices.
- No other overlap with the busy writer, if that writer keeps to new modules in `kira-ade-task`. Pending-key and spec-lock baselines are
  additive hunks.

## 4. Rules for every slice

- One end run: `scripts/build-gate.sh batch sh scripts/test-ui-gpui.sh <specs>`. `scripts/cargo.sh check -p <crate>` while writing.
- A case that needs a mark of a later slice stays pending and moves to that slice, with one line in the packet. Never a stub mark.
- Specs read `aria-*` and `data-*` of the app's own names. The review specs still hold web-only checks to port: `toHaveClass`,
  `data-state`, `webEval`, `.kira-review-line-reviewed`, `.line-numbers`. Port the check to state (`data-reviewed`, `data-tinted`), never
  drop it. Each port gets a spec-lock row.
- Helpers `UI/support/reviewHunkDiff.ts` and `reviewWindow.ts` hold the fixtures. Read them first.
- Text comes from `kira_i18n` catalog keys the web uses (`space.ade.review.*`, `space.ade.files.*`, `git.review.*`). No new text.
- High tier: each packet goes to a reviewer. Packet file `plans/review-P962-<stream>.md`.
- A shared seam adds its `primitives.md` row in its commit.

## 5. Review window and diff layer

### R1: review pane slot and locked target

| | |
|---|---|
| Files | new `RS/kira-core/src/work/review_pane.rs`; `RS/kira-core/src/work/mod.rs`; `RS/kira-git/src/{lib,review,review_files_pane,review_comments_pane}.rs` |
| Web | `GU/ReviewView.vue:44-53,120-240,300-330,430-530`; `GU/ReviewFilesPane.vue` (working section); `RV/AdeReviewFiles.vue:30-105,150-205` |
| Specs | None new. Git review specs stay green (`git-bound-*`, `review-module-state` first case is still blocked by other work). |

- `ReviewPaneSlot(Rc<dyn Fn(ReviewPaneRef, &mut Window, &mut App) -> Rc<dyn ReviewPane>>)`, a `Global`, set by `kira-git` at start.
  `ReviewPaneRef { window_key, code_repo_id, git_repo_id, root, branch, base }`.
- `trait ReviewPane { view, refresh, select_file(path, origin), reveal_file(origin, path), committed_paths, set_working(Option<WorkingSection>) }`.
  Wire types only, so `kira-core` gains no dependency.
- `WorkingSection { files, reviews, on_open, on_toggle(paths, reviewed) }`. The section draws under the committed one, collapses, has its
  own changed count, and one row is selected across both sections. Reveal reopens a collapsed section.
- Locked `ReviewView`: starts on the given branch, base and Files pane; no branch picker, no back, no session load or save; a new commit
  applies by itself (`Review::new(.., auto_apply = true)`, second argument is `false` today).
- Step covers both sections, so `step` works on one ordered list of `(origin, path)`.
- `ReviewView` registers a `ReviewNavigator` for its repository while it lives, in both windows.

### R2: review window frame

| | |
|---|---|
| Files | new `RS/kira-core/src/view/task_bar.rs`; `RS/kira-core/src/view/{mod,tabs}.rs`; new `RS/kira-ade-state/src/windows.rs`; `RS/kira-ade-task/src/{lib.rs,review/{mod,header,panes}.rs,files/mod.rs}` |
| Web | `RV/AdeReviewWindow.vue` (148), `AdeReviewHeader.vue` (116), `useReviewTargetRefresh.ts` (54), `useReviewContext.ts` (15), `AdeReviewFiles.vue:58-100`; `FE/ade/v2/window/{TaskWindowTitleBar.vue,useTaskWindowTitle.ts}`; `FE/ade/v2/state/{adeReviewWindow,adeFilesWindow}.ts` |

- `task_bar(id, kind, title)`: icon, kind, title or skeleton, `meta` group that clips first, `actions` group. With a hue the bar wears the
  band and the mark `ade-task-band`; drag region `title-drag`. Takes values only; the board read stays with the caller.
  `kira-data`'s proof window can adopt it later for the four `proof-task-band` cases, which also need a board read there.
- `kira-ade-state::windows`: per window key, the review or files target. Read once at window build (same calls as `windows.rs:103-130`),
  reread on board change and on `ADETASK_FILES_OPEN`. Use `PerWindow<T>`.
- Window build calls `open_review_workspace`, waits for the repository hold, then asks `ReviewPaneSlot` for the left pane.
- Panes: left 180 minimum, 260 default; right 280, 380; centre 320. Keys `kira.ade.review.leftWidth` and `.rightWidth`. Clamp to the row,
  never write the clamped width back. Handles have mark `ade-panel-resize-handle`.
- Marks: `ade-review-window`, `-left`, `-centre`, `-tabs`, `-right`, `-empty`, `ade-review-files`.
- Tab strip option `rail(hue)` overrides every rail. Active review tab moves the list cursor through `reveal_file`.
- Window focus calls `refresh`.
- Unpend, `ade-v2-review` (12): the title bar follows the task window structure; at 640px the facts clip; arrow keys on a pane handle;
  dragging a pane handle; the files pane lists every changed file; the left bar stays; a folder checkbox; a 3000-file review list; a file
  already marked reviewed; a new commit reloads; review tabs wear the task band; a review diff opens side by side.
- Also `-follow`: a tab click moves the list. `-rereview` (3): next and previous walk; are disabled; one click re-marks.
  `git-bound-review`: lists and removes comments.

### D1: diff layer

| | |
|---|---|
| Files | `VD/{mod,state}.rs`, `vendor/gpui-component/KIRA-PATCH.md`; `RS/kira-editor/src/diff.rs` (split into `diff/{mod,marks}.rs`); `RS/kira-review/src/diff_view.rs`; `RS/kira-git/src/diff_tab.rs` |
| Web | `FE/views/repo/RepoDiffView.vue` (toolbar, step, cross file), `useDiffEditor.ts`, `FE/state/reviewNavigation.ts` (52) |

- `DiffView::{set_layout(Split|Inline), step_change(forward) -> bool, reveal_line, selected_range}`. `false` from `step_change` means no
  change left in that direction. The library's own step wraps and works from the viewport, so compare the position and do not wrap.
- `DiffView::set_marks(DiffMarks)`: `annotations: Vec<(id, side, line)>`, `file_banner`, `row_above`, `line_numbers` (tint, add mark),
  `backgrounds`. One render callback per kind, held by the caller. Nothing about review in `kira-editor`.
- Line probes assume a fixed line height. Annotation rows break that. Record each `editor-line` from its laid-out row, not from a
  multiple of the line height. Do this first: every later diff spec reads these boxes.
- `DiffPane` toolbar: layout toggle `repo-diff-layout-side-by-side`, `-inline`, persisted under the web key; previous and next change.
  At the last change of a review diff, ask the navigator for the adjacent file and set `Arrival`; the target pane takes it and lands on
  its first or last change.
- Unpend after R2: `ade-v2-review` (3): the diff layout toggle; next and previous change walk hunks; a review diff blames the modified
  side. `-follow`: next and previous change reveal the file. `-deleted`: a committed deleted file reads as its old text.

### D2: threads on committed diffs

| | |
|---|---|
| Files | new `RS/kira-review/src/review/{mod,source,thread,layer}.rs`; `RS/kira-review/src/diff_view.rs`; `RS/kira-git-state/src/review_comments.rs`, new `review_repaint.rs`; `RS/kira-git/src/diff_tab.rs` |
| Web | `FE/views/repo/ReviewThread.vue` (329), `reviewSource.ts:1-200` (interface, `committedReviewSource`), `reviewDecorations.ts` (637, thread and comment parts), `reviewAnchor.ts` (21), `FE/repo/git/reviewRepaint.ts` (83) |

- `trait ReviewSource`: branch, load diff, load comments, mark, add, edit, set state, remove, host comment, subscribe. Methods return
  `Task`, as `DiffIo` does. `CommittedSource` over `kira-git-state` calls `review.fileDiff`, `review.comment.*`.
- `ReviewComments` gains `add`, `edit`, `set_state`. Comments pane and threads then share one owner of these calls.
- `ReviewRepaint` global entity: `Mark { scope, repo_id, branch, paths }`, `Comments { repo_id, branch }`. Emitted by every local write and by
  the existing push handlers. Layers, comments pane and later the send bar listen.
- Layer: own sequence counter for diff and for comments, so a slow old reply never replaces a new one. A failed read keeps what is shown.
- Thread is a line annotation: height cap is the larger of 12 lines and 80 percent of the view, then own scroll. Composer grows to its
  cap. Keys typed there never reach the diff or its shortcuts.
- Composer: tabs Question, Change, Host; opens on Question. Host stays hidden until R6 gives `host_comment`.
- Line number: tint on commented lines, click opens the thread. Hover puts an add mark in its place. Context menu has the same add action,
  for the caret line or selection. Commented lines unfold.
- Marks keep web names: `review-thread` with `-kind`, `-input`, `-send`, `-save`, `-edit`, `-state`, `-cancel`, `-body`, `-reply`, `-error`.
- Git module diff tabs get the same layer, since `diff_tab.rs` builds it from `RepoDiffState.review`.
- Unpend, `ade-v2-review` (10): a commented line number is tinted; compose opens on Question; editing a review comment; keystrokes in the
  composer; the add mark; the compose form grows; the context menu; a long thread; a review diff shows only the hunk and the commented
  line; a ref change shows a refresh indicator.

### D3: marks and coverage on committed diffs

| | |
|---|---|
| Files | `RS/kira-review/src/review/{layer,marks}.rs`; `RS/kira-git-state/src/review_files.rs` |
| Web | `reviewDecorations.ts` (hunk marks, rail, since), `ReviewHunkMark.vue` (34), `ReviewBanner.vue` (21) |

- Hunk mark: `row_above` the hunk's first shown line, removed lines included. Mark `review-hunk-mark`; no glyph margin.
- Coverage from `review_ranges.rs` only: `selection_to_range`, `hunk_change_block`, `coverage`, `normalize_ranges`.
- Since review first. When `reviewedAtSha` is not the left revision, reload as `range`. Rail on reviewed lines, except in a fully reviewed
  file. Diff colours stay the same, reviewed or not. Banner is the file annotation.
- A mark goes through `ReviewFiles::mark`, so list and diff agree.
- Unpend, `ade-v2-review` (2): the hunk row stays above the deleted lines inline; the review gutter has no glyph margin. `-since` (3):
  a file changed since its review; a fully reviewed file; an added file.

### R3: uncommitted list

| | |
|---|---|
| Files | new `RS/kira-ade-task/src/review/working.rs`; fixes only in `RS/kira-git/src/review_files_pane.rs` |
| Web | `RV/useReviewWorking.ts` (124), `AdeReviewFiles.vue:42-150` |

- Query `ADE_TASK_SERVICE_REVIEW_WORKING`. Refresh on `ADETASK_REVIEW` and agent activity of this branch; a board push that leaves the
  branch alone reads nothing. Stamp poll over listed paths, at most 5,000, only with a worktree.
- List mark sends the content hashes on screen. A conflict shows `ade-review-files-mark-refused` for a fixed time and rereads.
- `promoted` paths: refresh the committed list, emit both mark repaints and one comments repaint.
- Unpend, `ade-v2-review` (4): agent activity refreshes; uncommitted changes sit in their own section; no uncommitted section for a clean
  worktree; a board push does not re-read. `-uncommitted` (3). `-rereview` (2): an edit no agent announced; edited reviewed files.
  `-working` (6): committed and uncommitted files sit apart; a refused list mark; section collapses; three stepping cases.

### D4: uncommitted diffs

| | |
|---|---|
| Files | new `RS/kira-review/src/review/working.rs`; `RS/kira-review/src/{diff_view,blame}.rs`; `RS/kira-git/src/diff_tab.rs` |
| Web | `reviewSource.ts:200-321` (`workingReviewSource`), `RepoDiffView.vue` (working, deleted) |

- `WorkingSource` over `ADE_TASK_SERVICE_REVIEW_WORKING_{FILE,MARK,COMMENTS,COMMENT_ADD}`. A conflict rereads the file and shows the refused notice.
- Blame of the modified side goes through `TASK_FILE_BLAME` (`TaskBlame`; F2 uses the same one).
- A deleted file restored on disk turns into a diff at reload.
- Unpend, `ade-v2-review` (1): an uncommitted file opens a worktree diff. `-working` (6): refused hunk mark; comment composed on the
  worktree; comment paints on its line; working tab blames; tab is badged; comment jump. `-deleted` (2). `-since` (2 uncommitted cases).

### R4: send bar

Files: `RS/kira-ade-task/src/review/send_bar.rs`. Web: `RV/AdeReviewSendBar.vue` (103), `useReviewComments.ts` (53). Calls
`FORWARD_REVIEW_COMMENTS`, `REVIEW_FORWARD_TEXT`; clipboard through the shared copy helper. Bar `ade-review-forward-bar`, open count from
`ReviewComments`.
Unpend, `ade-v2-review` (5): boots two panes and the send bar; forward review comments; copy puts the message; copy is disabled; send is
disabled, approve still works.

### R5: sync, removed, Files button, go to file

Files: `RS/kira-ade-task/src/review/{sync,removed,route}.rs`; `RS/kira-git-state/src/host.rs` (route). Web: `RV/AdeReviewSync.vue` (162),
`useReviewSync.ts` (69), `AdeReviewRemoved.vue` (122), `useReviewRemoved.ts` (82), `useReviewGoToRoute.ts` (27),
`FE/repo/git/hostHandlers.ts:115-130,368-400`.

- Sync: `REVIEW_SYNC`, `REVIEW_FETCH`, `REVIEW_UPDATE_LOCAL`. Removed: git `review.removed.list`, `.dismiss`.
- Go to file: a per-window route on `Host::go_to_file`, set by the review window. It asks `TASK_FILE_GO_TO_TARGET`, then opens the Files
  window. A refused path opens nothing.
- Unpend: `-sync` (4), `-removed` (3), `ade-v2-review` (3): go to file resolves; path outside the worktree; the Files button.

### R6: change request

Files: `RS/kira-ade-task/src/review/{actions,submit}.rs`, `header.rs`; `RS/kira-git-state/src/change_requests.rs`;
`RS/kira-review/src/review/thread.rs` (Host tab). Web: `RV/AdeReviewActions.vue` (171), `AdeReviewSubmitDialog.vue` (187),
`useChangeRequestReview.ts` (80), `useReviewHead.ts` (30), `useHostLineComment.ts` (31).

- Git calls `changeRequest.{reviewState,submitReview,comment,lineComment,browserUrl}`. Look up a remote-only branch by its head name.
- Recheck the head before each post; a moved or stale head stops it before any call. Own change request: approve and request changes off.
- The submit dialog resizes and clamps to a small window. Check `dialog_host.rs` for a resizable dialog first; extend it if it has none.
- Can split at the dialog: head pill and actions first, submit and line comment second.
- Unpend, `ade-v2-review` (17): change request off, head indicator, stale and moved head (5), post, approve, refused review, own and other
  person's request, remote-only branch, PR comment tab, dialog fit and resize. `git-bound-review`: the head pill.

### R7: agent pane

Files: `RS/kira-ade-task/src/review/agent.rs`; `RS/kira-ade-state/src/sessions.rs` (`running_orchestrator`). Web:
`RV/AdeReviewAgentPane.vue` (46), `agentHandoff.ts` (103), `FE/ade/v2/AdeOrchestratorStart.vue`.

- Arrival: one take at boot and per `ADETASK_REVIEW_AGENT` push, one pull at a time, then `TerminalStore::adopt`.
- Close: flush barrier runs `prepare_move`, `RETURN_REVIEW_AGENT`, `detach`; on failure `release_move` and log.
- Draw with `kira_terminal`'s view. The header around the web TUI pane belongs to E2; reuse it only once it sits in a shared crate.
- `TerminalStore` already holds move and adopt for tab moves. Use the same payload type.
- Unpend, `-agent` (2): no running orchestrator offers Start; the window adopts the orchestrator and returns it.

### R8: Review code entry points (`kira-ade`, not disjoint)

Files: `RS/kira-ade/src/plan/rowact.rs:36-60`, `panel.rs`. Web: `RV/useReviewCode.ts` (75), `FE/ade/v2/board/reviewCode.ts` (69),
`agentHandoff.ts:30-62`.

- One target function for shortcut `AdeReviewCode`, panel header, row, and menu: focused or selected branch, picker for several, reason text
  for a disabled one. Sending side of the hand-off. Error shows in the panel.
- Unpend: `-open` (8), `-agent` (2): sends the held orchestrator; a refused move.

## 6. Task Files window

### F1: window, tree, launchers

| | |
|---|---|
| Files | `RS/kira-ade-task/src/files/{mod,window,model,tree,launch}.rs` |
| Web | `FI/AdeTaskFilesWindow.vue` (47), `AdeTaskFiles.vue` (255), `AdeFileTree.vue` (213), `AdeFileTreeRow.vue` (118), `fileTreeModel.ts` (120), `menu.ts` (40), `useTaskFiles.ts` (194), `useTaskFileTargets.ts` (41), `state/filesUi.ts` (44) |

- Calls `TASK_FILES`, `_STATUS`, `_FIND`, `_LAUNCHERS`, `_CLOSE`, `TASK_FILE_REVEAL`, `TASK_FILE_OPEN_IN_EDITOR`. Queries per branch and folder, refetch
  on focus. Unknown git status leaves rows unbadged.
- `model.rs` is pure: listings, expanded set and status in; rows out. Folders first, natural sort through the shared comparator. Filter hits
  show under their folders. Sort each listing once.
- Pane width 220 default, 140 minimum, viewer 160 minimum, key `kira.ade.files.paneWidth`.
- `kira-ade/src/plan/menu.rs:336` already uses reveal and editor calls. Put label lookup in `kira-ade-state` if `lint:dup` reports it; that
  touches a busy crate, so leave the old caller until the join.
- Unpend, `ade-v2-task-files` (10): tree lists; ignored and git entries; name filter; branch row; task without a worktree; missing main
  worktree; icons; no launchers; row menu; missing editor. `-task-files-window` (3): booted with the target; title bar structure; archived
  task. `list-keyboard`: tree arrows. The icon check ports to `data-file-icon`
  (`requests-P962.md` line 57).

### F2: viewer, edit, open push

| | |
|---|---|
| Files | `RS/kira-review/src/{file_io,blame}.rs`; `RS/kira-ade-task/src/files/viewer.rs` |
| Web | `FI/AdeFileViewer.vue` (190), `AdeTaskFiles.vue:85-135` |

- `TaskFileIo` on `TASK_FILE_READ`, `_WRITE`; `FileView` with prefix `ade-files`, edit always on, read only for a host task and for `.git` files.
- Another file with unsaved edits asks first; Cancel changes nothing. A save invalidates the status query.
- Open push: the event only rings; the target call gives the path once. Boot and push share one drain.
- Unpend, `ade-v2-task-files` (8): opens in the viewer; `.git` pointer; refused read; inline blame; push at its line; push with nothing;
  boot path; header buttons. `ade-v2-task-file-edit` (5). `list-keyboard`: Enter opens a file.

### F3: content search

Files: `RS/kira-ade-task/src/files/{search,search_state}.rs`. Web: `FI/AdeFileSearch.vue` (199), `AdeFileSearchRow.vue` (112),
`state/fileSearch.ts` (263).

- Push stream `CODE_SEARCH`, routed by search id. Hold events that arrive before the start reply. Sorted insert per path; a repeated path
  replaces its group. A new run supersedes the old. Closing cancels and closes the session.
- Unpend, `ade-v2-task-files` (2): search lists matches; results stream out of order. `list-keyboard`: search results.

### F4: entry points (`kira-ade`, not disjoint)

Files: `RS/kira-ade/src/panel.rs`, new `files_menu.rs`. Panel header Files button, More menu with a launcher submenu per branch, action error
in the panel. Unpend: `ade-v2-task-files-window` (9).

## 7. Work for the `kira-ade` writer (G3 and moved cases), in brief

| Part | Web | Specs | Note |
|---|---|---|---|
| Artifacts | `FE/ade/v2/links/*` (756), `FE/ade/v2/artifacts/*` (61) | `ade-v2-artifacts` 6, `-artifacts-open` 2 | Main tab links; `kira-ade/src/links.rs` holds most of it. Try the specs first. |
| Notes chain | E3 notes | `ade-v2-details-files` 4 | Goes with E3. |
| Port export, import, backups | `FE/ade/v2/port/*` (924) | `ade-agent-port` 8 | Dialog bodies can go in `kira-ade-task/src/port`, disjoint. Buttons are in `kira-ade/src/agents.rs`; link them with a `kira_core::actions` action. |
| Force push | `FE/ade/v2/AdeForcePushDialog.vue` (53) | `ade-v2-force-push` 1 | `ask_force_push` exists. Missing: the panel branch list (E3). |
| Base and rebase | `FE/ade/v2/board/rebaseActions.ts` (209), `baseMarker.ts` (90) | `ade-v2-base-rebase` 3, `-passive-base` 2 | One label and one call for row action, fix menu and task menu: extend `plan/rowact.rs`. |
| Passive git rows | board row tips and chips | `ade-v2-passive-git` 4, `-git-exec` 4 | Board rows only. Try the specs first, some may pass already. |
| Context | `FE/ade/v2/context/*` (67) | none pending | Port only if E1 mounts the pane. |

## 8. Risks

- Line probes with annotation rows (D1). If a row cannot report its bounds, add that to the vendor hook, never estimate.
- Vendor diff changes make the next library update harder. Keep each hook additive and list it in `KIRA-PATCH.md`.
- Two windows on one repository: `ReviewNavigation` and repaint are keyed by repository. Each window has its own `ReviewView`; key the
  navigator by window and repository, or the last one wins.
- `lint:dup` is near its `rs.prod` baseline of 30. Header, send bar and dialogs repeat bar layout; use `kira_ui::panel` bars.

## 9. Case count

| Spec | Pending | Slices |
|---|---|---|
| `ade-v2-review` | 57 | R2 12, D1 3, D2 10, D3 2, R3 4, D4 1, R4 5, R5 3, R6 17 |
| `ade-v2-review-*` (10 files) | 49 | R2 4, D1 2, D3 3, R3 11, D4 10, R5 7, R7 2, R8 10 |
| `git-bound-review` | 2 | R2, R6 |
| `ade-v2-task-files`, `-window`, `-task-file-edit` | 37 | F1 13, F2 13, F3 2, F4 9 |
| `list-keyboard`, task file cases | 3 | F1, F2, F3 |
| Section 7 | 34 | `kira-ade` writer |
