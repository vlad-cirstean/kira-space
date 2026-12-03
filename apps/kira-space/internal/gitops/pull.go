package gitops

// MergeFFOnlyArgs builds `git merge --ff-only <upstream>`, pull's ff-only integrate phase: it fails fast (NonFastForward) on a diverged branch and does nothing else.
func MergeFFOnlyArgs(upstream string) []string {
	return []string{"merge", "--ff-only", upstream}
}

// MergeArgs builds `git merge --no-edit <upstream>`, pull's merge-strategy integrate phase. --no-edit always: v1 has no commit-message editor (as RevertArgs' --no-edit).
func MergeArgs(upstream string) []string {
	return []string{"merge", "--no-edit", upstream}
}

// RebaseArgs builds `git rebase <upstream>`, with --rebase-merges when rebaseMerges is set (resolved at preflight by gitpreflight.ResolveRebaseMerges). A conflict lands in
// the in-progress banner with Abort only; there is no interactive-rebase support.
func RebaseArgs(upstream string, rebaseMerges bool) []string {
	if rebaseMerges {
		return []string{"rebase", "--rebase-merges", upstream}
	}
	return []string{"rebase", upstream}
}
