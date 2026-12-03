package porcelain

import (
	"bytes"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpath"
)

// WorktreeListArgs is worktree.list's spawn: `git worktree list --porcelain -z`, unconditionally (-z shipped in git 2.36, below the 2.38 floor).
// `--porcelain -v` is rejected by git, so this is the only flag combination that exists.
func WorktreeListArgs() []string {
	return []string{"worktree", "list", "--porcelain", "-z"}
}

// WorktreeRecord is one `worktree list --porcelain -z` record, a direct read of WorktreeEntry minus isCurrent and openElsewhere,
// which gitsession computes against the repo root and Registry.IsOpen.
type WorktreeRecord struct {
	Path           string
	Head           string // "" when the worktree has no commits yet (e.g. a fresh `worktree add --orphan`)
	Branch         string // "" when detached or bare.
	Bare           bool
	Detached       bool
	LockedReason   string // "" when not locked; Locked distinguishes "locked with no reason given" from "not locked".
	Locked         bool
	PrunableReason string
	Prunable       bool
}

// ParseWorktreeList parses -z output: attribute lines are NUL-terminated and a double NUL ends a record.
// RecordSplitter does not fit (it assumes one NUL per record). Unrecognised attributes are ignored.
func ParseWorktreeList(raw []byte) ([]WorktreeRecord, error) {
	tokens := bytes.Split(raw, []byte{0})
	// The final split token is always "": the closing double NUL yields two empty tokens in a row.
	// Drop it so the loop never creates a phantom trailing zero-value record.
	if len(tokens) > 0 && len(tokens[len(tokens)-1]) == 0 {
		tokens = tokens[:len(tokens)-1]
	}

	var records []WorktreeRecord
	cur := WorktreeRecord{}
	has := false
	flush := func() {
		if has {
			records = append(records, cur)
		}
		cur = WorktreeRecord{}
		has = false
	}
	for _, tok := range tokens {
		line := string(tok)
		if line == "" {
			flush()
			continue
		}
		has = true
		key, value, _ := cutFirstSpace(line)
		switch key {
		case "worktree":
			// An absolute worktree directory (tier 1), not a repository-relative path: NFC-normalized so it agrees with
			// Identify's Root/GitDir/CommonDir and gitsession's cross-worktree comparisons.
			cur.Path = gitpath.NFC(value)
		case "HEAD":
			cur.Head = value
		case "branch":
			cur.Branch = value
		case "bare":
			cur.Bare = true
		case "detached":
			cur.Detached = true
		case "locked":
			cur.Locked = true
			cur.LockedReason = value
		case "prunable":
			cur.Prunable = true
			cur.PrunableReason = value
		default:
			// Unknown attribute: ignored, not an error.
		}
	}
	flush()
	return records, nil
}

// cutFirstSpace splits "key value" on the first space. value is "" for bare flags; "locked"/"prunable" may
// carry an empty reason, so callers key off the attribute name, not found.
func cutFirstSpace(s string) (key, value string, found bool) {
	for i := 0; i < len(s); i++ {
		if s[i] == ' ' {
			return s[:i], s[i+1:], true
		}
	}
	return s, "", false
}
