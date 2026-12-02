# v0.3.28 code review, round 1 of 2

Base `4a9850e9f` (origin/main, v0.3.27). Head `d4a5adf45`. Scope: full chapter diff `4a9850e9f..d4a5adf45`
(376 commits, 1375 files), earlier review-round fixes included. Reviewer reports only; fixer acts.

Areas covered: Go exec (`dbmcp/exec_*`, `execcmd`, `execrules`, `bridge/dbmcp_exec.go`), git through exec
and reconcile (`ade/gitintercept.go`, `ade/reconcile.go`, `ade/holders.go`), storage migrations 0115-0121,
proof markdown (Go `proof/markdown.go`, `ProofMarkdown.vue`, `markdownRender.ts`), beautify libraries
(`studio/beautify.ts`), CLI probe merge (`cliprobe`), removals (kube module, api_request, lease, timeline,
cookie pane, dotenv, image registry, plan parsers, docshistory, mutation tooling, archived panel, git-ui
stacks/undo/cherry-pick/revert/reset), frontend exec settings and approvals, flow tests for exec and git.
Generated files, lockfiles and contract JSON skipped.

Ranked most severe first.

## F1 (important) kubectl Secret values reach the agent unredacted on a non-zero exit

`apps/kira-space/internal/dbmcp/exec_tools.go:503`: `if r.redact && out.ExitCode == 0 { RedactSecrets }`.
A non-zero exit skips redaction, and `build` (`:536`) returns `out.Stdout` verbatim.

Scenario: agent sends `kubectl get secret db-creds missing-one -n prod --context x -o json` (allowed form,
`Secrets=true`, `redact=true`). kubectl prints the found Secret as a JSON List on stdout, writes
`Error from server (NotFound)` on stderr and exits 1. Stdout holds `data` in clear; the agent gets it. Same
for a partial RBAC failure across namespaces. The stopped-run path (`stoppedOutput`, `:551`) already fails
closed; the exit path does not. Fix direction: when `r.redact`, redact whatever stdout holds regardless of
exit code, and withhold stdout when it does not parse. Add a flow case with one missing name
(`flows/dbmcpflow/exec_kube_test.go` has no non-zero secret case).

## F2 (important) `git push --delete` skips the reserved-branch check

`apps/kira-space/internal/ade/gitintercept.go:449-466`. `gateDelete` checks reserved names only for
`p.cmd.Names`. `execcmd/git.go:1089-1095` sets only `g.Branch` for `push --delete`; `Names` stays nil (only
`gitBranchDelete` :707 and `gitTag` :799 set it). The extra `GitPushDelete` block (:462) checks another
task's live row, not `reservedBranchText`.

Scenario: from the main checkout (`siteMain` allows `GitPushDelete`, :269) or the task's worktree, agent
runs `git push --delete origin main` or an integration branch. Nothing refuses it; the rules default for git
destructive decides (ask or allow). `git push origin x:main` is refused as "never pushed to" (`gateRemote`
:583-591), so the delete path is the one hole. Fix: run `reservedBranchText` on `p.cmd.Branch` for
`GitPushDelete`; add the case to `flows/adeflow/gitexecgate_test.go`.

## F3 (important) `> FILE` is accepted, shown and counted as write for git and curl, then dropped

`execcmd.Run` (`execcmd/run.go:63-93`) is the only writer of a redirect and runs only from `execRun.spawn`
(kubectl, docker, gh, outside). `execRun.git` (`dbmcp/exec_git.go:85,122`) passes `Stages[0][0].Argv` to
`GitExec.RunGit`, which has no redirect parameter. `execRun.curl` (`dbmcp/exec_http.go:117-167`) sends through
`API.Send` and never reads `Redirs`. Caller search: `Redirs` in `dbmcp` appears only at
`exec_tools.go:230` (`writesFile` for the Secret check).

Scenario: agent sends `git log --oneline > log.txt` or `curl https://api.x/y > out.json` with effect write.
Parse and Classify accept it (`classify.go:78-81` raises the effect to write), the card shows the redirect,
the file is never written, and stdout comes back to the agent. Tool text (`llmprompts/registry.go:882`) says
`> FILE` writes stdout to a file. Fix: refuse a redirect for git and curl in `execArgFit` (or implement it);
add a flow assertion either way.

## F4 (important) `outsideSubset` turns an exec deny rule into a prompt for a registered binary

`dbmcp/exec_tools.go:190-207` falls back to `execcmd.Outside` for any escapable grammar refusal;
`execRun.outside` (`:460-481`) checks only `execUnknown`, never `r.decide` and never the docker context check.

Scenario: owner sets `deny kubectl * on prod-*` (or a docker context deny). Agent sends
`kubectl delete pod web --context prod-1 --cascade=orphan` (flag outside the table, escapable refusal) with
`outsideSubset: true`. Kira raises the raw "Unclassified command" card instead of refusing; one approval
runs a command the owner's rule denies. ARCHITECTURE "Rule model" says deny beats allow and ask; the outside
path is not mentioned as an exception. Fix direction: for a registered binary on the outside path, read
the target lexically (`--context`, `-R`, docker `--context`) and apply deny rules (an unreadable target with
any deny rule for the tool refuses), or refuse outsideSubset for a binary with deny rules. Owner decision if
the bypass is intended; then document it.

