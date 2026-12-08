# v0.3.31

Chapter v0.3.31, branch `chapter/v0.3.31`, tag `v0.3.31`. First phase `P843` (highest phase in this chapter's line: `P837`, chapter v0.3.30 close). `P843` is used because the next chapter, v0.3.32, already holds `P838`-`P842` unreleased. Starts from `main` at v0.3.30 (`f4a76a6f0`).

Hotfix. One phase.

| # | Phase | Status |
|---|-------|--------|
| P843 | Stop denying Bash git for Space agents. v0.3.30 added Kira's own `Bash(git:*)` deny to every Space agent launch; it broke Kira. Remove it. | Done |

### P843 Result

Done. Commit `03bb85ab4`.

v0.3.30 added Kira's own `Bash(git:*)` deny to every Space agent launch (`bashGitDeny` in `apps/kira-space/internal/ade/runs.go`, `Launch.Deny` in `internal/agentcfg/prepare.go`), which broke Kira. Both removed. `TestSpaceRunSettings` and the OpenCode Space-launch settings test now assert no git deny. `docs/architecture/agents.md` and `config-files.md` updated.

Remains:
- `harness.SandboxDenies` unchanged (sandboxed runs only).
- Agent prompts in `internal/llmprompts/registry.go` still advise git only through exec. Advice only, left as is.
- Bash git is picked up late by the debounced repo reconcile (700ms) and the after-run reconcile. It skips exec approvals, exec rules and repo-declare gating. Intended.

Checks run: go vet, go test (`ade`, `flows/adeflow`, `flows/harnessflow`), lint:go, docs check. Not run: full lint, UI suites, real claude tests.
