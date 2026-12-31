package ade

import (
	"context"
	"encoding/json"
	"log/slog"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Moves a branch row's review comments between the review session and the row.

// storedComment is one review comment snapshotted on a row.
type storedComment struct {
	Path          string        `json:"path"`
	Start         int           `json:"start"`
	End           int           `json:"end"`
	Body          string        `json:"body"`
	AnchorSHA     string        `json:"anchorSha"`
	AnchorBlobOID string        `json:"anchorBlobOid"`
	Kind          string        `json:"kind"`
	State         string        `json:"state"`
	ID            string        `json:"id"`
	Replies       []storedReply `json:"replies"`
	CreatedAt     int64         `json:"createdAt"`
	SentAt        *int64        `json:"sentAt"`
	// Reply and RepliedAt are read from older snapshots, never written; drop at v0.5.
	Reply     string `json:"reply,omitempty"`
	RepliedAt *int64 `json:"repliedAt,omitempty"`
	// Origin and AnchorContent keep an uncommitted comment intact; older snapshots read as
	// commit-origin.
	Origin        string `json:"origin,omitempty"`
	AnchorContent []byte `json:"anchorContent,omitempty"`
}

type storedReply struct {
	ID     string `json:"id"`
	Author string `json:"author"`
	Body   string `json:"body"`
	At     int64  `json:"at"`
}

// reviewSession is the row's review session key.
func (b *TaskBoard) reviewSession(ctx context.Context, sb model.AdeTaskBranch) (repoID, branch string, err error) {
	entry, err := b.openRepo(ctx, sb.CodeRepoID)
	if err != nil {
		return "", "", err
	}
	branch, _, err = b.reviewSpellings(ctx, entry, sb)
	if err != nil {
		branch = sb.Name
	}
	return entry.Summary.RepoID, branch, nil
}

// snapshotReviewComments stores each row's comments on the row and clears the session; best effort.
func (b *TaskBoard) snapshotReviewComments(ctx context.Context, rows []model.AdeTaskBranch) {
	store, err := b.reviewStore()
	if err != nil {
		return
	}
	for _, sb := range rows {
		if sb.Name == "" {
			continue
		}
		if err := b.snapshotRowComments(ctx, store, sb); err != nil {
			slog.Warn("ade: snapshot review comments", "scope", "ade", "branch", sb.ID, "err", err)
		}
	}
}

func (b *TaskBoard) snapshotRowComments(ctx context.Context, store *gitreview.Store, sb model.AdeTaskBranch) error {
	repoID, branch, err := b.reviewSession(ctx, sb)
	if err != nil {
		return err
	}
	cs, err := store.Comments(ctx, repoID, branch)
	if err != nil {
		return err
	}
	out := make([]storedComment, 0, len(cs))
	for _, c := range cs {
		sc := storedComment{
			ID: c.ID, Path: c.Path, Start: c.Range.Start, End: c.Range.End, Body: c.Body, AnchorSHA: c.AnchorSHA,
			AnchorBlobOID: c.AnchorBlobOID, Kind: c.Kind, State: c.State, CreatedAt: c.CreatedAt.UnixMilli(),
			Origin: c.Origin, AnchorContent: c.AnchorContent,
		}
		for _, r := range c.Replies {
			sc.Replies = append(sc.Replies, storedReply{ID: r.ID, Author: r.Author, Body: r.Body, At: r.At.UnixMilli()})
		}
		if c.SentAt != nil {
			v := c.SentAt.UnixMilli()
			sc.SentAt = &v
		}
		out = append(out, sc)
	}
	raw, err := json.Marshal(out)
	if err != nil {
		return err
	}
	if err := b.deps.Tasks.SetBranchReviewComments(sb.ID, string(raw)); err != nil {
		return err
	}
	if len(cs) > 0 {
		if _, err := store.ClearComments(ctx, repoID, branch); err != nil {
			return err
		}
	}
	// The snapshot now holds the comments: the session goes back to the idle sweep.
	return store.SetPinned(ctx, repoID, branch, false)
}

// storedComments decodes a row's snapshot; ok is false if none.
func storedComments(sb model.AdeTaskBranch) (cs []storedComment, ok bool) {
	if sb.ReviewCommentsJSON == "" {
		return nil, false
	}
	if err := json.Unmarshal([]byte(sb.ReviewCommentsJSON), &cs); err != nil {
		slog.Warn("ade: decode review comments", "scope", "ade", "branch", sb.ID, "err", err)
		return nil, false
	}
	return cs, true
}

// restoreReviewComments moves row snapshots back into their sessions; a failing row keeps its
// snapshot.
func (b *TaskBoard) restoreReviewComments(ctx context.Context, rows []model.AdeTaskBranch) {
	store, err := b.reviewStore()
	if err != nil {
		return
	}
	for _, sb := range rows {
		cs, ok := storedComments(sb)
		if !ok {
			continue
		}
		if err := b.restoreRowComments(ctx, store, sb, cs); err != nil {
			slog.Warn("ade: restore review comments", "scope", "ade", "branch", sb.ID, "err", err)
		}
	}
}

func (b *TaskBoard) restoreRowComments(ctx context.Context, store *gitreview.Store, sb model.AdeTaskBranch, cs []storedComment) error {
	repoID, branch, err := b.reviewSession(ctx, sb)
	if err != nil {
		return err
	}
	if len(cs) > 0 {
		if err := store.SetPinned(ctx, repoID, branch, true); err != nil {
			return err
		}
	}
	comments := make([]gitreview.Comment, len(cs))
	for i, sc := range cs {
		comments[i] = sc.comment()
	}
	if err := store.RestoreComments(ctx, repoID, branch, comments); err != nil {
		return err
	}
	return b.deps.Tasks.SetBranchReviewComments(sb.ID, "")
}

func (sc storedComment) comment() gitreview.Comment {
	c := gitreview.Comment{
		ID: sc.ID, Path: sc.Path, Range: gitreview.LineRange{Start: sc.Start, End: sc.End}, Body: sc.Body,
		AnchorSHA: sc.AnchorSHA, AnchorBlobOID: sc.AnchorBlobOID, CreatedAt: time.UnixMilli(sc.CreatedAt), Kind: sc.Kind,
		State: sc.State, Origin: sc.Origin, AnchorContent: sc.AnchorContent,
	}
	if sc.SentAt != nil {
		t := time.UnixMilli(*sc.SentAt)
		c.SentAt = &t
	}
	for _, r := range sc.Replies {
		c.Replies = append(c.Replies, gitreview.Reply{ID: r.ID, Author: r.Author, Body: r.Body, At: time.UnixMilli(r.At)})
	}
	// Older snapshots hold one agent reply; drop at v0.5.
	if sc.Reply != "" && sc.RepliedAt != nil {
		c.Replies = append(c.Replies, gitreview.Reply{Author: gitreview.AuthorAgent, Body: sc.Reply, At: time.UnixMilli(*sc.RepliedAt)})
	}
	return c
}
