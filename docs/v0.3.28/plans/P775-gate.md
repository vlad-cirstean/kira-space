# P775 parity gate

Each row: branch tool behaviour, replacement test, status. All replacements ran green on this tree
(`go test ./apps/kira-space/internal/flows/adeflow -run TestGitExec`, UI spec `ade-v2-git-exec`, real
claude `TestAdeGitExec`). Deletion starts after this commit.

Flow tests live in `flows/adeflow/gitexec_test.go` and `gitexecgate_test.go`, contract `ade-git-exec`.

| Behaviour (old test) | Replacement | Status |
|---|---|---|
| Create branch and worktree, row adopted (`TestBranchRequest` two repos at once) | `TestGitExec/worktree add names the draft row and adopts the folder` | green |
| Two repos | `TestGitExecGate/a repo off the task is refused until it is declared` (web row added through its own worktree add) | green |
| One repo fails, unregistered refused | `TestGitExec/refusals` (folder outside any registered repo refused) | green |
| Registered repo added | `TestGitExecGate/a repo off the task is refused until it is declared` (declare, then add) | green |
| Repeat call idempotent | `TestGitExecGate/second worktree add on the same branch is refused by git and leaves the row` | green |
| Agent base, base stacks, bad base, two bases | `TestGitExecBase` (start point sets the base, start on another row stacks, unknown start refused) | green |
| User draft base wins | `TestGitExecDraftBaseWins` | green |
| Existing branch | `TestGitExecGate/worktree add of an existing branch` | green |
| Stop session abandons | no pending request exists; `TestGitExecGate/worktree add runs unasked and adds no approval item` | green |
| Script step names branch | unchanged path, test kept (moved out of the deleted file in the deletion commit) | kept |
| Twenty created | `TestGitExecTwenty` | green |
| Survives clock advance | dropped: no timer in the git path | dropped |
| Rename branch, row follows | `TestGitExec/branch -m renames the row`, `TestGitExecGate/branch -m keeps the upstream ...` (push, push --delete) | green |
| Local rename drops tracking | same subtest: git keeps the upstream config, asserted | green |
| Deny | `TestGitExecGate/a destructive command asks and a denial runs nothing` | green |
| main refused | `TestGitExecGate/main is reserved` | green |
| Sandboxed run keeps name | `TestGitExecRunHoldsRow` (sandboxed run, rename, switch, fetch, push refused) | green |
| Mismatch reported, re-point | `TestGitExec/switch -c moves the row and keeps the folder`, `TestGitExecExternalChange/switch in a terminal re-points the row` | green |
| Switch folder | same subtests (row keeps its folder) | green |
| Refused cases, other session open | `TestGitExecSwitchRefusals`, `TestGitExecRunHoldsRow` | green |
| Adopt branch held by another task (17 subtests) | dropped by owner: git refuses a branch checked out elsewhere. `TestGitExecGate/a branch on another task is not yours` | dropped |
| Merge of concurrent calls | dropped (no queue). `TestGitExecGate/concurrent worktree adds serialize` | green |
| Multi worktree (5) | `TestGitExecMultiWorktree` | green |
| Setup wait | `TestGitExecWaitsForSetup` | green |
| Call wait, owner end withdraws | dropped: exec approval wait covered by `TestExecTool` | dropped |
| Agent branch create no prompt | `TestGitExecGate/worktree add runs unasked and adds no approval item` | green |
| External change | `TestGitExecExternalChange/switch in a terminal re-points the row`, `.../a detached folder keeps the row and shows the mismatch` | green |
| Branch deleted externally | `TestGitExecExternalChange/branch deleted outside Kira flags the row` | green |
| History rewrite refused | `TestGitExecGate/history rewrites are refused and never ask` (reset, rebase, push --force, --amend, branch -f) | green |
| Credential refused | same subtest (`git config`) | green |
| Main checkout read-only | `TestGitExec/refusals` (switch -c in the main checkout) | green |
| Ops log "mcp state" row | `TestGitExecGate/worktree add runs unasked ...` asserts the spawn's op row. The `exec` op row waits for P773's op kind (`exec` is not a valid op kind before it) | green, see deviation |
| Phone approvals | `TestGitExecApprovalItem` (exec.run item, git target) | green |
| Real claude | `tests/claude` `TestAdeGitExec` | green |
| UI: mismatch chip, checked-out line, missing tag, approval card | `tests/ui/ade-v2-git-exec.spec.ts` (4) | green |

Rows that edit a kept test (state tool errors, state file, archive while a request is live, mobile
approvals, UI specs naming the branch kind) change in the deletion commits that remove what they
reference.
