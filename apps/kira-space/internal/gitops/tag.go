package gitops

// TagCreateArgs builds `git tag [-f] [-a -m <message>] <name> <target>`; a message always
// re-supplies -a -m, as `-f` downgrades an annotated tag.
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
