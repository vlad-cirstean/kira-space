package porcelain

import (
	"fmt"
	"strconv"
	"strings"
)

// MergeBaseArgs is `merge-base <a> <b>`; gitrpc validates both so a leading "-" is no flag.
func MergeBaseArgs(a, b string) []string {
	return []string{"merge-base", a, b}
}

// CountRangeArgs is `rev-list --count <base>..<branch>`; shares RangeToken with RevSetArgs.
func CountRangeArgs(base, branch string) []string {
	return []string{"rev-list", "--count", RangeToken(RangeSpec{Base: base, Branch: branch})}
}

// IsAncestorArgs is `merge-base --is-ancestor <ancestor> <descendant>`, the tier-1 gate.
func IsAncestorArgs(ancestor, descendant string) []string {
	return []string{"merge-base", "--is-ancestor", ancestor, descendant}
}

// NoIndexDiffArgs is `diff --no-index` between two temp files; paths follow `--`.
func NoIndexDiffArgs(oldPath, newPath string) []string {
	return []string{
		"diff", "--no-index", "--no-color", "--no-ext-diff", "--no-textconv", "--unified=3",
		"--", oldPath, newPath,
	}
}

// OriginHeadArgs is `symbolic-ref --short refs/remotes/origin/HEAD`; its exit code cannot tell the
// failure kinds apart.
func OriginHeadArgs() []string {
	return []string{"symbolic-ref", "--short", "refs/remotes/origin/HEAD"}
}

// ParseCount parses `rev-list --count`'s integer; unparseable output is an error.
func ParseCount(stdout []byte) (int, error) {
	n, err := strconv.Atoi(strings.TrimSpace(string(stdout)))
	if err != nil {
		return 0, fmt.Errorf("porcelain: rev-list --count: unparseable output %q: %w", stdout, err)
	}
	return n, nil
}
