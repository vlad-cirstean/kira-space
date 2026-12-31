package gitreview

import (
	"fmt"
	"sort"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
)

// CommentAnchor says how a comment's line range relates to the asked revision, so readers and the
// export can tell current from original.
type CommentAnchor string

const (
	// AnchorExact: the file is byte-identical to when written.
	AnchorExact CommentAnchor = "exact"
	// AnchorProjected: lines moved and were mapped through a real diff.
	AnchorProjected CommentAnchor = "projected"
	// AnchorRemoved: the lines no longer exist; Range is as of AnchorSHA.
	AnchorRemoved CommentAnchor = "removed"
	// AnchorStale: history was rewritten, no mapping; Range is as of AnchorSHA.
	AnchorStale CommentAnchor = "stale"
	// AnchorUncommitted: written against uncommitted content; Range is as of it, no commit
	// projection.
	AnchorUncommitted CommentAnchor = "uncommitted"
)

// AnchoredComment is one stored Comment plus its anchor resolution.
type AnchoredComment struct {
	Comment
	Anchor CommentAnchor
	Range  LineRange // projected, or stored if removed/stale
}

// SortAnchored orders in place by path, Range start and end (narrower first), CreatedAt, then ID;
// the list and export share it.
func SortAnchored(cs []AnchoredComment) {
	sort.Slice(cs, func(i, j int) bool {
		a, b := cs[i], cs[j]
		if a.Path != b.Path {
			return a.Path < b.Path
		}
		if a.Range.Start != b.Range.Start {
			return a.Range.Start < b.Range.Start
		}
		if a.Range.End != b.Range.End {
			return a.Range.End < b.Range.End
		}
		if !a.CreatedAt.Equal(b.CreatedAt) {
			return a.CreatedAt.Before(b.CreatedAt)
		}
		return a.ID < b.ID
	})
}

// FormatComments renders the AI-paste text: header, then per comment an anchor line, body and blank
// line; cs must be SortAnchored.
func FormatComments(branch string, cs []AnchoredComment) string {
	if len(cs) == 0 {
		return ""
	}

	noun := "comments"
	if len(cs) == 1 {
		noun = "comment"
	}

	var b strings.Builder
	fmt.Fprintf(&b, "Review comments — %s (%d %s)\n\n", branch, len(cs), noun)

	for i, c := range cs {
		if c.Range.Start == c.Range.End {
			fmt.Fprintf(&b, "%s:%d", c.Path, c.Range.Start)
		} else {
			fmt.Fprintf(&b, "%s:%d-%d", c.Path, c.Range.Start, c.Range.End)
		}
		switch c.Anchor {
		case AnchorRemoved:
			fmt.Fprintf(&b, "  [these lines no longer exist on %s; shown as of %s]", branch, gitclient.ShortSHA(c.AnchorSHA))
		case AnchorUncommitted:
			b.WriteString("  [uncommitted; lines as of the worktree]")
		case AnchorStale:
			fmt.Fprintf(&b, "  [lines as of %s; %s's history was rewritten since]", gitclient.ShortSHA(c.AnchorSHA), branch)
		}
		if c.Kind == CommentKindQuestion {
			b.WriteString("  [question]")
		}
		if c.State == CommentStateAddressed {
			b.WriteString("  [addressed]")
		}
		b.WriteByte('\n')

		for _, line := range strings.Split(c.Body, "\n") {
			b.WriteString(strings.TrimRight("  "+line, " \t"))
			b.WriteByte('\n')
		}
		for _, r := range c.Replies {
			author := "Agent"
			if r.Author == AuthorUser {
				author = "User"
			}
			for j, line := range strings.Split(r.Body, "\n") {
				prefix := "    "
				if j == 0 {
					prefix = "  " + author + ": "
				}
				b.WriteString(strings.TrimRight(prefix+line, " \t"))
				b.WriteByte('\n')
			}
		}
		if i != len(cs)-1 {
			b.WriteByte('\n')
		}
	}
	return b.String()
}
