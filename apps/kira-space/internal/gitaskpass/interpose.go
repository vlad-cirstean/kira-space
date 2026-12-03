package gitaskpass

// ShouldInterpose reports whether the broker's own shim should be installed as GIT_ASKPASS/
// SSH_ASKPASS for one spawn.
func ShouldInterpose(coreAskPass, inheritedGitAskpass string) bool {
	return coreAskPass == "" && inheritedGitAskpass == ""
}
