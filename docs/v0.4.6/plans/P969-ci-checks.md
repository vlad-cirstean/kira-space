# P969 input: checks removed from the git hooks

All of these must run in CI after P969. Coverage read in `.github/workflows/pr.yml` on 2026-12-24.
`pr.yml` runs on a PR to `main` and on manual dispatch. Locally they run in `bun run check:phase`.

## Already in `pr.yml`

| Removed from hooks | Job and step |
|---|---|
| Rule checks `conventions`, `docs` (pre-commit) | checks (Linux): `bun run lint` |
| Rule checks `docs`, `theme-classes`, `tokens`, `ade-colours`, `class-conflicts`, `ui-primitives`, `shortcuts`, `copy`, `catalog`, `prompts` (pre-push) | checks (Linux): `bun run lint` |
| golangci-lint, root module | checks (macOS): `bun run lint:go`; partial, see below |
| Go tests | go shards, go-containers, checks (macOS) |
| Go dead code | checks (Linux): `bun run lint:dead:go` |
| TS dead code (knip) | checks (Linux): `bun run lint:dead` |
| Circular imports | checks (Linux): `bun run lint:cycles` |
| Licences | checks (Linux): `bun run lint:licenses` |
| Rule checks `conventions`, `deps`, `skips` (pre-push) | checks (Linux): `bun run lint` |
| Duplication (pre-push) | checks (Linux): `bun run lint:dup` |

## Missing, to add

| Removed from hooks | Note |
|---|---|
| Crate rules (`lint:crates`, pre-push) | no workflow and no `bun run lint` member runs it |
| cargo-shear (pre-push) | no workflow runs cargo |
| clippy | no workflow runs cargo |
| Rust tests | no workflow runs cargo |
| Generated wire code (flatc, `genwire -check`) | `cmd/genwire` Go tests do not compare the committed output |
| golangci-lint, nested module `apps/kira-space/tests/claude` | root `golangci-lint` stops at the nested `go.mod`; lint only, never its tests |

## Partial

- golangci-lint runs on macOS only, so files with a `linux` build tag are not linted in CI.
- `conventions` has one rule over the staged file list ("commit harness changes alone",
  `scripts/checks/specLock.ts`). A CI checkout stages nothing, and no hook runs it at commit now.
  P969 decides: compare over the PR's commits, or drop the rule.

## Kept in the hooks, CI coverage

- Rust format and `cargo check`: not in CI, no workflow runs cargo. P969 adds them (clippy covers the compile).
- gofmt: `lint:go` in checks (macOS) runs the `gofmt` formatter on the root module. The nested module and
  `linux`-tagged files are not covered.
- `go build` (checks (macOS)) and typecheck (checks (Linux)): in CI.
