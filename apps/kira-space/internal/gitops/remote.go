package gitops

import "regexp"

// RefUpdate mirrors @kira/git-ipc's RefUpdate field for field (null, not omitted, for "created"/"deleted"). It lives here because both producers need it:
// this package's push.go parser and gitsession's ref-snapshot diff.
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

// HeadRefArgs builds `git rev-parse --symbolic-full-name HEAD`: the checked-out ref, "HEAD" when detached.
func HeadRefArgs() []string {
	return []string{"rev-parse", "--symbolic-full-name", "HEAD"}
}

// RemoteGetURLArgs builds `git remote get-url <name>`, the G24 one-spawn "is this a GitHub repository" check. The caller tolerates exit 128 (no such remote) via runAllowingExit.
func RemoteGetURLArgs(name string) []string {
	return []string{"remote", "get-url", name}
}

// RemoteTipArgs builds `git rev-parse -q --verify refs/remotes/<remote>/<branch>`; the caller tolerates exit 1 (no such remote-tracking ref) via runAllowingExit.
func RemoteTipArgs(remote, branch string) []string {
	return []string{"rev-parse", "-q", "--verify", "refs/remotes/" + remote + "/" + branch}
}

// AheadBehindArgs builds `git rev-list --left-right --count <branch>...<upstream>` (probe: "1\t0" is ahead, behind). Guard it on upstream resolving:
// a nonexistent ref exits 128 with "fatal: ambiguous argument".
func AheadBehindArgs(branch, upstream string) []string {
	return []string{"rev-list", "--left-right", "--count", branch + "..." + upstream}
}

// PullConfigArgs builds `git config --null --get-regexp '^(pull\.(rebase|ff)|branch\.<branch>\.rebase)$'` (NUL-framed records, newline between key and value).
// Branch goes through regexp.QuoteMeta: "feat+x" would change the match and an unbalanced legal refname like "a(b" makes git exit 6 and fail PullPreflight.
func PullConfigArgs(branch string) []string {
	pattern := `^(pull\.(rebase|ff)|branch\.` + regexp.QuoteMeta(branch) + `\.rebase)$`
	return []string{"config", "--null", "--get-regexp", pattern}
}

// CoreAskPassArgs builds `git config --get core.askPass`, a lazy once-per-RepoEntry read (exit 1, no such config, is the common case).
func CoreAskPassArgs() []string {
	return []string{"config", "--get", "core.askPass"}
}

// IsAncestorArgs builds `git merge-base --is-ancestor <a> <b>`, the fetch-side "was this ref move a fast-forward" check (exit 0: a is an ancestor of b; exit 1: forced).
func IsAncestorArgs(a, b string) []string {
	return []string{"merge-base", "--is-ancestor", a, b}
}

// CheckRefFormatBranchArgs builds `git check-ref-format --branch <name>`: exit 0 for a valid name.
func CheckRefFormatBranchArgs(name string) []string {
	return []string{"check-ref-format", "--branch", name}
}
