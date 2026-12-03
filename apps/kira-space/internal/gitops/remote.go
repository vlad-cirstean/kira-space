package gitops

import "regexp"

// RefUpdate mirrors @kira/git-ipc's RefUpdate (null, not omitted, for "created"/"deleted"); shared
// by push.go and gitsession's ref diff.
type RefUpdate struct {
	Ref    string  `json:"ref"`
	From   *string `json:"from"`
	To     *string `json:"to"`
	Forced bool    `json:"forced"`
}

// RemotesArgs builds `git remote`: one name per line, the auto-fetch remote-selection read.
func RemotesArgs() []string {
	return []string{"remote"}
}

// HeadRefArgs builds `git rev-parse --symbolic-full-name HEAD`: the checked-out ref, "HEAD" if
// detached.
func HeadRefArgs() []string {
	return []string{"rev-parse", "--symbolic-full-name", "HEAD"}
}

// RemoteGetURLArgs builds `git remote get-url <name>`; callers tolerate exit 128 (no remote).
func RemoteGetURLArgs(name string) []string {
	return []string{"remote", "get-url", name}
}

// RemoteTipArgs builds `git rev-parse -q --verify refs/remotes/<remote>/<branch>`; callers tolerate
// exit 1.
func RemoteTipArgs(remote, branch string) []string {
	return []string{"rev-parse", "-q", "--verify", "refs/remotes/" + remote + "/" + branch}
}

// AheadBehindArgs builds `git rev-list --left-right --count <branch>...<upstream>`; guard it on
// upstream resolving, else exit 128.
func AheadBehindArgs(branch, upstream string) []string {
	return []string{"rev-list", "--left-right", "--count", branch + "..." + upstream}
}

// PullConfigArgs builds `git config --null --get-regexp` for pull and branch rebase keys; Branch is
// regexp-quoted, since a name like "a(b" makes git exit 6.
func PullConfigArgs(branch string) []string {
	pattern := `^(pull\.(rebase|ff)|branch\.` + regexp.QuoteMeta(branch) + `\.rebase)$`
	return []string{"config", "--null", "--get-regexp", pattern}
}

// CoreAskPassArgs builds `git config --get core.askPass`; exit 1 (unset) is the common case.
func CoreAskPassArgs() []string {
	return []string{"config", "--get", "core.askPass"}
}

// IsAncestorArgs builds `git merge-base --is-ancestor <a> <b>`: exit 0 fast-forward, exit 1 forced.
func IsAncestorArgs(a, b string) []string {
	return []string{"merge-base", "--is-ancestor", a, b}
}

// CheckRefFormatBranchArgs builds `git check-ref-format --branch <name>`: exit 0 for a valid name.
func CheckRefFormatBranchArgs(name string) []string {
	return []string{"check-ref-format", "--branch", name}
}
