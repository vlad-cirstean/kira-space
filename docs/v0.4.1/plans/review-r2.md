# v0.4.1 code review, round 2

Base `58fb11084` (v0.4.0, chapter start, same base as round 1). Tip `2ce84e40c`. Scope: `git diff 58fb11084..2ce84e40c`,
`docs/v0.4.1/` excluded; weight on the round 1 fixer commits (`b433c980f`..`fe8bc26d3`, `82607b879`) and the full-run
commit `08119fe68`. Four dimensions: architecture/security, correctness, performance, duplication. Discovery through
`codegraph_explore`, `docs/architecture/primitives.md`, `scripts/dedup/families.ts`.

Found 5, all nits; nothing important.

Clean areas, checked and nothing found:
- Round 1 F1 fix: `TaskFileGoToTarget` resolves through `codeworkspace.Files(root).Path` before git; `..` and a symlink
  leaving the worktree answer `E_BAD_REQUEST`; a missing path still walks to its nearest existing parent, so
  `historical` / `unavailable` keep working. Flow test asserts the code for both escapes.
- Round 1 F2 fix: `afterDetach` closes and forgets the row's window; `ForgetFilesWindow` is idempotent, so the
  `OnWindowClosing` hook firing after `CloseWindow` is a no-op. Neither takes the task mutex: no deadlock with the
  caller holding it.
- Round 1 F5/F6/F7/F8 fixes: `useBranchPick` opens through `openContextMenuFor`, its `whenever` runs `once`, so no
  watcher leaks per pick. `branchTargetLabel` is the one label rule for the Files pick and the launcher submenus.
  `clickHint` names opening the one session when `sessionId` is set. `setGoToFileRoute` removes the ADE import from
  `hostHandlers.ts`; `useReviewGoToRoute` clears it on scope dispose; `signal` is checked after the routed resolve; the
  unit test asserts the routed open and the abort.
- Round 1 F9 fix: `truncateMessage` cuts at 197 bytes, backs off over continuation and lead bytes
  (`DecodeLastRuneInString` returns `RuneError, 1` for a partial rune) and appends the 3-byte `…`: result is at most
  200 bytes and never splits a rune. `TestMessageTruncatedOnRuneBoundary` (3-byte runes, cut lands mid-rune) asserts
  length, validity and the suffix. `AdeLastSaid` renders spans; the Main tab button is named by tab and time and
  described by the reply; the UI spec reads the `#long` contract the flow test writes.
- Window close vs push: `EmitTo` to a closed key is a silent no-op; `setPending` on a forgotten key does nothing.
- Mobile parity: phone task row and task screen reuse `AdeLastSaid`, so span semantics and the ellipsis reach the
  phone; the branch sessions glyph has no hint on touch.
- Shared test helpers (`lastSaidText`, `stubClipboard`): each caller still asserts the stored text; no spec lost an
  assertion.

## Findings

### F1 `apps/kira-space/internal/ade/taskbranches.go:95` (nit)

`afterDetach` closes the Files window on every detach, also when the row is only replaced. `setTaskBranch` (line 270)
and `UpdateTaskRepo` (line 419) detach the old row with a replacement; on a failed `createNamed`, `undoDetach`
(line 287) puts the old row back under its old id.

Failure: open Files on a draft row (main worktree), edit a file without saving, name the branch from the main window.
The window closes and the unsaved draft is gone without a prompt. If the new branch then fails, the row returns with
the same id but its window stays closed.

Fix: close only where the row truly leaves (`RemoveTaskBranch`, `RemoveTaskRepo`, `dropGoneRow`), and for a
replacement close after `createNamed` succeeds; or keep the window by rekeying its `filesWin` entry to the replacement
row and retitling it.

### F2 `apps/kira-space/internal/ade/fileswindow.go:131` (nit)

The open pushed to a listening window also stays `pending`. `OpenFilesWindow` sets it on the existing path, the bridge
emits, the mounted window opens the push, but only `AdeTaskFiles`' mount drains the target
(`apps/kira-space/frontend/src/ade/v2/files/AdeTaskFiles.vue:108`). The drain's rejection is also unhandled
(`onMounted(async …)` without `fireAndForget` or a catch).

Failure: go-to-file A in an open Files window opens A; pending A stays. A later remount or webview reload of that
window (boot target read in `main.ts`) reopens A over whatever the user had open. A push arriving during mount is
opened twice (push and drain).

Fix: make the push a doorbell: the window, on `ChannelFilesOpen`, calls `adeTaskFilesWindowTarget` and opens its
`open`; Go keeps only `pending`. One path, served once. Wrap the call in `fireAndForget`.

### F3 `internal/harness/opencode/hooks/server.go:150` (nit, duplication)

`truncate` is a copy of `truncateMessage` (`internal/harness/claude/hooks/http.go:218`): same 200-byte cap, same
rune back-off loop. The round 1 fix added the ellipsis to the Claude copy only; the `truncate` family in
`scripts/dedup/families.ts` covers both names.

Failure: a cut OpenCode Notification message ends mid-word with no `…`, a Claude one with it; the next change to the
cap or rule lands in one copy again.

Fix: one helper in `internal/harness` (for example `harness.TruncateMessage`) used by both hook servers.

### F4 `apps/kira-space/frontend/src/ade/v2/panel/AdeMainAgents.vue:48` (nit)

The Main tab button's `aria-label` joins tab name and time with a literal `", "` template string, the only
template-literal `aria-label` in the frontend. `common.commaPair.label` exists for this and blame already uses it.

Failure: the accessible name skips the i18n catalog and its separator rule.

Fix: `:aria-label="t('common.commaPair.label', { first: v.tabName, second: ago(...) })"`.

### F5 `apps/kira-space/internal/ade/taskfiles.go:234` (nit)

The `ErrPathEscapesRoot` branch after `GoToTargetIn` is unreachable: `files.Path(rel)` (line 230) already refuses
every lexical escape `GoToTargetIn` checks. Two error mappings for one condition.

Failure: none today; a reader assumes two distinct escape paths exist.

Fix: drop the branch and return `entry.GoToTargetIn(...)` directly, or add `gitsession.ErrPathEscapesRoot` to
`badPath` so every caller maps it the same way.
