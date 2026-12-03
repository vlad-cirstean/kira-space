package gitops

// FetchArgs builds `git fetch --progress [--prune] [--prune-tags] <remote>`; --progress always, as
// the child is never a tty.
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

// FetchRefspecArgs builds pull's step 1: a fully-qualified refspec fetching only the branch to
// integrate; no --prune-tags, as a pull is scoped to one branch.
func FetchRefspecArgs(remote, branch string, prune bool) []string {
	argv := []string{"fetch", "--progress"}
	if prune {
		argv = append(argv, "--prune")
	}
	refspec := "refs/heads/" + branch + ":refs/remotes/" + remote + "/" + branch
	return append(argv, remote, refspec)
}

// FetchRefspecsArgs builds `git fetch --progress <remote> <refspec>...`: exactly those refspecs,
// never pruning.
func FetchRefspecsArgs(remote string, refspecs []string) []string {
	return append([]string{"fetch", "--progress", remote}, refspecs...)
}
