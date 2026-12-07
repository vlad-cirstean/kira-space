# v0.3.30 code review findings

Base `739326414`, head `943b90cb61aba1f244bb7c27f42d5c0afce5b8e6` (`git diff 739326414..HEAD`, 107 commits,
P816-P824, review fixes, `753082f7c`, UI spec dedup). Deletions (P821 maps/judge harness) and doc moves
(P822) skimmed. Live code reviewed: configfs/Folder.Edit adoption, bytelru, procgroup.RunSession, mcphttp,
harness SandboxDenies/InstallPrefix, Monaco edit keys, P823 per-target drafts (migration 0123, JoinDrafts,
draftRel, taskfiles target class/decide/submit), P824 prompts, links.yaml, restore, git deny, compaction
reminder, dedup ratchet.

Known accepted, not re-raised: OpenCode `experimental.session.compacting` unverified; bare-URL links.yaml
not rewritten canonical; temporary Christmas icon.

Counts: 0 high, 0 medium, 4 low.

## Dimension 1: architecture, structure, maintainability, security

Security checked, nothing found: G5 untouched by diff; task-file draft regex (`draftRe`) admits no path
separator or `..`; `mcphttp` keeps bearer check, cross-origin guard, 8 MiB cap (now also on agentmcp);
Space git deny reaches both Claude (`permissions.deny`) and OpenCode (`bash` rule); reminder hook command
quoted through `loginshell.Quote`.

### R1 (low): `UpsertHandoverDraft` is dead code, extended instead of removed

- File: `apps/kira-space/internal/storage/repos/adehandover.go:294`
- Defect: no production caller (only definition matches `git grep UpsertHandoverDraft`; none at base
  either). P823 widened it to the target key and added a `StepDrafts` scan to read back the row.
- Failure scenario: maintainers keep a second draft write path in sync with `DetailsCache.InsertHandover`;
  drift (e.g. a later column) goes unnoticed because nothing exercises it.
- Fix: delete `UpsertHandoverDraft`. `StepDrafts` keeps its one caller (`recordRunHandoverLocked`).

### R2 (low): `FilesVars` doc comment detached by `ReminderVars`

- File: `internal/llmprompts/registry.go:135-141`
- Defect: `ReminderVars` was inserted between the `FilesVars` doc comment and its type. `ReminderVars`'s
  godoc now opens "FilesVars fills the task-files fragment...", `FilesVars` has none.
- Failure scenario: misleading godoc on both types; lint for exported-type comments may flag `FilesVars`.
- Fix: move `ReminderVars` (with its own comment) below `FilesVars`.

## Dimension 2: functional correctness and business logic

Checked, nothing found: migration 0123 (STRICT column add with default, partial unique index rebuilt
on `(task_id, from_step_id, target_branch_id)`); `applyHandoff` keeps oldest draft, drops the rest in the
same tx, handed row's `handovers/draft-*` rel renamed by `planHandoverFiles`; stale draft files removed by
`dropStale`; README restore no longer renders inside a tx (`taskfiles/write.go`); run-role submit skips
sibling targets; `RunSession` kills group before `done`, so untrack/ticker order holds; `Folder.Edit`
returns the entry with `*BrokenError`, so `scripts/lifecycle.go` `e.Problem` is safe; bytelru `MaxShare: 1`
fixes the diff-cache flush.

### R3 (low): Go and TS join drafts with different labels

- Files: `apps/kira-space/internal/ade/detailsdraft.go:35,77`, `apps/kira-space/internal/ade/handover.go:71,142,394`,
  `apps/kira-space/internal/storage/repos/adehandover.go:441-447`
- Defect: the move dialog prefill (`joinDrafts.ts`) uses wire `targetLabel` from `branchLabeler`
  (`repoNickOf`: nickname, name, else code repo id; any branch of the task). The Go join
  (`applyHandoff`, `draftsText`) uses `tc.draftLabels`: `tc.nick` with no fallback, and nil whenever
  `draftTargets` returns nothing (step now resolves to under two targets, or any target branch lookup
  fails). `model.JoinDrafts` then falls back to the raw branch id.
- Failure scenario: an each-repo step leaves two targeted drafts, then a repo is removed from the task
  (or `runs_on` resolution changes) before the stage moves. (a) Run-end handover body carries headings
  `## <branch ULID>` into the next step's prompt. (b) User moves stage without touching the prefill:
  `*h.Notes != body` because headings differ, so the handed row is stored `edited = true`.
- Fix: one labeler for both sides: build `DraftLabels` and `joinStepDrafts`'s label from
  `branchLabeler(tc.branches)` (or make `draftLabels` fall back to it per branch id), and give `tc.nick`
  the same name/id fallback as `repoNickOf`.

### R4 (low): CodeTextEditor now hijacks Ctrl+A / Ctrl+Z on macOS

- Files: `packages/workbench/src/editor/modelEditKeys.ts:12`, `packages/workbench/src/editor/useMonacoTextEditor.ts:68`
- Defect: the shared handler matches `ctrlKey || metaKey`. Before P820, `useMonacoTextEditor` matched
  `KeyMod.CtrlCmd` (Cmd on macOS only). On macOS, Ctrl+A is Monaco's `cursorLineStart` (emacs binding);
  it now selects all. Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y also undo/redo on macOS. The comment ("Cmd+Y does
  not") implies platform-aware intent the code lacks.
- Failure scenario: macOS user in a YAML/settings CodeTextEditor presses Ctrl+A to go to line start;
  whole document is selected, next keystroke replaces it.
- Fix: on macOS require `metaKey && !ctrlKey` (Ctrl+Y branch: non-mac only); keep `ctrlKey` on
  Windows/Linux. Same rule then applies to MonacoHost, which had the loose match before this chapter.

## Dimension 3: performance and resource efficiency

Nothing found. `branchLabeler` scans all board branches per targeted draft, and `draftTargets` re-resolves
step targets per call (`planHandoverFiles` per draft row); both bounded by a handful of rows and cheap.
`repoConfigs` is cached. `bytelru` keeps O(1) get/set; `KeepNewest` preserves the old descriptor-cache
oversize behaviour.
