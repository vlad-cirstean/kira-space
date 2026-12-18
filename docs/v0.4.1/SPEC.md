# v0.4.1

Chapter v0.4.1 (patch), branch `chapter/v0.4.1`, tag `v0.4.1`. First phase `P926` (highest phase: `P925`, chapter
v0.4.0 close). Starts from `main` at v0.4.0 (`58fb11084`).

Owner requests 2026-12-18:
- The review window is worktree aware; the files (file browser and viewer) must be too.
- A task has a general view and a per-branch view. The branch view is useless and confusing: remove it, move anything
  useful into the main task tab. Agent sessions scoped to a branch now live in the main task view (desktop and phone).
- Agent usage status bar widget: percentages are a brighter white (added for readability). Use the same color as the rest
  of the widget; improve legibility with better spacing.
- Agent preview: persistently show each agent session's last turn message, at a glance, in the main task view and on the
  task list card, desktop and phone. Source: the Claude `Stop` and `SubagentStop` hook field `last_assistant_message`
  (decoded in `internal/harness/claude/hooks/http.go`, today used only for the "finished" notification). Stored per session
  in kira.db (forward migration), replaced on each Stop, survives restart. No transcript parsing: the hook listener
  deliberately drops `transcript_path` (`TestDroppedFieldsNeverReachEvent`). Known limit: a long turn shows the previous
  turn's message until it ends. Check other harnesses (opencode) for an equivalent. A defensive transcript tail only if the
  owner asks later.

Streams, review and close follow `docs/WORKING_AGREEMENT.md`. Chapter end: last implementation phase, one non-UI full run
with fixes plus review round 1 in parallel, review round 2 (2 rounds in total), close phase, PR. Owner 2026-12-17
(standing): close the chapter itself when its phases are done, no approval step; continue without stopping to ask.

Owner rule 2026-12-11 (standing): after a chapter PR opens, also watch the post-merge workflows. Only a failed
release is fixed, in a new chapter with its own PR. Any other failing workflow goes to
`docs/architecture/known-open-items.md` for the next chapter.
Owner 2026-12-12 (standing): keep it simple; every plan weighs the simpler, more flexible solution first. Every
user-visible change ships on desktop and mobile; each plan names its phone surface and spec or says why none.

| # | Phase | Status |
|---|-------|--------|
| P926: Worktree-aware review window and files | The review window scopes to the selected worktree; the file browser and file viewer scope to the same worktree with the same selection state (no second selector). Plan finds the existing worktree scoping and extends it. Desktop and phone. | Done. Result: selection is the window. Files window now one per branch row (key `adefiles-<branchId>`, target `{taskId, branchId, open?}`), no in-window branch selector (`ade-files-branch`, `view.branchId`, `selectKey` gone). Task panel Files button picks the row through `useBranchPick` (extracted from `useReviewCode`, shared; `ade-files-pick-<branchId>`). Review window gains a Files button (`ade-review-open-files`, icon `ICON.taskFiles`) that opens its own row. Review go to file resolves in the branch worktree: `TaskFileGoToTarget` over new `RepoEntry.GoToTargetIn`; live result opens the file in that row's Files window at the mapped line (`FilesWindowArgs{path,line}`, pushed as `ChannelFilesOpen` to an open window, pending in the target for a new one); historical keeps the rev-pinned repo tab. Tests: flow `TestTaskFilesWindow`, `TestTaskFileGoToTarget`; UI specs in `ade-v2-task-files-window`, `ade-v2-task-files`, `ade-v2-review` on the same contract keys. Defaults: row with no branch name titles by repo nick; uncommitted review diffs keep no go-to-file; testid `ade-review-open-files` since `ade-review-files` is the files pane. Phone: none, mobile has no review window, file browser or viewer. |
| P927: Remove the branch view | Remove the per-branch task view from the task list and task page. Anything useful in it moves to the main task tab; agent sessions scoped to a branch show in the main task view. Dead code, routes, i18n, specs and goldens go with it. Desktop and phone. | Done. Result: branch view gone (`AdeBranchPanel`, `headerActions`, `selectedBranchId`, branch tabs, `branchId` on the open-session event and `AdeSessionsTab` scope). A board branch row click calls `showBranch(taskId, branchId, setup?)`: selects task, Main tab, sets `revealBranch`; `AdeMainBranches` scrolls to the row and marks it seen. Main tab rows gained: sessions glyph (`ade-branch-sessions`, opens the lead session in the Sessions tab), missing-checkout row, setup block (only when not ready), host ops, PR row, Open page / Copy branch link / Copy PR link menu items, tip Commits, Changes and inferred-base note. Deploy-check error text stays in the `▲env ?` chip tip on the branch row. Phone rows show `phone-branch-sessions`; dead i18n, `docs/architecture` text and U37 exemptions removed, `Deployment`/`Integration` unexported. Tests: flow `TestBranchSessions` (contract `ade-branch-sessions`) plus `ade-v2-branch-sessions.spec.ts` and a phone case in `task-detail.spec.ts` (mobile-task contract now keeps `branchId`); every spec that used the view rewritten to Main tab rows (`openBranchRow`, `openBranchTip`); branch-only tests deleted (branch scope, branch tabs, band, branch-row `data-selected`). Defaults: no ahead/behind line outside the tip; sessions glyph opens the lead session (input, else working or waiting, else unseen, else live). Deviations: tip `hasDetails` only with content; `changeBase` stays in the row fix menu (right click, Change base), not a row button; `agentDialog.reMerge` key kept (`compose.ts` uses it); existing i18n keys reused (C3/C4). Goldens: `branch-panel-details-visual-linux.png` deleted; `plan-branch-tip-visual-linux.png` and `colour-band.spec.ts-snapshots/ade-branch-tip-visual-linux.png` regenerate in PR CI. |
| P928: Usage widget colors and spacing | Agent usage status bar widget: percentages use the same color as the rest of the widget; better spacing for legibility. Light and dark theme, desktop and phone if the widget shows there. | Pending |
| P929: Agent last message preview | Persist `last_assistant_message` per agent session from the Claude Stop and SubagentStop hooks (kira.db column, forward migration); replace on each Stop. Show it as a persistent "Last said" block per agent session in the main task view and on the task list card, 1 to 2 lines, desktop and phone. Check the opencode harness for an equivalent. Flow test (backend) and UI spec (frontend) per `CLAUDE.md` Tests. | Pending |
| P930: Close the chapter | Per root `CLAUDE.md` "Closing a chapter": mark this row Done and write its Result, append the `<!-- chapter v0.4.1 -->` history block, `git rm -r docs/v0.4.1/`, push, open the PR. Done by one Sonnet implementer, no plan. | Pending |
