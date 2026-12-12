# Review 1 result (v0.3.35)

- R1-01 fixed: `gitRebaseTarget` in `execcmd/git.go`. HEAD, `@`, and `~ ^ @ { :` spellings refused; an object-id-like target (UPSTREAM or `--onto`) is Destructive, so it asks. Tests: execcmd rebase cases, `TestGitExecRebase` (sha asks, `HEAD~1` refused).
- R1-02 fixed: `runPlanned` prepends `-c rebase.updateRefs=false -c rebase.rebaseMerges=false` for `GitRebase`. Test: configured updateRefs leaves a sibling branch alone.
- R1-03 skipped, documented default (band threshold 10 is owner-pending).
- R1-04 fixed: `gateRebase` applies adopted/shared/reserved checks to `--continue/--skip`; `--abort` stays open.
- R1-05 fixed: `dropStaleAgentRebase` at the gate for mode forms compares the remembered target's tip with git's onto and drops on mismatch or no rebase; a completed start form also clears it. Test: terminal abort then terminal rebase onto another branch.
- R1-06 fixed: `applyBaseChoice` in `base.go` is the shared write core; `SetBranchBase` and `recordAgentBase` keep only their preconditions and verify hook.
- R1-07 fixed: `countKinds` in `activity.ts` used by `agentsSummary` and `AdeAllSessions`; tooltip keeps unseen like the page.

Checks: Go `execcmd` and `flows/adeflow` (TestGitExec*, TestStateBranchBase) pass; vet, typecheck:web, biome, lint:dup, knip, lint:dead:go, lint:skips, lint:deps within baseline; UI specs status-agents and ade-v2-session-status pass.
