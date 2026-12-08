# Batch 1: P839, P840, P841

Three streams, one worktree each, all off base commit `09e22640d` (chapter branch head). Each stream implements its own plan (`P839.md`, `P840.md`, `P841.md`).

| Stream | Phases | Worktree | Branch |
|---|---|---|---|
| A | P839 | `.claude/worktrees/v0331-a` | `stream/v0331-a` |
| B | P840 Part 1, then Part 2 (sequential) | `.claude/worktrees/v0331-b` | `stream/v0331-b` |
| C | P841 | `.claude/worktrees/v0331-c` | `stream/v0331-c` |

Stream branches are local only. Pre-push allows only `main` and `chapter/*`.

## Ownership

| Owner | Files |
|---|---|
| A | `go.mod`, `go.sum`, `apps/kira-space/tests/claude/go.mod`, install scripts, `package.json`, `bun.lock`, `NOTICES.md`, `scripts/checks/*.ts` and `licensePolicy.json`, `baselines/{audit-go,audit-js,licenses}.json`, db-fixtures (mariadb to mysql2), the 8 golang-lru files, `docs/DEV_ENVIRONMENT.md`, `docs/PACKAGING.md`, `docs/ARCHITECTURE.md` known-open-items |
| B | `internal/workerproc`, `layeringtest`, the ~25 Go files of P840 Part 1, `baselines/deadgo.json`, api-core, ade and studio files of Part 2 (new `dynamic/loader.ts`, `http/escapeLiteral.ts`, `studio/project/rowKey.ts`), `views/console/completion.ts`, `useConsoleLanguage.ts` |
| C | `state/{workspace,tabs,repoTabs}.ts`, `studio/state/tabKinds.ts`, new `state/wiring.ts`, `main.ts`, `tests/unit/studio/http-send-tab-close-leak.spec.ts` |

## Shared files (additive hunks)

| File | Streams | Edits | Resolution |
|---|---|---|---|
| `scripts/checks/baselines/cycles.json` | B (Part 2), C | each deletes its own keys; `--update` rewrites `"base"` | keep both deletions, rerun `bun run lint:cycles --update`, commit |
| `studio/project/state/tree.ts` | B (Part 2), C | B: one import line after `../grouping`, lines 54-58 deleted | rebase; take B's hunk |
| `docs/architecture/ui.md` | B (lines 276, 282), C (one bullet after 179) | disjoint lines | keep both |
| `docs/architecture/git.md` | A (line 127), B (line 221) | disjoint lines | keep both |

B and A share no Go file: A's golang-lru files are disjoint from B's; B leaves `ade/board.go` and `appwire` `CallWait` alone.

## Ordering

No ordering dependency between A, B and C. Inside B, Part 2 follows Part 1 (same stream, sequential).

## Landing

1. Each stream implemented and checked in its worktree (typecheck, lint, its own targeted tests, its new checks).
2. Verify each against its plan with real greps and check runs.
3. Rebase A, then B, then C onto `chapter/v0.3.32`; conflicts only in the shared files above, anything else means an ownership error: stop.
4. Remove the worktrees and stream branches.
5. Run all new checks once on the combined tree (`lint:cycles`, `lint:dead:go`, `lint:licenses`, `lint:deps`, `lint:skips`, `audit:go`, `audit:js`) before pushing.
6. Push once; collect CI for the whole run before any further push.

## Test cost notes

- A: one targeted UI run at the lockfile commit; mysql2 swap unprovable here, owner runs `bun run test:e2e-real -- mariadb-real` on a Docker host.
- B: real `claude` tests (`test:claude`, `test:claude:db`) once after the auth probe.
- C: one `ui` project Playwright run over the 17 specs named in its plan.
