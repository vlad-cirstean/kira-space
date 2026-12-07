# Chapter run (non-UI full run)

Base: `c87d2e535`. Docker daemon started by hand, images present, `KIRA_FLOW_DOCKER=require`, `CGO_ENABLED=1`.

| Command | Result |
|---|---|
| `bun run typecheck` | pass (22 s, astro check 0 errors) |
| `bun run lint` (biome, lint:rules, check-docs) | pass, check-docs 23 files 0 violations |
| `bun run lint:go` | 0 issues |
| `bun run lint:dead` | pass |
| `bun run lint:dup` | within baseline |
| `bun run dup:index --check` | fresh (30408 rows, 4520 flows); no refresh needed |
| `bun run test:unit` (incl. site/scripts) | 2075 pass, 0 fail, 203 files |
| `bun run test:go:containers` | pass, 14 ok (173 s) |
| `test:go:rest` shards adeflow1, adeflow2 | pass |
| `test:go:rest` shard other | 1 failure, then pass (below) |
| `bun run test:flows` | pass, 29 ok, 0 skip (12 min) |
| `bun run test:flows:complete` | pass, 29 ok (20 min 44 s) |

Skipped by design: Playwright UI suites, real-claude tests.

## Failures

- `ade` `TestRunEngine_eachRepoAutoAdvanceApprovalAndStepDone`: `timed out waiting for one/api in done` in first `rest/other` run (package took 107 s vs 54 s normal, host loaded). Lone rerun `-count=5` pass; full package pass; `rest/other` rerun pass; 8-busy-loop repro `-count=10` pass. Not reproducible, no code change.

Fixes committed: none.
