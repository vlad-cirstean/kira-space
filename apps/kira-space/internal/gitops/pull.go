package gitops

// MergeFFOnlyArgs builds `git merge --ff-only <upstream>` — pull's integrate phase, ff-only
// strategy. Fails fast (NonFastForward) against a diverged branch rather than doing anything at
// all.
func MergeFFOnlyArgs(upstream string) []string {
	return []string{"merge", "--ff-only", upstream}
}

// MergeArgs builds `git merge --no-edit <upstream>` — pull's integrate phase, merge strategy.
// --no-edit always: v1 has no commit-message editor of its own (the same reasoning RevertArgs'
// own --no-edit states).
func MergeArgs(upstream string) []string {
	return []string{"merge", "--no-edit", upstream}
}

// RebaseArgs builds `git rebase <upstream>`, with --rebase-merges when rebaseMerges is set (resolved at
// preflight by gitpreflight.ResolveRebaseMerges): pull's rebase strategy. A conflict lands in the
// in-progress banner with Abort only; there is no interactive-rebase support.
func RebaseArgs(upstream string, rebaseMerges bool) []string {
	if rebaseMerges {
		return []string{"rebase", "--rebase-merges", upstream}
	}
	return []string{"rebase", upstream}
}
