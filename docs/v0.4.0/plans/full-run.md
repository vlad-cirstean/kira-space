# v0.4.0 non-UI full run

Base: chapter tip `1cd114461`, worktree stream `v0400-t`.

| Command | Result |
|---|---|
| `go test ./...` | 1 failure (`TestFilesReadDuringWrite`), fixed; rerun pass |
| `go test -p 1` flows (`test:flows`) | pass |
| `bun run typecheck` | pass |
| `bun run lint` (biome, lint:rules) | pass |
| `bun run lint:go` | pass |
| `lint:dead`, `lint:dup`, `lint:dead:go`, `lint:cycles`, `lint:licenses`, `lint:skips`, `lint:deps` | pass |
| `audit:go`, `audit:js` | pass |
| `bun run test:unit` (all package tests) | pass |
| `bun site/scripts/check-docs.ts`, site `astro check` | pass |
| site `astro build` | fails: missing generated screenshot `framed/build-start-board.webp`; screenshots are an out-of-scope UI artifact (`bun run screenshots`) |
| Contracts drift | none: flow run left the tree clean |

## Failure found

`internal/runner/runnertest` `TestFilesReadDuringWrite` failed intermittently under load (`unsafe file: swap changed while opening`).

Root cause: `fileservice.opener` compares the leaf's lstat with the opened file; a concurrent atomic rename-write between the two surfaced as `ErrUnsafe`. Not caused by this chapter (`internal/runner` and `internal/fileservice` untouched since v0.3.33); a real race, reproduced 1 in 3 lone runs.

Fix `3bb032b2e`: a swap is now transient. `openFile` resolves again (up to 8 times) and only a persistent swap returns `ErrUnsafe`. Used by `Read` and `Open`.

Rerun: `go test ./internal/fileservice`, and `TestFilesReadDuringWrite -count=10` five times, all pass. Fix is local to `fileservice` read paths, so no second full run.
