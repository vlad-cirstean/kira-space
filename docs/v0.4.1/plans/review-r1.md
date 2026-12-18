# v0.4.1 code review, round 1

Base `58fb11084` (v0.4.0, chapter start). Tip `72619bb40`. Scope: `git diff 58fb11084..72619bb40`, `docs/v0.4.1/`
excluded. Four dimensions: architecture/security, correctness, performance, duplication. Discovery through
`codegraph_explore`, `docs/architecture/primitives.md`, `scripts/dedup/families.ts`.

Clean areas, checked and nothing found:
- Privacy of the stored last message: written only by `Tracker.persistEvent` (`SetLastMessage`), read only by
  `TaskBoard.Sessions` (`toWireSession`, sole caller). The warn log carries `recordId` and `err`, never the text. No
  event payload, op log, notification or MCP tool carries it beyond the payload-free `ChannelSessions` push. Size stays
  the 200-byte hook decode cap (`truncateMessage` keeps UTF-8 whole).
- Migration 0145: additive `ADD COLUMN` with `NOT NULL DEFAULT` and checks valid on a STRICT table; `embed.go`,
  `testdata/schema.sql` and `kiraschema_gen.go` updated in step; scan order matches `adeSessionsSelectColumns`.
- Subagent attribution: `lastSub` is set for `SubagentStop` and any agent-tagged event; `AdeLastSaid` labels it
  "Last said (subagent)"; a parent `Stop` replaces it with `sub = 0`. Flow test covers both.
- P927 leftovers: no reference to `AdeBranchPanel`, `headerActions`, `selectedBranchId`, `focusSetup`,
  `setBranchTab`, `selectBranch` or `branchPanel.*` i18n keys remains in code, specs, `docs/architecture` or site docs.
- Mobile parity: P927 branch-row glyph (`phone-branch-sessions`) and P929 list card plus task screen ship; P926/P928
  have no phone surface, as stated in SPEC.
- Performance: per-row `lastSaidOf` / `leadSessionOf` / session filters are linear over a task's sessions; one extra
  `ChannelSessions` push per Stop/SubagentStop. Nothing material.

## Findings

### F1 `apps/kira-space/internal/ade/taskfiles.go:216` (important)

`TaskFileGoToTarget` maps a path escape to the wrong error and skips the guard its sibling uses.

- `GoToTargetIn` returns `gitsession.ErrPathEscapesRoot` for `../x`. `badPath` maps only `fileservice.ErrEscapes` /
  `ErrInvalidPath`, so the error falls through `adeTaskError` to `ipcerr.Wrap`: an internal error, not
  `E_BAD_REQUEST` with `backend.space.ade.files.badPath.body` like every other task-file call.
- Its check is lexical only (`filepath.Join` + `Rel`). `TaskFileBlame` (same file, line 204) first resolves through
  `codeworkspace.Files(root).Path(rel)`, which also refuses a symlink resolving outside the worktree. Here a symlink in
  the worktree pointing outside answers `live` with an `AbsPath` outside the root.
- `TestTaskFileGoToTarget` (`internal/flows/adeflow/taskfiles_window_test.go:191`) asserts only `err != nil`, so any
  error passes.

Failure: a review comment path with `..` (or a symlinked file) shows the user a generic internal error instead of the
bad-path message, and is reported as an internal fault.

Fix: mirror `TaskFileBlame`: `files, err := codeworkspace.Files(root)`; `if _, err := files.Path(rel); err != nil {
return ..., badPath(err) }` before `GoToTargetIn`; or add `gitsession.ErrPathEscapesRoot` to `badPath`. Assert the
`E_BAD_REQUEST` code in the flow test.

### F2 `apps/kira-space/internal/ade/taskbranches.go:88` (important)

A Files window outlives its branch row. Windows are now keyed by branch row (`fileswindow.go`), but only
`closeTaskWindows` (task archive) closes them. `RemoveTaskBranch` and `RemoveTaskRepo` detach the row through
`detachRow` / `afterDetach`; `detachLinked` closes the file session but neither closes the window nor drops its
`filesWin` entry. `replacementDraft` gives the kept repo a new row id, so the old window never matches again.

Failure: open Files for `feat/x`, then Remove branch. The window stays open, titled `Files · task · feat/x`, and shows
"This task has no repository yet" (`AdeTaskFiles` `!target`) although the repo is still on the task. The `byKey` /
`byBranch` entries leak until the user closes it.

