// Package gitops builds git argv for the write path (checkout, branch, tag, revert), reads .git state files with their continue/abort/skip tables and classifies operation errors.
// It holds no policy: gitpreflight or gitsession decides whether to run a command, this shapes it.
package gitops

// SwitchArgs builds `git switch --no-guess <branch>`, plus --discard-changes when discard is true (never for an untracked block). Without --no-guess git silently creates
// a local branch tracking `origin/topic`; CheckoutPreflight.createsTracking offers that as a labelled choice.
func SwitchArgs(branch string, discard bool) []string {
	if discard {
		return []string{"switch", "--no-guess", "--discard-changes", branch}
	}
	return []string{"switch", "--no-guess", branch}
}

// SwitchDetachArgs builds `git switch --detach <target>` for a tag, a raw sha or an explicitly detached remote-tracking checkout. --no-guess is moot with --detach but kept so every `switch` carries it.
func SwitchDetachArgs(target string, discard bool) []string {
	if discard {
		return []string{"switch", "--no-guess", "--discard-changes", "--detach", target}
	}
	return []string{"switch", "--no-guess", "--detach", target}
}

// DetachHeadArgs builds `git switch --detach`: leave the current branch for the commit it points
// at. It never touches files, so it works with local changes.
func DetachHeadArgs() []string {
	return []string{"switch", "--no-guess", "--detach"}
}

// SwitchCreateTrackingArgs builds `git switch -c <branch> <upstream>`, the executor's route for CheckoutPreflight.createsTracking: a remote-tracking start point sets up tracking (branch.autoSetupMerge default).
func SwitchCreateTrackingArgs(branch, upstream string, discard bool) []string {
	if discard {
		return []string{"switch", "--discard-changes", "-c", branch, upstream}
	}
	return []string{"switch", "-c", branch, upstream}
}

// RewrittenPathsArgs is T: the paths target's checkout would rewrite relative to HEAD (a read).
func RewrittenPathsArgs(target string) []string {
	return []string{"diff", "--name-only", "-z", "HEAD", target, "--"}
}
