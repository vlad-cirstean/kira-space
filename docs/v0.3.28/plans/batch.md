# Batches

Owner request: up to 3 phases at once, each its own stream (own worktree, Opus plan, Sonnet implementer).
Landing: rebase each stream onto `chapter/v0.3.28` once implemented and verified; conflicts only in the
listed shared files, anything else stops the landing.

## Batch A

| Stream | Phase | Owns |
|--------|-------|------|
| A | P770 task list borders | `ade/v2/plan/taskGrid.ts`, `AdeTaskCard.vue`, `AdeDayBand.vue`, `studio/project/TreeRow.vue`, `packages/theme/src/{colour,bandClasses}.ts`, their UI specs |
| B | P771 CLI registry and rules | `internal/execcmd/`, `internal/dbmcp/exec_*`, `internal/apiaccess/`, Settings panes for exec, migration `0116+` |
| C | P772 git slimming | `internal/git*`, `bridge/git*`, `packages/git-{ui,core,ipc}`, `frontend/src/{repo,views/repo}`, git flow tests and contracts |

Shared files (additive hunks, rebase cleanly): `docs/ARCHITECTURE.md` (own sections), `packages/theme/src/i18n/en.json`
(distinct keys), `docs/v0.3.28/SPEC.md` (the orchestrator writes rows). No ordering dependency between the
streams: P770 touches ADE task list and Studio tree only; P772 touches the git module only; P771 touches
the exec tool and its settings only (P769 is already in the base).

## Batch B (starts when P771 has landed)

| Stream | Phase | Owns |
|--------|-------|------|
| A | P773 remove kube and api_request | `internal/kubernetes/`, `dbmcp/{kube,api}_*`, Studio kubernetes module, kube tables, their tests |
| B | P774 docker and gh | `execcmd/{docker,gh}.go`, registry entries |
| C | P775 git through exec | `execcmd/git.go`, ADE branch tool (`ade/branch*.go`), reconcile step |

Shared files: the P771 registry list and `execcmd` tables (one additive entry per stream), `llmprompts`
registry and the tool-list budget (re-measured after each landing), `en.json`.
P776 (ops panel and Stop) and P777 (lease removal) take the next free stream slot.
