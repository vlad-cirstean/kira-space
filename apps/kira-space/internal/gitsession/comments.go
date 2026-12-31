package gitsession

import (
	"context"
	"errors"
	"log/slog"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
)

// ErrCommentNotText refuses a path that is not text at `at` (binary, tooLarge, absent).
var ErrCommentNotText = errors.New("gitsession: a comment requires a text file")

// ErrCommentRangeOutOfFile refuses a range past `at`'s line count, so a caller is told rather than
// served a comment that drifts.
var ErrCommentRangeOutOfFile = errors.New("gitsession: comment range is past the end of the file")

// CommentEntry mirrors @kira/git-ipc's ReviewComment.
type CommentEntry struct {
	ID        string                  `json:"id"`
	Path      string                  `json:"path"`
	Range     gitreview.LineRange     `json:"range"`
	Body      string                  `json:"body"`
	Anchor    gitreview.CommentAnchor `json:"anchor"`
	AnchorSHA string                  `json:"anchorSha"`
	CreatedAt int64                   `json:"createdAt"`
	Kind      string                  `json:"kind"`
	State     string                  `json:"state"`
	Replies   []CommentReply          `json:"replies"`
	SentAt    *int64                  `json:"sentAt"`
	Origin    string                  `json:"origin"`
}

// CommentReply mirrors @kira/git-ipc's ReviewReply.
type CommentReply struct {
	ID     string `json:"id"`
	Author string `json:"author"` // agent | user
	Body   string `json:"body"`
	At     int64  `json:"at"`
}

// CommentListResult mirrors @kira/git-ipc's review.comment.list result.
type CommentListResult struct {
	At       string         `json:"at"`
	Comments []CommentEntry `json:"comments"`
}

// ToCommentEntry is the wire form of an anchored comment.
func ToCommentEntry(ac gitreview.AnchoredComment) CommentEntry { return toCommentEntry(ac) }

func toCommentEntry(ac gitreview.AnchoredComment) CommentEntry {
	origin := ac.Origin
	if origin == "" {
		origin = gitreview.OriginCommit
	}
	return CommentEntry{
		ID: ac.ID, Origin: origin, Path: ac.Path, Range: ac.Range, Body: ac.Body,
		Anchor: ac.Anchor, AnchorSHA: ac.AnchorSHA, CreatedAt: ac.CreatedAt.UnixMilli(),
		Kind: ac.Kind, State: ac.State, Replies: toCommentReplies(ac.Replies),
		SentAt: millisPtr(ac.SentAt),
	}
}

func toCommentReplies(rs []gitreview.Reply) []CommentReply {
	out := make([]CommentReply, len(rs))
	for i, r := range rs {
		out[i] = CommentReply{ID: r.ID, Author: r.Author, Body: r.Body, At: r.At.UnixMilli()}
	}
	return out
}

func millisPtr(t *time.Time) *int64 {
	if t == nil {
		return nil
	}
	ms := t.UnixMilli()
	return &ms
}

func toCommentEntries(acs []gitreview.AnchoredComment) []CommentEntry {
	out := make([]CommentEntry, 0, len(acs))
	for _, ac := range acs {
		out = append(out, toCommentEntry(ac))
	}
	return out
}

// AddComment is review.comment.add: it validates the snapshot as MarkFile does, then blobOID
// captures tier 0's comparand and the row is anchored to `at`.
func (e *RepoEntry) AddComment(ctx context.Context, branch, path, at string, r gitreview.LineRange, body, kind string) (CommentEntry, error) {
	contentKind, _, lineCount, blobOID, err := e.readSnapshotSource(ctx, at, path)
	if err != nil {
		return CommentEntry{}, err
	}
	if contentKind != gitreview.ContentText {
		return CommentEntry{}, ErrCommentNotText
	}
	if r.End > lineCount {
		return CommentEntry{}, ErrCommentRangeOutOfFile
	}

	stored, err := e.review.AddComment(ctx, e.Summary.RepoID, branch, gitreview.Comment{
		Path: path, Range: r, Body: body, AnchorSHA: at, AnchorBlobOID: blobOID, CreatedAt: time.Now(), Kind: kind,
	})
	if err != nil {
		return CommentEntry{}, err
	}
	return toCommentEntry(gitreview.AnchoredComment{
		Comment: stored, Anchor: gitreview.AnchorExact, Range: stored.Range,
	}), nil
}

