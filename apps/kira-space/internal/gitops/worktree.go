package gitops

// WorktreeListArgs lives in gitclient/porcelain; this file holds the write-argv builders. Every worktreeAdd
// variant passes an explicit commit-ish and `--` before the path: bare DWIM would silently create a branch
// named after the path's basename.

// WorktreeAddExistingBranchArgs builds `git worktree add -- <path> <branch>` ("existingBranch" mode); the
// explicit commit-ish stops git guessing, and `--` guards a path starting with `-`.
func WorktreeAddExistingBranchArgs(path, branch string) []string {
	return []string{"worktree", "add", "--", path, branch}
}

// WorktreeAddNewBranchArgs builds `git worktree add -b <branch> -- <path> <startPoint>` —
// "newBranch" mode. startPoint is always explicit: never omitted to let git DWIM one from the
// path's basename.
func WorktreeAddNewBranchArgs(path, branch, startPoint string) []string {
	return []string{"worktree", "add", "-b", branch, "--", path, startPoint}
}

// WorktreeAddDetachArgs builds `git worktree add --detach -- <path> <commitish>` — "detach" mode:
// no branch at all, an explicit commit-ish (a sha, a tag, or any other resolvable target).
func WorktreeAddDetachArgs(path, commitish string) []string {
	return []string{"worktree", "add", "--detach", "--", path, commitish}
}

// WorktreeRemoveArgs builds `git worktree remove [--force] <path>` (no `--` exists for this subcommand).
// force is the dirty route, gated by gitsession's re-checked confirmation token (prepareWorktreeRemove);
// the unconditional blockers (main, current, open in another window, locked) have no force route.
func WorktreeRemoveArgs(path string, force bool) []string {
	if force {
		return []string{"worktree", "remove", "--force", path}
	}
	return []string{"worktree", "remove", path}
}
