package porcelain

import "strings"

// EmptyTreeHashArgs builds `hash-object -t tree /dev/null`: the empty-tree id depends on the hash
// algorithm, so no literal. /dev/null is POSIX-only.
func EmptyTreeHashArgs() []string {
	return []string{"hash-object", "-t", "tree", "/dev/null"}
}

// ParseEmptyTreeHash trims EmptyTreeHashArgs' stdout into the object id.
func ParseEmptyTreeHash(stdout []byte) string {
	return strings.TrimSpace(string(stdout))
}

// WorkingNameStatusArgs is NameStatusArgs for the working tree: plain `git diff` over staged and
// unstaged changes; base is "HEAD", or the empty-tree hash when unborn. --ignore-submodules=all, as
// in StatusArgs.
func WorkingNameStatusArgs(base string) []string {
	return []string{"diff", "--name-status", "--ignore-submodules=all", "-M", "-C", "-z", base, "--"}
}
