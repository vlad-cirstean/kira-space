package porcelain

import (
	"bytes"
	"fmt"
	"strconv"
)

// UncommittedBlameSHA is git's sentinel for a line in no commit yet (SHA-1 repo). Compared by value, not a
// boolean field.
const UncommittedBlameSHA = "0000000000000000000000000000000000000000"

// IsUncommittedBlameSHA reports whether sha is the uncommitted-line sentinel (F18), regardless of
// this repository's own object format: all-zero, at either the SHA-1 (40-hex) or SHA-256 (64-hex)
// width — never just a prefix/length match against UncommittedBlameSHA's own fixed SHA-1 literal.
func IsUncommittedBlameSHA(sha string) bool {
	if len(sha) != 40 && len(sha) != 64 {
		return false
	}
	for _, c := range sha {
		if c != '0' {
			return false
		}
	}
	return true
}

// BlameLineArgs is the single-line spawn `git blame --line-porcelain -L <line>,<line> [<rev>] -- <path>`.
// One line always yields one fully-headered hunk. `--` makes path a pathspec; escape-checking is in
// gitsession.
func BlameLineArgs(rev, path string, line int) []string {
	args := []string{"blame", "--line-porcelain", "-L", fmt.Sprintf("%d,%d", line, line)}
	if rev != "" {
		args = append(args, rev)
	}
	return append(args, "--", path)
}

// BlameLine is P5's own narrow result — only what the status bar renders, not every field
// --line-porcelain emits (previous/filename/boundary are read and discarded by ParseBlameLine,
// never surfaced here).
type BlameLine struct {
	SHA               string `json:"sha"`
	Author            string `json:"author"`
	AuthorTimeSeconds int64  `json:"authorTimeSeconds"`
	Summary           string `json:"summary"`
}

// ParseBlameLine parses one hunk. Unrecognised attribute keys are skipped, as in ParseWorktreeList, so new
// git attributes cannot break it.
func ParseBlameLine(raw []byte) (BlameLine, error) {
	// No bufio.Scanner: the trailing content line is unbounded (a minified bundle) and unused.
	rest := raw
	next := func() (string, bool) {
		if len(rest) == 0 {
			return "", false
		}
		end := bytes.IndexByte(rest, '\n')
		var text []byte
		if end < 0 {
			text, rest = rest, nil
		} else {
			text, rest = rest[:end], rest[end+1:]
		}
		return string(bytes.TrimSuffix(text, []byte{'\r'})), true
	}

	header, ok := next()
	if !ok {
		return BlameLine{}, fmt.Errorf("porcelain: blame: empty output")
	}
	sha, _, ok := cutFirstSpace(header)
	if !ok || len(sha) == 0 {
		return BlameLine{}, fmt.Errorf("porcelain: blame: malformed commit-info line %q", header)
	}

	line := BlameLine{SHA: sha}
	for {
		text, more := next()
		if !more {
			break
		}
		if len(text) > 0 && text[0] == '\t' {
			// The tab-prefixed content line — ends this hunk's record. Nothing follows it in a
			// single-line (-L n,n) request.
			return line, nil
		}
		key, value, _ := cutFirstSpace(text)
		switch key {
		case "author":
			line.Author = value
		case "author-time":
			seconds, err := strconv.ParseInt(value, 10, 64)
			if err != nil {
				return BlameLine{}, fmt.Errorf("porcelain: blame: bad author-time %q: %w", value, err)
			}
			line.AuthorTimeSeconds = seconds
		case "summary":
			line.Summary = value
		default:
			// Unrecognised attribute (author-mail, author-tz, committer*, previous, boundary,
			// filename, or a future git version's own addition) — ignored, not an error.
		}
	}
	return BlameLine{}, fmt.Errorf("porcelain: blame: no content line found in %q", raw)
}
