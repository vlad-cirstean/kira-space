package porcelain

import (
	"fmt"
	"strconv"
	"strings"
)

// MergeBaseArgs is `merge-base <a> <b>`: two separate argv tokens, so gitrpc validates both first;
// a `b` starting with "-" would otherwise read as a merge-base flag.
func MergeBaseArgs(a, b string) []string {
	return []string{"merge-base", a, b}
}

// CountRangeArgs is `rev-list --count <base>..<branch>`, the range-count half of base resolution, sharing RangeToken with RevSetArgs
// so the two-dot token has one construction site.
func CountRangeArgs(base, branch string) []string {
	return []string{"rev-list", "--count", RangeToken(RangeSpec{Base: base, Branch: branch})}
}

// IsAncestorArgs is `merge-base --is-ancestor <ancestor> <descendant>`, the tier-1 gate; the caller classifies which of the three outcomes it got.
func IsAncestorArgs(ancestor, descendant string) []string {
	return []string{"merge-base", "--is-ancestor", ancestor, descendant}
}

// NoIndexDiffArgs is the slow path: `diff --no-index` between two temp files holding a stored snapshot and the branch tip's current content.
// Both paths follow `--`, so a path beginning with `-` is never read as a flag.
func NoIndexDiffArgs(oldPath, newPath string) []string {
	return []string{
		"diff", "--no-index", "--no-color", "--no-ext-diff", "--no-textconv", "--unified=3",
		"--", oldPath, newPath,
	}
}

// OriginHeadArgs is `symbolic-ref --short refs/remotes/origin/HEAD`, the default-branch probe. Its exit code cannot tell "no origin",
// "origin/HEAD unset" and "dangling" apart; the caller folds all three into "not detected".
func OriginHeadArgs() []string {
	return []string{"symbolic-ref", "--short", "refs/remotes/origin/HEAD"}
}

// ParseCount parses `rev-list --count`'s single-line integer; an unparseable body is an error naming the output, never a silent 0.
func ParseCount(stdout []byte) (int, error) {
	n, err := strconv.Atoi(strings.TrimSpace(string(stdout)))
	if err != nil {
		return 0, fmt.Errorf("porcelain: rev-list --count: unparseable output %q: %w", stdout, err)
	}
	return n, nil
}
