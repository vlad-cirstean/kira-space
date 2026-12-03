package gitops

// Write-argv builders; WorktreeListArgs lives in gitclient/porcelain. Add variants pass an explicit
// commit-ish, else DWIM creates a branch named after the path.

// WorktreeAddExistingBranchArgs builds `git worktree add -- <path> <branch>`; `--` guards a path
// starting with `-`.
func WorktreeAddExistingBranchArgs(path, branch string) []string {
	return []string{"worktree", "add", "--", path, branch}
}

// WorktreeAddNewBranchArgs builds `git worktree add -b <branch> -- <path> <startPoint>`; startPoint
// is explicit, so git never DWIMs one.
func WorktreeAddNewBranchArgs(path, branch, startPoint string) []string {
	return []string{"worktree", "add", "-b", branch, "--", path, startPoint}
}

// WorktreeAddDetachArgs builds `git worktree add --detach -- <path> <commitish>`.
func WorktreeAddDetachArgs(path, commitish string) []string {
	return []string{"worktree", "add", "--detach", "--", path, commitish}
}

// WorktreeRemoveArgs builds `git worktree remove [--force] <path>`; force needs gitsession's
// re-checked confirmation token.
func WorktreeRemoveArgs(path string, force bool) []string {
	if force {
		return []string{"worktree", "remove", "--force", path}
	}
	return []string{"worktree", "remove", path}
}
