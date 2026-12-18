# v0.4.0

Chapter v0.4.0 (minor bump), branch `chapter/v0.4.0`, tag `v0.4.0`. First phase `P916` (highest phase: `P915`, chapter
v0.3.40 close). Starts from `main` at v0.3.40 (`c2039bf02`).

Owner requests 2026-12-18: (1) passive git tracking now covers what the `state` tool's git actions do, so remove
those actions and detect the base branch in Kira; (2) one cleanup phase dropping legacy and migration code
(`CLAUDE.md` "Minor bumps drop legacy code"). Analysis: Opus report 2026-12-18 (scratch, not in the repo); decisions below are
its recommended defaults, accepted by the owner except where a row says otherwise.

Decisions (owner, 2026-12-18):
- Remove from the `state` tool: `branch.switch`, `branch.rename`, `branch.base`, `repo.declare`, `worktree.add`,
  `worktree.remove`. Keep `operation.cancel` and the step, timeline and message actions. Keep `TaskBoard.DeclareRepos`;
  `agent.spawn {repo}` auto-declares a registered repo. A call to a removed action returns an `invalid` item with a fix.
- Kira detects the base branch itself, in order: the change request's base ref; the ancestry guess (`inferBase`) re-run on
  every pass while the row's base is inferred; the branch reflog "Created from X" at adoption (bases outside main and the
  task's rows); the owner edits it in the UI. Ambiguity keeps the previous base. The planner shows a failing case before
  keeping any removed action.
- Passive tracking archives a row when its worktree is gone and its branch is merged or deleted (no `branchMissing`
  limbo); on a missed row lookup reconcile runs once synchronously and retries; the merge prompt uses Bash
  `git worktree add`.
- Check first whether `git worktree add` and `remove` work for a sandboxed agent (main repo `.git` writable?); the sandbox
  must allow what git needs in the task's repo.
- Git prompt fragments become follow-only (IDs kept); `TestToolSchemaBudget` budgets go down; doc drift fixed
  (`ade.md:217`, `ade.md:206`, `agentmcp/space.go:130-131`, site `mcp-tools.md:40`); known open item P199 deleted.
- Added by owner 2026-12-18 (agent-friction audit; task manipulation stays out of scope: agents still cannot register
  repos, retitle or change `create_task`): git `exec` keeps only commands needing auth (P921); orchestrator and child
  agents set their own status and step state simply (P922); notes and handovers lose all review machinery (P923); dead
  `OneShot` code, false prompt texts, text caps (P924).
- Cleanup is ONE phase: legacy YAML workflow converter (`adeflow` `ConvertWorkflows`, `WorkflowToPlaybook`, step
  parser/types, marker `playbooks-v1.done`), DB migrations and every other path older than the previous minor's last
  patch per `docs/architecture/process-model.md` "Updates step one minor at a time", and any path an audit lists.

Streams (cap 3, per `docs/WORKING_AGREEMENT.md` "Streams"), each its own worktree; table order stays the phase order.
Dependencies: P917 after P916; P918 after P917; P919 after P918; P920 has none; P921 after P919 (schema and prompt
budgets); P922 after P921; P923 has none (task files); P924 after P922 (prompt texts). Stream A runs P916 to P919, then
P921, P922, P924 in order; stream B runs P920 then P923 alongside. Shared files (small, additive hunks): docs, `ade/reconcile.go` only in stream A.

Chapter end: last implementation phase, one non-UI full run with fixes plus review round 1 in parallel, review rounds 2
and 3 (3 rounds in total, owner 2026-12-18), close phase, PR. Owner 2026-12-17 (standing): close the chapter itself when its phases are
done, no approval step; continue without stopping to ask.

Owner rule 2026-12-11 (standing): after a chapter PR opens, also watch the post-merge workflows. Only a failed
release is fixed, in a new chapter with its own PR. Any other failing workflow goes to
`docs/architecture/known-open-items.md` for the next chapter.
Owner 2026-12-12 (standing): keep it simple; every plan weighs the simpler, more flexible solution first. Every
user-visible change ships on desktop and mobile; each plan names its phone surface and spec or says why none.