// anchoredComments resolves `at` (branch tip when empty), anchors and orders every comment; shared
// by ListComments and ExportComments.
func (e *RepoEntry) anchoredComments(ctx context.Context, branch, at string) (string, []gitreview.AnchoredComment, error) {
	if at == "" {
		tip, err := e.branchTip(ctx, branch)
		if err != nil {
			return "", nil, err
		}
		at = tip
	}

	stored, err := e.review.Comments(ctx, e.Summary.RepoID, branch)
	if err != nil {
		return "", nil, err
	}
	anchored, err := e.anchorAll(ctx, at, stored)
	if err != nil {
		return "", nil, err
	}
	gitreview.SortAnchored(anchored)

	if err := e.review.Touch(ctx, e.Summary.RepoID, branch); err != nil {
		return "", nil, err
	}
	return at, anchored, nil
}

// ListComments is review.comment.list.
func (e *RepoEntry) ListComments(ctx context.Context, branch, at string) (CommentListResult, error) {
	resolvedAt, anchored, err := e.anchoredComments(ctx, branch, at)
	if err != nil {
		return CommentListResult{}, err
	}
	return CommentListResult{At: resolvedAt, Comments: toCommentEntries(anchored)}, nil
}

func (e *RepoEntry) ExportComments(ctx context.Context, branch, at string) (string, string, error) {
	resolvedAt, anchored, err := e.anchoredComments(ctx, branch, at)
	if err != nil {
		return "", "", err
	}
	return resolvedAt, gitreview.FormatComments(branch, anchored), nil
}

// RemoveComment is review.comment.remove: a pass-through plus Touch; the store scopes the delete to
// this session, idempotently.
func (e *RepoEntry) RemoveComment(ctx context.Context, branch string, id string) (bool, error) {
	removed, err := e.review.RemoveComment(ctx, e.Summary.RepoID, branch, id)
	if err != nil {
		return false, err
	}
	if err := e.review.Touch(ctx, e.Summary.RepoID, branch); err != nil {
		return false, err
	}
	return removed, nil
}

// SetCommentState is review.comment.setState.
func (e *RepoEntry) SetCommentState(ctx context.Context, branch string, id string, state string) (bool, error) {
	changed, err := e.review.SetCommentState(ctx, e.Summary.RepoID, branch, id, state)
	if err != nil {
		return false, err
	}
	if err := e.review.Touch(ctx, e.Summary.RepoID, branch); err != nil {
		return false, err
	}
	return changed, nil
}

// ReplyComment is review.comment.reply: the owner's reply, anchored at the branch tip.
func (e *RepoEntry) ReplyComment(ctx context.Context, branch, id, body string) (CommentEntry, error) {
	c, err := e.review.UserReply(ctx, e.Summary.RepoID, branch, id, body, time.Now())
	if err != nil {
		return CommentEntry{}, err
	}
	// The reply is stored: an error from here on would make the owner send it a second time.
	ac := gitreview.AnchoredComment{Comment: c, Anchor: gitreview.AnchorStale, Range: c.Range}
	tip, err := e.branchTip(ctx, branch)
	if err == nil {
		var anchored gitreview.AnchoredComment
		if anchored, err = e.anchorOne(ctx, tip, c, map[string]int{}, map[string][]porcelain.DiffHunk{}); err == nil {
			ac = anchored
		}
	}
	if err != nil {
		slog.Warn("gitsession: anchor replied comment", "scope", "git", "branch", branch, "err", err)
	}
	if err := e.review.Touch(ctx, e.Summary.RepoID, branch); err != nil {
		slog.Warn("gitsession: touch review session", "scope", "git", "branch", branch, "err", err)
	}
	return toCommentEntry(ac), nil
}

// EditComment is review.comment.edit.
func (e *RepoEntry) EditComment(ctx context.Context, branch string, id string, body, kind string) (bool, error) {
	changed, err := e.review.EditComment(ctx, e.Summary.RepoID, branch, id, body, kind)
	if err != nil {
		return false, err
	}
	if err := e.review.Touch(ctx, e.Summary.RepoID, branch); err != nil {
		return false, err
	}
	return changed, nil
}

