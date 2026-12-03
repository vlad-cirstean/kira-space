package porcelain

import "strings"

// EmptyTreeHashArgs builds `hash-object -t tree /dev/null`: the empty-tree id depends on the repo's hash
// algorithm (SHA-1 or SHA-256), so a hardcoded literal breaks unborn-HEAD diffs in SHA-256 repos. /dev/null
// is POSIX-only, matching the macOS/Linux scope.
func EmptyTreeHashArgs() []string {
	return []string{"hash-object", "-t", "tree", "/dev/null"}
}

// ParseEmptyTreeHash trims EmptyTreeHashArgs' own single-line stdout into the bare object id.
func ParseEmptyTreeHash(stdout []byte) string {
	return strings.TrimSpace(string(stdout))
}

// WorkingNameStatusArgs is NameStatusArgs for the working tree: plain `git diff` (diff-tree cannot reach
// it) over staged and unstaged changes. base is "HEAD", or the empty-tree hash when HEAD is unborn (see
// RepoEntry.WorkingDetail).
func WorkingNameStatusArgs(base string) []string {
	return []string{"diff", "--name-status", "-M", "-C", "-z", base, "--"}
}
