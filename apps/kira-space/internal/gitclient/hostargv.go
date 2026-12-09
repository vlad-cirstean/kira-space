package gitclient

// HostArgv is the full git argument list for spec: the same overrides and flags a local spawn
// gets, for a runner that starts git on another machine.
func HostArgv(spec Spec) []string { return buildArgv(spec) }
