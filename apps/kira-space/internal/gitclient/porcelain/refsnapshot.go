package porcelain

import (
	"fmt"
	"strings"
)

// RefSnapshotArgs is a narrow refname-to-object-id snapshot, skipping upstream, worktree and tag data that
// cost a reachability computation per ref. Refnames and ids cannot contain newlines, so ParseRefSnapshot
// splits on '\n'.
func RefSnapshotArgs() []string {
	// for-each-ref's --format has no %x1f escape (that is `git log --pretty`'s; verified on 2.43.0), so a
	// literal 0x1f byte is used. Safe: no shell is involved and refnames cannot contain control characters.
	return []string{"for-each-ref", "--format=%(refname)\x1f%(objectname)"}
}

// ParseRefSnapshot parses RefSnapshotArgs' own newline-delimited output into a refname -> object
// id map.
func ParseRefSnapshot(raw []byte) (map[string]string, error) {
	text := strings.TrimSuffix(string(raw), "\n")
	if text == "" {
		return map[string]string{}, nil
	}
	lines := strings.Split(text, "\n")
	out := make(map[string]string, len(lines))
	for _, line := range lines {
		fields := SplitLimitedFields([]byte(line), fieldDelim, 2)
		if len(fields) != 2 {
			return nil, fmt.Errorf("porcelain: ref snapshot record has %d fields, want 2", len(fields))
		}
		out[string(fields[0])] = string(fields[1])
	}
	return out, nil
}
