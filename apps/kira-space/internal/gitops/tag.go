package gitops

// TagCreateArgs builds `git tag [-f] [-a -m <message>] <name> <target>`. message present ⇒
// annotated; `-f` on an already-annotated tag MUST re-supply -a -m or git silently downgrades it
// to lightweight — this builder re-supplies it whenever a message is present, force or
// not, so that hazard cannot occur through this argv builder.
func TagCreateArgs(name, target string, message *string, force bool) []string {
	argv := []string{"tag"}
	if force {
		argv = append(argv, "-f")
	}
	if message != nil {
		argv = append(argv, "-a", "-m", *message, name, target)
		return argv
	}
	return append(argv, name, target)
}

// TagDeleteArgs builds `git tag -d <name>`.
func TagDeleteArgs(name string) []string {
	return []string{"tag", "-d", name}
}