// ClearComments is review.comment.clear, a pass-through plus Touch.
func (e *RepoEntry) ClearComments(ctx context.Context, branch string) (int, error) {
	n, err := e.review.ClearComments(ctx, e.Summary.RepoID, branch)
	if err != nil {
		return 0, err
	}
	if err := e.review.Touch(ctx, e.Summary.RepoID, branch); err != nil {
		return 0, err
	}
	return n, nil
}

// lineCountAt memoises the snapshot line count per path for one anchorAll call.
func (e *RepoEntry) lineCountAt(ctx context.Context, at, path string, cache map[string]int) (int, error) {
	if n, ok := cache[path]; ok {
		return n, nil
	}
	_, _, n, _, err := e.readSnapshotSource(ctx, at, path)
	if err != nil {
		return 0, err
	}
	cache[path] = n
	return n, nil
}

// anchorAll is the tier machine, run per comment with memos for line counts by path and patches by
// "path\x00anchorSHA".
func (e *RepoEntry) anchorAll(ctx context.Context, at string, cs []gitreview.Comment) ([]gitreview.AnchoredComment, error) {
	lineCounts := make(map[string]int)
	patches := make(map[string][]porcelain.DiffHunk)

	out := make([]gitreview.AnchoredComment, 0, len(cs))
	for _, c := range cs {
		ac, err := e.anchorOne(ctx, at, c, lineCounts, patches)
		if err != nil {
			return nil, err
		}
		out = append(out, ac)
	}
	return out, nil
}

// anchorOne tiers: 0 blob oid equal (exact); 1 anchor sha is an ancestor: project the range through
// a diff (empty means removed); 2 exit 1 or 128: stale, original range kept. Working comments get
// "uncommitted".
func (e *RepoEntry) anchorOne(
	ctx context.Context, at string, c gitreview.Comment,
	lineCounts map[string]int, patches map[string][]porcelain.DiffHunk,
) (gitreview.AnchoredComment, error) {
	if c.Origin == gitreview.OriginWorking {
		// Its range is in worktree coordinates: a commit diff would mis-project it.
		return gitreview.AnchoredComment{Comment: c, Anchor: gitreview.AnchorUncommitted, Range: c.Range}, nil
	}
	currentOID, err := e.blobOID(ctx, at, c.Path)
	if err != nil {
		return gitreview.AnchoredComment{}, err
	}
	if currentOID == c.AnchorBlobOID {
		return gitreview.AnchoredComment{Comment: c, Anchor: gitreview.AnchorExact, Range: c.Range}, nil
	}

	ancestorRes, err := e.runAllowingExit(ctx, porcelain.IsAncestorArgs(c.AnchorSHA, at), 0, 1, 128)
	if err != nil {
		return gitreview.AnchoredComment{}, err
	}
	if ancestorRes.ExitCode != 0 {
		return gitreview.AnchoredComment{Comment: c, Anchor: gitreview.AnchorStale, Range: c.Range}, nil
	}

	patchKey := c.Path + "\x00" + c.AnchorSHA
	hunks, ok := patches[patchKey]
	if !ok {
		raw, rerr := e.runOne(ctx, porcelain.FileDiffArgs(&c.AnchorSHA, at, c.Path, nil))
		if rerr != nil {
			return gitreview.AnchoredComment{}, rerr
		}
		parsed, _, perr := e.parseAndResolve(ctx, raw)
		if perr != nil {
			return gitreview.AnchoredComment{}, perr
		}
		hunks = parsed.Hunks
		patches[patchKey] = hunks
	}

	lineCount, err := e.lineCountAt(ctx, at, c.Path, lineCounts)
	if err != nil {
		return gitreview.AnchoredComment{}, err
	}
	projected := gitreview.ProjectRanges([]gitreview.LineRange{c.Range}, hunks, lineCount)
	if len(projected) == 0 {
		return gitreview.AnchoredComment{Comment: c, Anchor: gitreview.AnchorRemoved, Range: c.Range}, nil
	}
	return gitreview.AnchoredComment{Comment: c, Anchor: gitreview.AnchorProjected, Range: unionRange(projected)}, nil
}

// unionRange envelopes a possibly split projection into the one LineRange a flat comment carries.
func unionRange(rs []gitreview.LineRange) gitreview.LineRange {
	out := rs[0]
	for _, r := range rs[1:] {
		if r.Start < out.Start {
			out.Start = r.Start
		}
		if r.End > out.End {
			out.End = r.End
		}
	}
	return out
}
