package porcelain

import (
	"bytes"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpath"
)

// WorktreeListArgs is `git worktree list --porcelain -z` (-z since git 2.36, below the 2.38 floor);
// `--porcelain -v` is rejected.
func WorktreeListArgs() []string {
	return []string{"worktree", "list", "--porcelain", "-z"}
}

// WorktreeRecord is one `worktree list --porcelain -z` record, WorktreeEntry minus isCurrent and
// openElsewhere (gitsession computes those).
type WorktreeRecord struct {
	Path           string
	Head           string // "" when no commits yet
	Branch         string // "" when detached or bare.
	Bare           bool
	Detached       bool
	LockedReason   string // "" when unlocked or no reason given
	Locked         bool
	PrunableReason string
	Prunable       bool
}

// ParseWorktreeList parses -z output: attribute lines end in NUL, a double NUL ends a record;
// unrecognised attributes are ignored.
func ParseWorktreeList(raw []byte) ([]WorktreeRecord, error) {
	tokens := bytes.Split(raw, []byte{0})
	// The final split token is always "" (closing double NUL); drop it to avoid a phantom record.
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
			// An absolute worktree directory (tier 1): NFC-normalized to agree with Identify's
			// Root/GitDir/CommonDir.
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
		}
	}
	flush()
	return records, nil
}

// cutFirstSpace splits "key value" at the first space; value is "" for bare flags, so callers key
// off the name.
func cutFirstSpace(s string) (key, value string, found bool) {
	for i := 0; i < len(s); i++ {
		if s[i] == ' ' {
			return s[:i], s[i+1:], true
		}
	}
	return s, "", false
}
