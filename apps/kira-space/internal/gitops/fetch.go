package gitops

// FetchArgs builds `git fetch --progress [--prune] [--prune-tags] <remote>`. --progress always: the
// child is never a tty (gitclient.Spec.Setsid guarantees it for every remote-op spawn), and without
// the flag git emits no progress lines at all.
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

// FetchRefspecArgs builds pull's own step 1: a fully-qualified refspec on both sides,
// fetching exactly the one branch the integrate phase is about to merge/rebase onto.
// --prune-tags is never offered here: a pull is scoped to one branch, and pruning every
// local-only tag on every pull would be a much bigger blast radius than the user asked for.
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