| # | Phase | Status |
|---|-------|--------|
| P916: Passive base detection | Kira detects a branch's base itself: change request base ref, `inferBase` re-run each pass while `base_inferred`, reflog "Created from X" at adoption, UI edit stays. Replaces `branch.base` (removed in P918). Covers rebase `--onto`, bases like `develop` or `release/*`, ambiguity keeps the previous base. Backend flow test plus UI spec on desktop and phone. | Done |
| P917: Tracking prerequisites | Reconcile runs once synchronously and retries on a missed row lookup (`pickMineRow`, `agentTarget`); passive archive of a row whose worktree is gone and whose branch is merged or deleted; check and fix (sandbox allows what git needs in the task's repo) that a sandboxed agent can run `git worktree add` and `remove` in Bash; merge prompt (`registry.go`) rewritten to Bash `git worktree add`. | Done |
| P918: Drop branch and repo actions | Remove `branch.switch`, `branch.rename`, `branch.base`, `repo.declare` from the `state` tool; `agent.spawn {repo}` auto-declares (`repo` and `worktree` both optional, default the caller's worktree); delete `space.rule.rebaseBase`; git prompt fragments follow-only with IDs kept; lower `TestToolSchemaBudget` budgets; fix tests. | Done |
| P919: Drop worktree actions | Remove `worktree.add` and `worktree.remove` from the `state` tool and their code (`statebookkeeping.go`, `reconcile.go` setup wait); harness helper replaces the roughly 30 flow-test fixture call sites; real `claude` rows and UI contracts move to Bash; fix doc drift (`ade.md:217`, `ade.md:206`, `space.go:130-131`, site `mcp-tools.md:40`). | Done |
| P920: Drop legacy code | Minor-bump cleanup: remove the legacy YAML workflow converter and step parser/types (`ConvertWorkflows`, `WorkflowToPlaybook`, marker `playbooks-v1.done`), DB migrations and every migration or backward-compat path older than the previous minor's last patch (audit lists them; plan cites `codegraph_explore` hits), plus the tests and docs that covered them. | Done |
| P921: Git exec keeps auth-only commands | `exec` keeps only git commands that need auth (fetch, pull, push, clone, ls-remote and kin; used in Docker where the sandbox holds no credentials). Local commands go to Bash; code, schema (inputs, confirm, review), prompt fragments and approvals for them are deleted. Flags pass through; no refusal of a declared `effect`. Lower `TestToolSchemaBudget` and prompt budgets; fix tests, contracts, docs. | Done |
| P922: Simple agent status and step actions | Orchestrator and child or step agents may call `status.set`, `step.enter`, `step.goto`, `step.decide`, `workflow.pick` and finish as failed; an agent controls only its own status. Status is a visual indicator: `reason` optional, over-long text truncated with a note instead of refused, actor recorded on each event. Desktop and phone surfaces follow. | Pending |
| P923: Drop task file review | Notes and handovers have no reviewer: delete hold and reject (`taskfiles.Decide` path), `reviewDetailsEdits` and `rejectStaleDrafts` settings, review UI, auto-accept and `UndoAccept` machinery; writes land and keep who wrote what. Re-check `reviewTaskWrites` afterwards. Desktop and phone. | Done |
| P924: Agent friction leftovers | Delete dead `OneShot` finish code (`agentmcp/mcp.go`, `persist.go`); fix false prompt texts (`registry.go:581`, `timeline.go:277`, rebase and merge "through exec", `ade.md:206` `sandbox?`); raise text caps. Keeps: restart caps, one orchestrator per task, `stepAgentsSpawn`, sandbox choice, folder caps, model and effort checks, 100-child cap. | Pending |
| P925: Close the chapter | Per root `CLAUDE.md` "Closing a chapter": mark this row Done and write its Result, append the `<!-- chapter v0.4.0 -->` history block, `git rm -r docs/v0.4.0/`, push, open the PR. Done by one Sonnet implementer, no plan. | Pending |

### P916 Result

Kira follows a row's base from git. `base_inferred` now means "Kira follows this base until someone sets one": set for every row created without a chosen base (task create, add repo, add existing branch, replacement drafts, agent-declared repos, adoption), main included; migration `0141_p916_base_follow` flags existing unchosen rows. `insertTaskBranch` writes the flag. Any explicit set (Change base, draft base, `state branch.base`) clears it and no source touches the base again.

Sources, strongest first: open change request base ref (cache only, `entry.CachedBranchChangeRequest`); closest candidate by `pickBase` (`ade/basepick.go`) re-run by `followBases` (`ade/basefollow.go`, a step of `reconcileRepo` after `placeWorktrees`) only when the row's tip or base moved (memo `tracking.baseSeen`); branch reflog `Created from X` at adoption (`RepoEntry.BranchCreatedFrom`, `porcelain.CreatedFromArgs`/`ParseCreatedFrom`) and when a followed row switches branch. A move writes one `agentReconcile` op row and dirties `state.yaml`. `recordCRTransitions` schedules a pass so a new or retargeted change request is picked up. `MainRefIn` reads main from the lean snapshot, so a pass after a ref move spawns no refs snapshot. `startBase` reports whether git named a branch.

Deviation from the plan: `pickBase` breaks a distance tie by preferring candidates the tip contains (`ahead == 0`). Without it a row rebased back onto main from a sibling row stays on the sibling (both are one commit behind), which the plan's own first flow case needs. Candidates carry `ahead` beside `behind`; any remaining tie keeps the current base. `followBases` resets the pass's live rows after a write instead of `snap.moved()`: a base write moves no ref.

Phone: the `phone-branch-inferred` tag reads "Base {base}, inferred" (`mobile.plan.baseInferred.label`, wire `base` added to `PhoneBranch`); desktop panel unchanged. The wire hides the flag for a main base. `passive-git.spec.ts` (phone) follows the new text. `openPanel` moved to `support/adeV2.ts` as `openBranchPanel` (shared by both passive specs).

Tests: flow `TestPassiveBase` (contract `ade-passive-base`: rebase onto a row and back, start point outside the task, tie keeps the base, change request base and retarget, owner edit wins, draft base survives adoption); unit `TestPickBase`; UI `ade-v2-passive-base.spec.ts`; phone `passive-base.spec.ts`. `TestMigration0139BaseInferred` now stops before 0141. Docs: `ade.md` Rebase and Passive git tracking, `primitives.md` row. Limits kept in `ade.md`: a rebase `--onto` a branch that is neither main, the current base nor a task row keeps the previous base until a change request or an owner edit names it; an owner-set base stays after the agent rebases away.

### P917 Result

A missed agent row lookup flushes git once and retries. `rowMiss` (`ade/rowmiss.go`) is a typed miss that unwraps to `agentmcp.ToolError`, so agent text is unchanged. `reconcileOnMiss` wraps `SetAgentBase`, `SendMessage` and `LaunchAgent`: on a miss it runs one synchronous `reconcileRepo` (trigger `watch`) for the session's, task's, named repo's and named folder's repos, then retries once outside the task lock. Miss sites: `pickMineRow`, `resolveRepoRef` (task kind), `agentTarget`, `SendMessage` branch. `LaunchAgent` prep moved to `prepareLaunch` (gocognit).

A row whose worktree folder is gone leaves the task when its branch is deleted (no local or remote ref) or merged (tip is an ancestor of the main ref tip, of the local twin of the main ref, or of the row's base tip). `dropGoneRow` (`ade/gonerow.go`) runs from `followRow`; `pruneGone` runs after `placeWorktrees`. It skips Docker host tasks, rows with a `wtops` op in flight (`held`) and rows `editableRow` refuses. It detaches through `replacementDraft`/`DetachBranch`/`afterDetach` (extracted in `taskbranches.go`) with an `agentReconcile` op row. Memo `tracking.seen[seenGone]` skips git while tip, main and base are unchanged. Unmerged work stays; `branchMissing` still shows.

Layout: Kira's new worktrees are reserved under `TaskWorktreeRoot` (`worktreeDirFor` returns an absolute path; `freshWorktreePath` moved to `worktreedir.go`). Contracts regenerated; the diff is paths, `session.start` ordering and the new `ade-passive-git` keys `goneMerged`, `goneKept`. A sandboxed agent gets every task repo's git common dir for writes (`Places.GitRoots`/`Input.GitRoots`, `ResolvePolicy` probes each root and skips missing ones); `hooks` and `config` stay denied. Read-only sandboxes still cannot add or remove worktrees (`TestSandboxReadOnlyGitClosed`). The merge prompt now runs worktree add/remove and merge in Bash; only fetch and push use the `exec` tool. The sandbox note folds the task worktree folder into its `Worktree` string.

Test harness: `SettleFacts` (barrier through the session fact queue) and `App.OpenAgent` replace `waitAgentStarted` polling in the adeflow and mobileflow fixtures.

Tests: flow `TestPassiveGitWorktreeGone` (merged, deleted, unmerged keeps, busy waits, stacked child), `TestRowLookupFlush`, `TestGitExecMerge` (real `git worktree add`/`remove`), `TestSandboxReadOnlyGitClosed`, second-repo `GitCommon` check; UI `ade-v2-passive-git.spec.ts` (two gone-row cases); phone `passive-git.spec.ts` (one combined case); real `claude` `TestAdeSandbox*` and `TestAdeSandboxNetwork` (agent removes the worktree, commit survives). Docs: `ade.md`, `ade-agents.md`, `primitives.md`, `DEV_ENVIRONMENT.md` (network test text, Mac checklist item 13).

Deviations: the recorded-merge latch clause is dropped (`MergedAt` is being deleted in P920), so the merged verdict reads git only and also accepts the main ref's local twin (`MainRefIn` prefers `origin/main`). The busy-row flow case asserts only that the row stays while a session exists; the harness cannot clear the pending orchestrator restart that keeps `editableRow` refusing. Only the adeflow and mobileflow fixtures use `OpenAgent`. Unverified here: Mac Seatbelt behaviour for cross-repo worktrees (checklist item 13).

### P920 Result

Dropped the legacy YAML workflow converter and step parser/types, the details/proof migrator (`taskfiles.Migrator`, `ProofExporter`, `LegacyProofs`) and its marks, the legacy variable tab restore, and every other path older than v0.3.40 listed in `plans/P920.md`. Last group removed the 0109 upgrade latches: `recount_commits` (`RecountCommits`, `AdeBranchFactWrites.Recounted`, `board_facts.go` recount branch, the `MergedAt != nil && MergedTip == ""` fallback) and the "upgraded stacked row" flow case.

Migrations 0001-0139 squashed into baseline `0140_p920_baseline` earlier in the phase. Forward step `0142_p920_drop_legacy` drops table `task_files_migration` and column `ade_task_branches.recount_commits` (no index, trigger or view referenced it; modernc SQLite 3.4x supports `DROP COLUMN`). `testdata/schema.sql` and `kiraschema` regenerated. N7 baseline stays 140, so 0141 and 0142 are checked. Docs: `ade.md` merged-into-main bullet lost the 0109 text. No new test.

### P923 Result

Every agent write to a task file lands. Deleted: hold and reject (`taskfiles.Decide`, outcomes, causes, author and collision rules; `decide.go` is now `role.go` with `Role` and `Op` only), the `details.edit` and `proof.review` approvals (`ade/detailsmcp.go` pending path, `proof.Service.RaiseReview`, `RaisePendingReviews`, `AcceptEdit`, `RejectEdit`, `Revision.Token`), `UndoAccept` and `ade/undoaccept.go`, file `auto.accept` and `auto.undo` events, the `reviewDetailsEdits` and `rejectStaleDrafts` settings, `DiskChange.Pending`, `TaskProof.Pending`, the proof change panel, compare view and pending badge, and their i18n keys, specs and the `build-proof-compare` shot.

Kept: author in the handover and link `source` and `session_id`, proof link source and `task_files.accepted_by`; Kira-owned files restored; `task.create` approval and its `auto.accept` (cause `task.create`) with Undo; disk banner (Accept, Discard) without the pending state. A draft written for another step lands and the reply says so. Two agents writing one file: last write wins. Reply line is `accepted N, invalid N`. Proof edits go `ProofCache.Propose` then `Accept` in one transaction; `proof_sessions.pending_rev` is transient, `StepMeta.Diff` and `OriginOrdinal` stay, the `task_files.review` CHECK still allows `pending`.

`reviewTaskWrites` stays: `spaceWritable` still has callers (`stateGitTask`, `gitPrepare`, `DeclareRepos`, `RemoveWorktree`). Recheck once stream A lands.

Migration `0143_p923_drop_review` (data only): drops both settings, flips `pending` task files to `invalid`, deletes pending proof revisions, clears `pending_rev`, deletes `auto.undo` and file `auto.accept` events. Stream A may take 0143 as well; renumber on rebase if so.

Tests: flow `TestDetailsWritesLand` (contract `ade-details-rules`), `TestPhoneNoFileApproval` (`mobile-approvals`), proofflow rewritten (edits land, no approvals), adeflow `TestDetailsFiles`, `TestDetailsWatch*` follow; UI `ade-v2-details-rules.spec.ts` (no dialog, no auto-accept line, no Undo, outside-save banner), `studio/proof-window.spec.ts` (no change panel or compare), phone `approvals.spec.ts` (no card after a note edit). Dropped: unit `decide_test.go`, `detailsautoaccept`, `archive_details`, compare visual snapshot. Contracts regenerated, `proof-approve-stale`, `proof-pending`, `ade-auto-accept-undo` deleted. `lint:dup` baseline lowered; `deadgo`, `cycles`, `skips` unchanged. Ran: Go vet and the affected Go packages, typecheck, biome, `lint:rules`, `lint:dead`, `lint:dead:go`, `lint:cycles`, `lint:go`, desktop `ui` for the touched specs, phone `approvals` and `timeline`.

Deviation: backend groups 2 to 5 of the plan landed as one commit (they only compile together); frontend as one commit.

### P918 Result

`branch.switch`, `branch.rename`, `branch.base` and `repo.declare` are gone from `state` with their backend (`SwitchBranch`, `RenameBranch`, `SetAgentBase`, `recordAgentBase`, `agentbase.go`, `rowNotes`, `otherWorkOn`, `execcmd.GitSwitch` and `GitBranchRename`, `SpaceTools.DeclareRepos`). `removedStateActions` (`agentmcp/state.go`) answers each with `invalid` and a plain fix (git in Bash, Kira follows it; `agent.spawn {repo}` for `repo.declare`), no example call. `applyBaseChoice` shrank to the owner's Change base write.

`agent.spawn`: `repo` and `worktree` optional, both set refused. Neither: `callerRow` (the session's row, else the row holding its folder, else `rowMiss`). `repo` the task lacks but Kira has registered: `declareOnUse` (extracted from `stateRepo`, shared with it; `repoAddedNote` shared with `runGit`) adds a draft row before `reconcileOnMiss`, the reply carries the note; `pickMineRow` (moved to `spawn.go`, no `branch` param) takes the first draft row when the repo has no named row, `launchGate` names the branch and makes the worktree. Agents still cannot register repos. `space.rule.rebaseBase` deleted, `space.rule.gitBookkeeping` follow-only.

Budgets, all lowered: `TestToolSchemaBudget` run and session 351 to 283, session-spawn 387 to 318, orchestrator 881 to 813, orchestrator-child 507 to 439 (measured 281, 281, 316, 811, 437). `budget.tsv`: four action lines and `space.rule.rebaseBase` deleted; `headless.space.suffix` 344 to 267, `headless.space.instructions` 461 to 460, `ade.start.message` 845 to 768, `space.compact.reminder` 1042 to 965, `space.rule.gitBookkeeping` 144 to 143, `agent.spawn` line 146 to 139 (the "Reach it with message.send" clause is dropped from the line; the reply still says it). Goldens, en.json (`spaceRuleRebaseBase` deleted, `spaceRuleGitBookkeeping` retitled) and the `ade-automation` contract regenerated. Open item P199 deleted; P919 row lost its clause. Lint ratchets measured at or above baseline: nothing lowered.

Tests: new `TestPassiveBranchFollow` (watchers on; plain `git switch -c` and `branch -m` move the row; contract `ade-git-exec` `Board#followed`, `#renamed`), `TestAgentSpawnDefaultTarget`, `TestAgentSpawnDeclaresRepo` (contract `ade-kira-requests` `AdeTaskService.Board#spawnDeclared`), `TestStepAgentRemovedAction`; UI `ade-v2-git-exec.spec.ts` (Bash switch, Bash rename; rebased cases deleted, `ade-v2-passive-base.spec.ts` and the phone spec cover them), `ade-v2-kira-requests.spec.ts` (new row). Deleted: state switch, rename and base subtests, `TestStateSwitchNotes`, `TestBashRebaseBase`, `TestStateBranchBase`. No new phone spec: a declared row is an ordinary branch row, phones cannot spawn. Ran: the whole `adeflow` package, `agentmcp`, `llmprompts`, `execcmd`, `ade`, desktop `ade-v2-git-exec` and `ade-v2-kira-requests` (12 + 7 passed), Go vet, `lint:go`, `lint:dup`, `lint:dead`, `lint:dead:go`, `lint:cycles`, `lint:skips`, `lint:claude`, typecheck, biome. Real `claude` (Sonnet): `TestAdeGitExec`, `TestAdeAgentSpawn`, `TestAdeStartTask`, `TestAdeSession`, `TestAdeKiraRequest`, `TestAdeOrchestrator*`, `TestAdeSandbox*`, `TestAdePassiveGit`, `TestSmartScriptRun`, `TestSmartScriptResume`, `TestCompactReminder` and `test:claude:db` all pass; spend is small (smart script rows 0.02 USD each, the rest TUI sessions not counted).

Deviations: `TestPassiveBranchFollow` has no reserved-name case (`git switch main` in the task worktree fails, main is checked out in the repo); the first `TestRowLookupFlush` miss needs a named row on the task (the message path flushes only repos of named rows), so the test adds a warm row. Real `TestAdeGitExec` kept its assertion but its fixture now keeps a task row on `develop` (`AddExistingBranch`) because passive follow picks bases among the task's rows (P916 limit), not a bare `origin/develop`. Commits: the lint:go fixes (two single-case switches) landed inside the `test(ade): scope the declared-row spec` commit.

### P919 Result

`worktree.add` and `worktree.remove` are gone from `state`; both answer `invalid` with a fix naming Bash (`removedStateActions`). Deleted: `statebookkeeping.go`, `worktreeremove.go` (`callerCwd`, `inside` moved to `spawn.go`), `callwait.go` and the `CallWait` option (`waitText` moved to `taskcreate.go`), `adoptWorktree`, `awaitRowSetup`, `gitHint`, the `GitWorktreeAdd` exec branches and `execcmd.GitWorktreeAdd`, `SpaceTools.AddWorktree` and `RemoveWorktree` with their args and results, `opAgentWorktreeRemove` and its frontend op kind, plus helpers left unused (`capFirst`, `toolMessageOf`, `taskRepoRows`, five `brfixture` helpers). A worktree made in Bash is adopted by passive tracking; setup starts without a blocking wait.

Review gate moved: `attach` calls `spaceWritable`. A worktree added on a review task converts it when `reviewTaskWrites` is on, else waits in `Unattached` with the task as candidate (contract `ade-passive-git` `AdeTaskService.Board#reviewUnattached`, UI test in `ade-v2-passive-git.spec.ts`). `reviewTaskWrites` stays.

Budgets, all lowered, set to measured: `TestToolSchemaBudget` run 283 to 241, session 283 to 241, session-spawn 318 to 277, orchestrator 813 to 771, orchestrator-child 439 to 398. `gitScopeTokenBudget` 625 to 614. `budget.tsv`: two action lines deleted; suffix 194, instructions 387, `ade.start.message` 693, compact reminder 890, `space.rule.gitBookkeeping` 70, `space.rule.worktrees` 93. No lint baseline raised.

Tests: flow tests move to Bash through `gitWorktreeAdd` and `bashWorktree` (helpers take `repoDir`, not a repo handle); `TestStateWorktreeWaitsForSetup` and `DraftBaseWins` became `TestPassiveWorktree*`; `worktreeremove_test.go` is `userworktreeremove_test.go` with the user path only; new `TestOpsMcpChild` writes `record#mcp` and `record#child` through `agent.spawn` (nesting works). UI: `ade-v2-agent-ops`, `operations`, `ade-v2-passive-git`, `ade-v2-agent-multi-worktree`, `ade-v2-worktree-remove`, `ade-v2-git-exec` pass. Real `claude` on Sonnet (probe ok): `TestAdeStartTask`, `TestAdeOrchestrator`, `TestAdeOrchestratorRestart`, `TestAdeSandbox*`, `TestAdeGitExec`, `TestAdeMergePrompt`, `TestAdeAgentSpawn`, `TestAdePassiveGit` and `TestAgentTrial` pass; `claude -p` spend 0.15 USD for the row run, TUI not counted. Trial checklist counts a Bash `git worktree add` through `trialCall.kind()`. Phone: no change; it shows worktree unattached only as the existing need button.

Deviations: the start-task test prompt names the worktree path, since the start message that carries the folder is not sent there. `record#run` and `record#running` stay as orphan contract keys, out of scope. `ReportProgress` kept. A registered repo not on any task is adopted only once its watcher is open (the undeclared-repo test opens web with `Refresh`). `TestDetailsStateFile` starts an agent session first, since the state writer starts on agent activity, not on a raw git call. Disk cleanup of old `/tmp` build data was needed mid-run.

### P921 Result

exec git keeps `fetch`, `pull`, `push`, `push --delete`, `clone`, `ls-remote`, `remote show NAME`. Every other verb answers one Bash text (`git X runs locally: run it in Bash in your worktree; Kira follows it ...`); `remote` and `remote -v` are refused as local. Flags pass through: `gitVerbFlags` is only the card's table of known flags (now with `force` for fetch and push), other flags draw under one `options` field; unique long-flag abbreviations of known flags resolve (`--del`), stuck short clusters too (`-ud`). Deleted: `gitLocalVerbs`, `gitHasCreateFlag`, `gitBranchBookkeeping`, both local texts, `gitHistory`, `gitRemoteGuard`, `gitLease`, `LeaseRef`, `New`, `gitGrammar`, `gitVerbKeys`, `gitFlagText`, the `--ff-only` requirement, the effect check for git, `confirm`, `review` and `inputs` for git (git-scope schema drops all three; full scope answers `do not apply to git`). Refused always, non-escapable: `gitDeniedFlags` (`--upload-pack`, `--receive-pack`, `--exec`, `--repo`, `--config` everywhere; clone `-c`, `--template`, `--separate-git-dir`, `--reference`, `--reference-if-able`, `--bundle-uri`, `-u`; ls-remote `-u`), long flags by prefix, short flags in a cluster up to the first value letter (`b`, `o`, `j`). Values attach with `=`. `push origin +fix` and `fetch origin +ref` pass; a push `+refspec` adds a `note:` line (`GitCmd.PlusRef`). Clone passes its flags through `planClone`.

Merge grant: `mergeGrantOf`, `mergeFolder`, `gitPlanned.grant` and the grant half of `gitSiteForeign` gone (`repoOfDir` resolves the folder); `planGitCmd` folded into `planGit`; `mergeTarget` checks `until`. `Entry.NoReview` (git) feeds `bridge.ExecTool.Review`, the zod schema and `ExecToolSection.vue`; git shows no review switch.

Budgets, all lowered: `toolListTokenBudget` 4684 to 4659, `gitScopeTokenBudget` 614 to 449; `budget.tsv` `dbmcp.tool.exec.arg.effect` 68 to 66 (text `Verb's grammar group; > or >> is write. Lower refused, git exempt.`); `TestToolSchemaBudget` unchanged (state tool untouched). `lint:dup` baseline lowered (`family.event-bus` 27 to 26). No other baseline moved.

Tests: `TestParseGit` carries the pass and refusal tables; new `TestGitExecPassThrough` (adeflow; contract `ade-git-exec` `ApprovalsService.List#flagPush`); `TestGitExecConfirmAsks` deleted; `TestGitExecGate`, `TestGitExecRefusesRebase` texts updated; contracts `dbmcp-exec`, `dbmcp-exec-cli` regenerated (`review` field). UI: `ade-v2-git-exec` (new flag-card test), `e2e-settings-exec` (no git review switch) and `approvals-exec*` pass. Go: execcmd, dbmcp, ade, bridge, whole adeflow, dbmcpflow, mobileflow, llmprompts, agentmcp pass; go vet, lint:go, lint:dup, lint:dead, lint:dead:go, lint:cycles, lint:rules, lint:skips, typecheck and biome clean. Phone: no surface. Real `claude` on Sonnet (probe ok): ADE subset (`TestAdeGitExec`, `TestAdeMergePrompt`, `TestAdeSandbox*`, `TestAdeKiraRequest`), `test:claude:db` (1.20 USD), `test:claude:exec` bench (2.55 USD) and `test:claude:trial` (exec push accepted) pass.

Deviations: the tool description (`dbmcp.tool.exec`) stays as is: any added git hint broke its 141 character budget, and the git grammar `Note` says `Any flag passes`. The effect arg text was shortened to fit its budget.
