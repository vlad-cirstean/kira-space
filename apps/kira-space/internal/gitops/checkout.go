// Package gitops builds git argv for writes (checkout, branch, tag, revert), reads .git state files
// and classifies operation errors; it holds no policy.
package gitops

// SwitchArgs builds `git switch --no-guess <branch>` (+ --discard-changes); --no-guess stops git
// silently creating a tracking branch for `origin/topic`.
func SwitchArgs(branch string, discard bool) []string {
	if discard {
		return []string{"switch", "--no-guess", "--discard-changes", branch}
	}
	return []string{"switch", "--no-guess", branch}
}

// SwitchTrackArgs builds `git switch -c <branch> --track <remoteRef>`: the local branch for a
// remote-only one, made on purpose.
func SwitchTrackArgs(branch, remoteRef string) []string {
	return []string{"switch", "--no-guess", "-c", branch, "--track", remoteRef}
}

// SwitchDetachArgs builds `git switch --detach <target>`; --no-guess is moot here but kept so every
// `switch` carries it.
func SwitchDetachArgs(target string, discard bool) []string {
	if discard {
		return []string{"switch", "--no-guess", "--discard-changes", "--detach", target}
	}
	return []string{"switch", "--no-guess", "--detach", target}
}

// DetachHeadArgs builds `git switch --detach`: leaves the branch for its commit without touching
// files.
func DetachHeadArgs() []string {
	return []string{"switch", "--no-guess", "--detach"}
}

// SwitchCreateTrackingArgs builds `git switch -c <branch> <upstream>`, the route for
// CheckoutPreflight.createsTracking; the remote-tracking start point sets up tracking.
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
