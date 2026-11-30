# Full non-UI run (chapter v0.3.27)

Start HEAD eb6d84b56. Linux box, no Docker daemon: real-container adapter tests skip or run their
no-daemon path inside `go test`. Complete suite, UI suites, `test:claude*`, `e2e-real`, site Playwright not run.

## Commands and results

- `bun run typecheck`: pass (all 10 projects, astro check 0 errors).
- `bun run lint` (biome + lint:rules): exit 0 after fixes below. First run had 4 biome warnings.
- `bun run lint:go`: 0 issues. `bun run lint:dead` (knip): clean.
- `bun run test:unit` (app unit, packages incl. `packages/theme`, scripts, site scripts): 2414 pass, 0 fail, 199 files.
- `go test ./...`: first run 1 fail (below); after fix 150 packages ok, 0 fail.
- `bun run test:flows` (`-p 1`): all flow packages and `flowharness` ok.

## Findings

1. Biome warnings (unused imports in `studio/bridge/index.ts`, `studio/state/tabKinds.ts`,
   `tests/ui/studio/proof-window.spec.ts`; descending specificity in `P763-tiers-mockup.html`).
   Fixed in fc48c63bf.
2. `TestDetailsStateFile` (`flows/adeflow`) flaky, about 1 in 15 under load. Root cause:
   `fileservice.Pending.Commit` did `Lstat` after the rename, so a write landing in between
   (agent edit racing the Kira state.yaml write) was recorded as the accepted size/version. Submit then
   saw the file as unchanged and never restored it. Fix: stat the temp file before the rename (same
   inode), daddb962b. 60 consecutive reruns pass; full `go test ./...` and `test:flows` rerun green
   (fix touched shared `internal/fileservice`).

## Not run

Playwright `ui`/`visual`/`ui-timing`/screenshots (PR CI), `test:claude*`, `test:go:containers` real
engines and complete suite (no Docker daemon), `e2e-real`, site Playwright.