## F5 (important) git exec ignores `confirm`

`dbmcp/exec_git.go:100`: the card is raised only on `r.plan.Prompt || d.Action != Allow`; `r.confirm` is
never read. kubectl (`exec_tools.go:401`), cli (`exec_cli.go:79`) and curl (`exec_http.go:89`) all add
`|| r.confirm != ""`. The git-only schema (`exec_tools.go:110-113`) keeps `confirm`, and ARCHITECTURE:3321
says a non-empty `confirm` forces the card on `exec`.

Scenario: git write default is allow. Agent sends `git push origin feat/x` with
`confirm: "pushes to the shared remote; check first"`. No card; the push runs. Fix: same condition as the
other paths, and pass `policyAsks` so `ask` sets `ApprovalReasonConfirm`.

## F6 (important) every successful git exec, reads included, runs a full reconcile pass with one inventory spawn per row

`ade/gitintercept.go:85-87` calls `reconcileAfterGit` for any exit 0, whatever `p.cmd.Op`.
`reconcileRepo` (`ade/reconcile.go:131-139`) walks every live `mine` row of the repo; `reconcileRow` takes
each task lock and calls `lockedInventory` (`:184`), one `BranchInventory` spawn (`gitsession/queuefacts.go:26`,
for-each-ref plus rebasing-worktree probes) under the repo mutex per row. Planning already spends one
inventory in `PlanGit` and two in `RunGit` (`planGit` twice via `attachCache`).

Scenario: repo with 20 live rows; an agent loop of `git status` / `git diff` / `git log` calls. Each read adds
20 inventory spawns and 20 repo-mutex round trips, serialising against other tasks' git writes. A read
verb cannot move a ref or HEAD. Fix: skip reconcile for `GitRead`; read the inventory once per pass and
re-read only for a row that actually changes.

## F7 (important) gate test passes on git's own failure, so it does not prove the Kira gate

`flows/adeflow/gitexecgate_test.go:177-181` ("a branch on another task is not yours") accepts
`"exitCode":128` or `"exitCode":1` as a refusal. `branch -D feat/theirs` and `worktree add ... feat/theirs`
fail in git itself, since `feat/theirs` is checked out in the other task's worktree. Remove `gateDelete`'s
other-task loop (`gitintercept.go:456-460`) or `gateWorktreeAdd`'s check (:524-526) and the test still
passes. The `"exitCode":1` substring also matches 128. Fix: assert `bad` and the refusal text for each
command, and add a case git itself would allow (another task's branch not checked out anywhere).

## F8 (nit) several redirects: card shows all, only the last is written

`execcmd/run.go:64-67` keeps only the last redirect; `parse.go:127-133` accepts any number and the card
lists each. `cmd > a > b` truncates `a` in a shell; here `a` is untouched and the card claims both. Refuse
more than one redirect in `walker.call`.

## Areas found clean

- Parser (`execcmd/parse.go`): one statement, no expansion, forbidden wrappers, redirects confined to the
  worktree with symlinks resolved. `select`/`keep` (`selectq.go`): expression cap, `*` factor guard, heap
  watch, timeout.
- Credential rule: `Entry.PassEnv`/`SetEnv` hold no token names (`docker.go:110`, `gh.go:131-132`); gh
  `auth`/`config`, `@file` fields, graphql and repo-secret writes refused; no new credential reads under
  `githost/`, `issuetracker/`, `internal/docker`, `internal/harness/claude`.
- Rule model (`execrules/rules.go`) and migrations 0115-0121: old API rules map 1:1 (same effect names,
  same `hr.HTTP` refusal, method vocabulary), unreadable leaves fail closed.
- Proof markdown: Go refuses HTML, links, images and nested mermaid; frontend markdown-it `html:false` with
  link/image rules disabled; mermaid output sanitized. No XSS path found.
- Beautify (`jsonc-parser`, `htmlparser2`): validation before format, single-pass edit apply, depth guard.
- Frontend rules: every added or modified `.vue` is `<script setup lang="ts">` (generic ones included), no
  new scoped `<style>` (only `SlickGridHost.vue`, pre-existing), exec settings use the settings Pinia store,
  `useExecTools` TanStack query, shadcn-vue primitives.
- Removals: no live references left to `api_request`/`kube_read` (only migration notes and alias maps),
  lease, timeline pane, cookie pane, dotenv editor, image registry, plan parsers, docshistory, mutation
  tooling, `AdeArchivedPanel`, git-ui stacks/undo/cherry-pick/revert/reset (no orphan Go bridge methods).
  `createTerminalsStore` kept, as the P791 Result states (docker exec store is a second instance).
- Minor-bump legacy rule: not triggered (0.3.27 to 0.3.28 is a patch).