Fix: in `afterDetach` (or `detachRow`), close and forget the row's window:
`if key, ok := b.filesWin.keyOf(old.ID); ok { if b.deps.CloseWindow != nil { b.deps.CloseWindow(key) };
b.ForgetFilesWindow(key) }`. Add the case to `TestTaskFilesWindow`.

### F3 `apps/kira-space/internal/bridge/adetask.go:1194` (nit)

The open-file push to an existing Files window can be lost. `OpenFilesWindow` reports `Existing` as soon as the key
is registered, then `EmitTo(ChannelFilesOpen)`. The window subscribes only when `AdeTaskFiles` mounts, which waits for
the board query (`AdeTaskFilesWindow`: `v-else-if="task"`).

Failure: two quick go-to-file clicks in the review window. The first creates the window with `pending` A; the second
finds it existing and emits B before the window listens. The window opens A; B never shows.

Fix: on the existing path also replace `pending` under `filesWin.mu`, and have the window drain the target once after
subscribing (or emit and keep pending until consumed).

### F4 `docs/architecture/git.md:198` (nit)

Stale after P926: "which the Files window calls on a branch switch" (no switch exists now) and "Only a task with no
rows shows the empty state" (a removed row shows it too, see F2). Line 199: "or another branch with unsaved edits".
Same in code comment `apps/kira-space/frontend/src/ade/v2/files/AdeTaskFiles.vue:77` ("another file or branch").

Fix: drop the branch-switch wording; release happens on unmount and native close only.

### F5 `apps/kira-space/frontend/src/ade/v2/board/useBranchPick.ts:54` (pre_existing)

Hand-rolled focus return: a `watch` on `contextMenu.open` plus `refocus(anchor)`. The context menu store already
captures and restores focus (`focusReturn.capture()`, `ContextMenuOptions.onRestoreFocus`) and offers
`openContextMenuFor(el, items, options)`; `AdeFileTree.vue:157` and others use it. The code moved here from
`useReviewCode`; extracting it into a shared composable makes the copy the shared seam.

Failure: none today; two focus-return mechanisms race on menu close and drift apart.

Fix: `contextMenu.openContextMenuFor(anchor, items, { onRestoreFocus: () => { refocus(anchor);
anchor?.removeAttribute('data-pinned'); } })` and drop the watch.

### F6 `apps/kira-space/frontend/src/ade/v2/panel/AdeTaskActions.vue:53` (nit)

The branch-target label is built twice. The Files pick menu builds `main ? files.target.main.label : `${repo} ·
${branch}`` with a literal `·`; the task menu's Reveal / Open in VS Code entries (`board/menu.ts:180`) build the same
choice with `common.dotPair.label`. Same targets, two label rules, one not localised.

Fix: one helper (for example in `useTaskFileTargets`, returning `label`) used by both.

### F7 `apps/kira-space/frontend/src/ade/v2/panel/AdeMainBranches.vue:150` (nit)

The branch-row sessions glyph passes `sessionId` (lead session) but `AdeTaskSessions.clickHint` still says "Click to
see this task's sessions" for running and open states. The click opens one session of this branch, not the task list.

Fix: when `sessionId` is set, use an "open the session" hint for every state.

### F8 `apps/kira-space/frontend/src/repo/git/hostHandlers.ts:364` (nit)

`editor.goToFile` now reads `useAdeReviewWindowStore()` from the generic git host handlers: the repo/git layer imports
ADE window state. The `adeTaskFileGoToTarget` branch also drops `signal`, which the `remoteRequest` branch honours.

Fix: inject a review-aware resolver through `HostHandlersDeps` from the review window; pass or check `signal`.

### F9 `apps/kira-space/frontend/src/ade/v2/sessions/AdeLastSaid.vue:25` (nit)

`AdeLastSaid` renders `<p>`. It sits inside a `<button>` (`AdeMainAgents.vue:57`) and a `<span>`
(`AdeSessionsRow.vue:140`), both phrasing-only content. In `AdeMainAgents` the whole reply (up to 200 bytes) also
becomes part of the button's accessible name. The 200-byte cap cuts mid-word without an ellipsis when the cut text
fits in two lines.

Fix: render a `<span class="block ...">`; give the Main tab button an `aria-label` of the tab name and time, with the
reply as `aria-describedby`; append `…` when `truncateMessage` cut the text (or store a cut flag).
