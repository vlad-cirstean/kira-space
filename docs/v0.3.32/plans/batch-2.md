# Batch 2: P842 Parts 7-11

Three streams, one worktree each, all off base commit `5bac273bf` (chapter branch head after Part 6). Each stream implements its Parts from `plans/P842.md` (section 4.1 owns the split; this file pins paths).

| Stream | Parts | Worktree | Branch |
|---|---|---|---|
| A | 7 | `.claude/worktrees/v0331-a` | `stream/v0331-a` |
| B | 8, then 10 | `.claude/worktrees/v0331-b` | `stream/v0331-b` |
| C | 9, then 11 | `.claude/worktrees/v0331-c` | `stream/v0331-c` |

Stream branches are local only. Pre-push allows only `main` and `chapter/*`.

## Ownership

Per `plans/P842.md` 4.1. `I` = `apps/kira-space/internal`, `A` = `apps/kira-space`.

| Owner | Files |
|---|---|
| A | `internal/runner/daemon/files*.go`, `watch*.go`, `I/hosts/hoststore/`, `I/taskfiles/store/store.go` |
| B | `internal/runner/daemon/git*.go`, `pack*.go`, `I/hosts/hostgit/`, `A/main.go`, `A/cmd/kira-runner/kiragit.go`, `internal/llmprompts` fragment |
| C | `I/hosts/` (record, store, manager), `I/hosts/dockerhost/`, `internal/docker/manager.go`, migration `0125`, `internal/runner/transport/procstdio*.go` |

## Shared files (additive hunks)

| File | Streams | Edits |
|---|---|---|
| `internal/runner/proto/messages.go` (`init()` registry) and `proto/hooks.go` type numbers (highest used 34) | A, B | A adds file/watch types, B adds git/pack/routed types; each takes a disjoint number range from the reserved blocks (32-63 files, 64-95 git; 33 and 34 are used by Part 6 Debug, so A starts at 35 or the plan's block if free, verify) |
| `internal/runner/daemon/conn.go` `control()` switch (op registry) | A, B | each adds its own cases |
| `internal/runner/client/conn.go` | A, B | each adds its own request methods |
| `scripts/checks/licensePolicy.json`, `NOTICES.md` | C | images section; A and B only if a dependency appears |
| `docs/architecture/runner.md` | A, B, C | each appends its own section |
| `docs/v0.3.32/SPEC.md` | A, B, C | each marks its rows Done and adds its Result sections; resolve by keeping all |
| `scripts/checks/baselines/*.json` | any | lower-only; rerun `--update` after rebase |

## Ordering

No ordering dependency between A, B and C. Inside B, Part 10 follows Part 8; inside C, Part 11 follows Part 9 (needs Part 5, landed).

## Landing

1. Each stream implemented and checked in its worktree.
2. Verify each against its plan with real greps and check runs.
3. Rebase A, then B, then C onto `chapter/v0.3.32`; conflicts only in the shared files above, anything else means an ownership error: stop.
4. Remove worktrees and stream branches.
5. Run all checks once on the combined tree (`lint:dup`, `lint:dead:go`, `lint:licenses`, `lint:deps`, `lint:skips`, `audit:go`, `lint:go`, runner tests with `-race`).
6. Push once.

## Test cost notes

- Real-container tests (Part 11) cannot run in this sandbox (no Docker); the owner runs them on a Docker host.
