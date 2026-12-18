package porcelain

import (
	"bytes"
	"strings"
)

const createdFromPrefix = "branch: Created from "

// CreatedFromArgs reads a local branch's reflog subjects, newest first. `log -g` reads through git,
// so a reftable repo works.
func CreatedFromArgs(branch string) []string {
	return []string{"log", "-g", "--format=%gs", "refs/heads/" + branch, "--"}
}

// ParseCreatedFrom is the start point in the oldest reflog entry; false when that entry is not a
// create (reflog off, expired, or the branch was renamed or reset).
func ParseCreatedFrom(out []byte) (string, bool) {
	lines := bytes.Split(out, []byte("\n"))
	for i := len(lines) - 1; i >= 0; i-- {
		line := strings.TrimSpace(string(lines[i]))
		if line == "" {
			continue
		}
		from, ok := strings.CutPrefix(line, createdFromPrefix)
		from = strings.TrimSpace(from)
		return from, ok && from != ""
	}
	return "", false
}
