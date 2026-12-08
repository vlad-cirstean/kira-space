# v0.3.31

Chapter v0.3.31, branch `chapter/v0.3.31`, tag `v0.3.31`. First phase `P838` (highest phase: `P837`,
chapter v0.3.30 close). Starts from `main` at v0.3.30 (`f4a76a6f0`).

Owner request 2026-12-08: codebase-wide quality checks. Add the checks in one phase, run them, then fix
what they find in follow-up phases (split by finding group; rows added after the P838 findings, numbering
stays in table order). Phases run in table order unless the owner batches them.

| # | Phase | Status |
|---|-------|--------|
| P838 | Codebase check suite: add and run. One phase adds seven checks, each its own `bun run` script, wired into `lint:all` or CI per the plan's cost and network call, and runs them on the whole tree: (1) Go vulnerabilities (`govulncheck`, every Go module incl. nested `apps/*/tests/claude/` and `site/` if Go); (2) JS vulnerabilities (lockfile audit, all workspaces); (3) licences for Go and JS dependencies against the fully-open-source rule in `docs/WORKING_AGREEMENT.md` "Code and dependencies" (no dual-licensed community editions, no non-commercial tier, no gated features); (4) dependency boundaries (TS: dependency-cruiser rules from `docs/architecture/` layering and the G5 credential fence; Go: depguard or import-graph test); (5) import cycles (TS only; Go rejects them at compile time); (6) dead code (existing `knip` and golangci `unused` plus whole-program Go `deadcode`); (7) TODO/FIXME and test-skip guard (`test.skip`, `.fixme`, `t.Skip`, `.only`; the working agreement forbids skipping a test). New tools must be fully open source themselves. Network-dependent checks (vulnerability DBs) decide in the plan whether they run in PR CI only. Findings go to `plans/P838-findings.md`: counts per check, ranked fix groups with estimated size and risk, items needing an owner decision; existing violations get a ratcheting baseline (only lowers, like `lint:dup`) so new ones fail at once. No fixes in this phase beyond what a check needs to run. Plan `plans/P838.md`. | Not started |
