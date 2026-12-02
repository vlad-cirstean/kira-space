package cliprobe

import (
	"strconv"
	"strings"
)

// ParseVersionLine reads "<name> version X ..." ("git version 2.42.0 (Apple Git-135)", "gh
// version 2.42.0 (2024-01-08)"); X is the third field.
func ParseVersionLine(output, name string) (string, bool) {
	fields := strings.Fields(output)
	if len(fields) < 3 || fields[0] != name || fields[1] != "version" {
		return "", false
	}
	return fields[2], true
}

// versionTriple parses the leading digits of up to the first three dot-separated segments,
// tolerating a trailing non-numeric suffix a real build sometimes carries (e.g. "2.38.0.windows.1"
// truncates cleanly at the third segment; "2.38.0-rc1"'s third segment reads its leading "0").
func versionTriple(v string) [3]int {
	var out [3]int
	segments := strings.SplitN(v, ".", 4)
	for i := 0; i < 3 && i < len(segments); i++ {
		digits := segments[i]
		for j, r := range digits {
			if r < '0' || r > '9' {
				digits = digits[:j]
				break
			}
		}
		if n, err := strconv.Atoi(digits); err == nil {
			out[i] = n
		}
	}
	return out
}

// VersionLess reports whether a < b as dotted-numeric versions.
func VersionLess(a, b string) bool {
	ta, tb := versionTriple(a), versionTriple(b)
	for i := 0; i < 3; i++ {
		if ta[i] != tb[i] {
			return ta[i] < tb[i]
		}
	}
	return false
}
