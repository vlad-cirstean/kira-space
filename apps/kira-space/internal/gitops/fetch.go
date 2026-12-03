package gitops

// FetchArgs builds `git fetch --progress [--prune] [--prune-tags] <remote>`. --progress always: the child is never a tty (gitclient.Spec.Setsid), and without it git emits no progress lines.
func FetchArgs(remote string, prune, pruneTags bool) []string {
	argv := []string{"fetch", "--progress"}
	if prune {
		argv = append(argv, "--prune")
	}
	if pruneTags {
		argv = append(argv, "--prune-tags")
	}
	return append(argv, remote)
}

// FetchRefspecArgs builds pull's step 1: a fully-qualified refspec on both sides, fetching only the branch the integrate phase merges or rebases onto.
// --prune-tags is never offered: a pull is scoped to one branch, and pruning every local-only tag would exceed what the user asked.
func FetchRefspecArgs(remote, branch string, prune bool) []string {
	argv := []string{"fetch", "--progress"}
	if prune {
		argv = append(argv, "--prune")
	}
	refspec := "refs/heads/" + branch + ":refs/remotes/" + remote + "/" + branch
	return append(argv, remote, refspec)
}

// FetchRefspecsArgs builds `git fetch --progress <remote> <refspec>...`: exactly the given refspecs,
// never pruning. Callers build refspecs only from names that passed a ref-format check.
func FetchRefspecsArgs(remote string, refspecs []string) []string {
	return append([]string{"fetch", "--progress", remote}, refspecs...)
}
