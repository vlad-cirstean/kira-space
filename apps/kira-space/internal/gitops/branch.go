package gitops

// BranchCreateArgs builds `git branch <name> <startPoint>`; an explicit upstream goes through
// BranchSetUpstreamArgs.
func BranchCreateArgs(name, startPoint string) []string {
	return []string{"branch", name, startPoint}
}

// FastForwardRefArgs builds `git update-ref <ref> <new> <old>`; git moves the ref only while it
// holds old.
func FastForwardRefArgs(ref, newSha, oldSha string) []string {
	return []string{"update-ref", ref, newSha, oldSha}
}

// BranchCreateAndSwitchArgs builds `git switch -c <name> <startPoint>`.
func BranchCreateAndSwitchArgs(name, startPoint string) []string {
	return []string{"switch", "-c", name, startPoint}
}

// BranchSetUpstreamArgs builds `git branch --set-upstream-to=<upstream> <name>`.
func BranchSetUpstreamArgs(name, upstream string) []string {
	return []string{"branch", "--set-upstream-to=" + upstream, name}
}

// BranchDeleteArgs builds `git branch -d/-D <name>`.
func BranchDeleteArgs(name string, force bool) []string {
	if force {
		return []string{"branch", "-D", name}
	}
	return []string{"branch", "-d", name}
}

// BranchRenameArgs builds `git branch -m <from> <to>`.
func BranchRenameArgs(from, to string) []string {
	return []string{"branch", "-m", from, to}
}

// BranchUnsetUpstreamArgs builds `git branch --unset-upstream <name>`.
func BranchUnsetUpstreamArgs(name string) []string {
	return []string{"branch", "--unset-upstream", name}
}
