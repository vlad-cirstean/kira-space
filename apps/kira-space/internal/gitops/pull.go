package gitops

// MergeFFOnlyArgs builds `git merge --ff-only <upstream>`, pull's ff-only phase; a diverged branch
// fails fast (NonFastForward).
func MergeFFOnlyArgs(upstream string) []string {
	return []string{"merge", "--ff-only", upstream}
}

// MergeArgs builds `git merge --no-edit <upstream>`, pull's merge phase; there is no commit-message
// editor.
func MergeArgs(upstream string) []string {
	return []string{"merge", "--no-edit", upstream}
}

// RebaseArgs builds `git rebase <upstream>`, with --rebase-merges when set (resolved at preflight);
// a conflict shows the in-progress banner with Abort only.
func RebaseArgs(upstream string, rebaseMerges bool) []string {
	if rebaseMerges {
		return []string{"rebase", "--rebase-merges", upstream}
	}
	return []string{"rebase", upstream}
}
