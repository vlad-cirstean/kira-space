package wireapp

import (
	"fmt"
	"strings"
)

// ReleaseIndex is the index the updater reads, listing tags as published releases of asset.
func ReleaseIndex(asset string, tags ...string) string {
	var b strings.Builder
	b.WriteString("# kira-release-index 1\n")
	for _, tag := range tags {
		fmt.Fprintf(&b, "%s %s 10 sha256:%s\n", tag, asset, strings.Repeat("0", 64))
	}
	return b.String()
}
