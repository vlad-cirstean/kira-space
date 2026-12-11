# Batch: P877, P878, P880 (streams A, B, C), then P879, then P881

Owner 2026-12-11: run 3 phases in parallel. Each stream: own worktree off the chapter head
(`chapter/v0.3.35` at the commit that adds this file), own Opus plan (done), one Sonnet implementer.
Plans confirm no ordering dependency among A, B, C (see each plan's overlap section).

| Stream | Phase | Plan | Branch / worktree |
|--------|-------|------|-------------------|
| A | P877 Proof window uses the task colour | `plans/P877.md` | `s877` / `.claude/worktrees/v0335-p877` |
| B | P878 Status bar widgets | `plans/P878.md` | `s878` / `.claude/worktrees/v0335-p878` |
| C | P880 Git over exec rebase and timeout | `plans/P880.md` | `s880` / `.claude/worktrees/v0335-p880` |

## Shared files (additive hunks, resolve by keeping both)

| File | A | B | C |
|------|---|---|---|
| `docs/architecture/ade-board.md` | line 72 proof window in the `ColourBand` list | - | - |
| `docs/architecture/ui.md` | - | line 152 icon note | - |
| `docs/architecture/ade.md` | - | - | rebase exception, base bullet |
| `packages/theme/src/i18n/en.json` | - | agents widget keys | - |
| `scripts/dedup/baseline.json` | lower only | lower only | lower only |

Everything else is owned by exactly one stream (file tables in the plans). Streams touch disjoint code:
A frontend proof/files windows, B status bar, C backend exec and MCP.

## After the batch

- P879 (task list colours, weekend texture) runs next, alone or with P881 if its plan allows. Shares
  `docs/architecture/ade-board.md:72` and `tests/visual/colour-band.spec.ts` with A: runs after A has landed.
- P881 (title bars unified) runs after P877 (same files), planned on the tree P877 leaves.

## Landing

Once every stream is implemented and independently verified: rebase each stream branch onto the chapter
branch, fast-forward, remove its worktree. Conflicts only in the shared files above. Stream branches are
never pushed.
