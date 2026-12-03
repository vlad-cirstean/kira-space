# Chapter full non-UI run

Suites, all green after fixes:
- `bun run lint` (biome + lint:rules, N1-N21): pass.
- `bun run lint:go`: 0 issues. `go build ./...`, `go vet ./...`: clean.
- `bun run lint:dead` (knip): pass.
- `bun run typecheck` (all 10 projects incl. site astro check): pass.
- `bun run test:unit`: 1994 pass, 0 fail.
- `go test ./...`: pass (all modules in root; nested `tests/claude` out of scope).
- `bun run test:flows`: pass.
- `go-test-split --check`, `verify:packaging`: pass after fix.

Failures and fixes:
- `verify:packaging`: `scripts/install.sh` lost its `# kira-install-contract: 2` line 2 marker in the comment sweep. Restored.
- Biome: 20 warnings (16 unused imports in `frontend/src/bridge/index.ts`, 1 in `e2e-settings-db.spec.ts`, 3 `noDescendingSpecificity` in `slickTheme.css`). Removed imports; moved the hover-background rule to file end (cascade-neutral).

Not run (environment): Docker daemon down, so container adapter and Docker flow tests skip. `site:build` needs gitignored screenshots from the `screenshots` UI suite (`Missing screenshot framed/build-start-board.webp`); site Playwright out of scope.
