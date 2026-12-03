package porcelain

import (
	"bytes"
	"fmt"
	"strconv"
)

// UncommittedBlameSHA is git's sentinel for a line in no commit yet.
const UncommittedBlameSHA = "0000000000000000000000000000000000000000"

// IsUncommittedBlameSHA reports an all-zero sentinel at SHA-1 or SHA-256 width.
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

// BlameLineArgs is `git blame --line-porcelain -L <line>,<line> [<rev>] -- <path>`; escape-checking
// is in gitsession.
func BlameLineArgs(rev, path string, line int) []string {
	args := []string{"blame", "--line-porcelain", "-L", fmt.Sprintf("%d,%d", line, line)}
	if rev != "" {
		args = append(args, rev)
	}
	return append(args, "--", path)
}

// BlameLine is the narrow result the status bar renders.
type BlameLine struct {
	SHA               string `json:"sha"`
	Author            string `json:"author"`
	AuthorTimeSeconds int64  `json:"authorTimeSeconds"`
	Summary           string `json:"summary"`
}

// ParseBlameLine parses one hunk; unknown attribute keys are skipped.
func ParseBlameLine(raw []byte) (BlameLine, error) {
	// No bufio.Scanner: the content line is unbounded and unused.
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
			// The tab-prefixed content line ends the hunk.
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
			// Unrecognised attributes (including future ones) are ignored.
		}
	}
	return BlameLine{}, fmt.Errorf("porcelain: blame: no content line found in %q", raw)
}
