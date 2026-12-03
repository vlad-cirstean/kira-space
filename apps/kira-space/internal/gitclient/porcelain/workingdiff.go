package porcelain

import "strings"

// EmptyTreeHashArgs builds `hash-object -t tree /dev/null`: the empty-tree object id derived from
// this repository's object format. The constant differs per hash algorithm (SHA-1
// "4b825dc642cb6eb9a060e54bf8d69288fbee4904", SHA-256 a different 64-hex value, verified on git
// 2.43 with --object-format=sha256), so a hardcoded SHA-1 literal would break every unborn-HEAD
// diff in a SHA-256 repository. Spawning is exact for any future algorithm with no table to keep.
// /dev/null is POSIX-specific, consistent with the macOS/Linux-only scope
// (GIT_CONFIG_GLOBAL=/dev/null already underlies this package's fixtures).
func EmptyTreeHashArgs() []string {
	return []string{"hash-object", "-t", "tree", "/dev/null"}
}

// ParseEmptyTreeHash trims EmptyTreeHashArgs' own single-line stdout into the bare object id.
func ParseEmptyTreeHash(stdout []byte) string {
	return strings.TrimSpace(string(stdout))
}

// WorkingNameStatusArgs is NameStatusArgs' working-tree twin: plain `git diff` (never `diff-tree`,
// which operates on two commit trees and cannot reach a working tree at all), combining staged and
// unstaged changes against base in one spawn. base is "HEAD" ordinarily, or the empty-tree hash
// (EmptyTreeHashArgs) when HEAD is unborn — see gitsession.RepoEntry.WorkingDetail, which decides
// which.
func WorkingNameStatusArgs(base string) []string {
	return []string{"diff", "--name-status", "-M", "-C", "-z", base, "--"}
}
