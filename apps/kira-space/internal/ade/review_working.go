package ade

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"io/fs"
	"log/slog"

	"github.com/jellydator/ttlcache/v3"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/codeworkspace"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// Review of a branch's uncommitted worktree; the path comes from the branch row, never the caller.

type workingReview struct {
	entry    *gitsession.RepoEntry
	files    *fileservice.Service // the worktree, opened once
	worktree string
	head     string // worktree HEAD, "" when unborn
	branch   string // review session branch spelling
}

func (b *TaskBoard) workingReview(ctx context.Context, branchID string) (*workingReview, error) {
	entry, sb, worktree, err := b.reviewWorktree(ctx, branchID)
	if err != nil {
		return nil, err
	}
	return b.workingReviewOf(ctx, entry, sb, worktree)
}

// workingReviewOf is workingReview for a worktree reviewWorktree already resolved.
func (b *TaskBoard) workingReviewOf(ctx context.Context, entry *gitsession.RepoEntry, sb model.AdeTaskBranch, worktree string) (*workingReview, error) {
	if worktree == "" {
		return nil, invalid("the branch has no worktree")
	}
	branch, _, err := b.reviewSpellings(ctx, entry, sb)
	if err != nil {
		return nil, err
	}
	_, head, err := entry.WorktreeHead(ctx, worktree)
	if err != nil {
		return nil, err
	}
	files, err := codeworkspace.Files(worktree)
	if err != nil {
		return nil, err
	}
	return &workingReview{entry: entry, files: files, worktree: worktree, head: head, branch: branch}, nil
}

func workingSide(s codeworkspace.DiffSide) gitsession.WorkingContent {
	switch s.Kind {
	case "found":
		if len(s.Text) > gitreview.MaxSnapshotBytes {
			return gitsession.NewWorkingContent(gitreview.ContentTooLarge, nil, len(s.Text))
		}
		return gitsession.NewWorkingContent(gitreview.ContentText, []byte(s.Text), len(s.Text))
	case "binary":
		return gitsession.NewWorkingContent(gitreview.ContentBinary, nil, s.Bytes)
	case "tooLarge":
		return gitsession.NewWorkingContent(gitreview.ContentTooLarge, nil, s.Bytes)
	}
	return gitsession.NewWorkingContent(gitreview.ContentAbsent, nil, 0)
}

// wireHash is the client-echoed content hash; absent content hashes to a fixed token.
func wireHash(c gitsession.WorkingContent) string {
	if c.Hash == "" {
		return "absent"
	}
	return c.Hash
}

// read is both sides of a file, for its diff.
func (w *workingReview) read(ctx context.Context, path string) (head, cur gitsession.WorkingContent, err error) {
	if _, err := w.files.Path(path); err != nil {
		return head, cur, invalid("bad path: %v", err)
	}
	cf := w.entry.CatFile()
	if cf == nil {
		return head, cur, invalid("the repo is closing")
	}
	d, err := codeworkspace.ReadDiffAt(ctx, cf, w.worktree, w.head, path)
	if err != nil {
		return head, cur, err
	}
	return workingSide(d.Head), workingSide(d.Worktree), nil
}

// current is the worktree side alone: review state compares and anchors against it, never HEAD.
func (w *workingReview) current(_ context.Context, path string) (gitsession.WorkingContent, error) {
	if _, err := w.files.Path(path); err != nil {
		return gitsession.WorkingContent{}, invalid("bad path: %v", err)
	}
	side, err := codeworkspace.ReadWorktreeSide(w.files, path)
	if err != nil {
		return gitsession.WorkingContent{}, err
	}
	return workingSide(side), nil
}

type workingStatKey struct {
	root, path string
	size       int64
	mtime      int64
	mode       fs.FileMode
}

// hashOf is the wire hash of the worktree side. A regular file whose stat matches an earlier read
// answers from the per-repo memo without reading content.
func (w *workingReview) hashOf(ctx context.Context, memo *ttlcache.Cache[workingStatKey, string], path string) (string, error) {
	info, err := w.files.Stat(path)
	if err != nil || info.Dir || !info.Mode.IsRegular() {
		c, cerr := w.current(ctx, path)
		if cerr != nil {
			return "", cerr
		}
		return wireHash(c), nil
	}
	key := workingStatKey{root: w.worktree, path: path, size: info.Size, mtime: info.ModTime.UnixNano(), mode: info.Mode}
	if it := memo.Get(key); it != nil {
		return it.Value(), nil
	}
	c, err := w.current(ctx, path)
	if err != nil {
		return "", err
	}
	h := wireHash(c)
	memo.Set(key, h, ttlcache.DefaultTTL)
	return h, nil
}

func (w *workingReview) promote(ctx context.Context) ([]string, error) {
	paths, err := w.entry.PromoteWorkingReview(ctx, w.branch, w.head)
	if paths == nil {
		paths = []string{}
	}
	return paths, err
}

func (b *TaskBoard) promoteBranchReview(ctx context.Context, sb model.AdeTaskBranch) error {
	entry, err := b.openRepo(ctx, sb.CodeRepoID)
	if err != nil {
		return err
	}
	branch, _, err := b.reviewSpellings(ctx, entry, sb)
	if err != nil {
		return err
	}
	worktree, err := b.worktreeOf(ctx, sb)
	if err != nil || worktree == "" {
		return err
	}
	_, head, err := entry.WorktreeHead(ctx, worktree)
	if err != nil {
		return err
	}
	_, err = entry.PromoteWorkingReview(ctx, branch, head)
	return err
}

// ReviewWorkingFile is one uncommitted file's diff with its reviewed ranges.
func (b *TaskBoard) ReviewWorkingFile(ctx context.Context, branchID, path string) (adewire.ReviewWorkingFileReview, error) {
	w, err := b.workingReview(ctx, branchID)
	if err != nil {
		return adewire.ReviewWorkingFileReview{}, err
	}
	head, cur, err := w.read(ctx, path)
	if err != nil {
		return adewire.ReviewWorkingFileReview{}, err
	}
	res, err := w.entry.WorkingFileReview(ctx, w.branch, path, head, cur)
	if err != nil {
		return adewire.ReviewWorkingFileReview{}, err
	}
	return adewire.ReviewWorkingFileReview{
		Path: res.Path, Body: res.Body, ReviewedRanges: res.ReviewedRanges, LineCount: res.LineCount, ContentKind: res.ContentKind,
	}, nil
}

// ReviewWorkingMark marks or unmarks uncommitted files, whole or by ranges.
func (b *TaskBoard) ReviewWorkingMark(ctx context.Context, args adewire.ReviewWorkingMarkArgs) (adewire.ReviewWorkingMarkResult, error) {
	w, err := b.workingReview(ctx, args.BranchID)
	if err != nil {
		return adewire.ReviewWorkingMarkResult{}, err
	}
	// A commit since the last refresh must land before this mark rewrites the head.
	if _, err := w.promote(ctx); err != nil {
		return adewire.ReviewWorkingMarkResult{}, err
	}
	// Check every path before writing any, so a conflict marks nothing.
	cur := make([]gitsession.WorkingContent, len(args.Paths))
	for i, path := range args.Paths {
		c, err := w.current(ctx, path)
		if err != nil {
			return adewire.ReviewWorkingMarkResult{}, err
		}
		if want, ok := args.ContentHashes[path]; ok && want != wireHash(c) {
			return adewire.ReviewWorkingMarkResult{}, ErrWorkingChanged
		}
		cur[i] = c
	}
	files := make([]adewire.ReviewWorkingMarkFile, 0, len(args.Paths))
	for i, path := range args.Paths {
		st, err := w.entry.MarkWorkingFile(ctx, w.branch, path, cur[i], w.head, args.Reviewed, args.Ranges)
		if err != nil {
			return adewire.ReviewWorkingMarkResult{}, err
		}
		files = append(files, adewire.ReviewWorkingMarkFile{Path: path, Review: st})
	}
	return adewire.ReviewWorkingMarkResult{Files: files}, nil
}

// ReviewWorkingComments lists the uncommitted-origin comments anchored to the current worktree.
func (b *TaskBoard) ReviewWorkingComments(ctx context.Context, branchID string) (adewire.ReviewWorkingCommentsResult, error) {
	w, err := b.workingReview(ctx, branchID)
	if err != nil {
		return adewire.ReviewWorkingCommentsResult{}, err
	}
	if _, err := w.promote(ctx); err != nil {
		return adewire.ReviewWorkingCommentsResult{}, err
	}
	cs, err := w.entry.ListWorkingComments(ctx, w.branch, func(path string) (gitsession.WorkingContent, error) {
		return w.current(ctx, path)
	})
	if err != nil {
		return adewire.ReviewWorkingCommentsResult{}, err
	}
	return adewire.ReviewWorkingCommentsResult{Comments: cs}, nil
}

// ReviewWorkingCommentAdd adds a comment on uncommitted text.
func (b *TaskBoard) ReviewWorkingCommentAdd(ctx context.Context, args adewire.ReviewWorkingCommentAddArgs) (gitsession.CommentEntry, error) {
	w, err := b.workingReview(ctx, args.BranchID)
	if err != nil {
		return gitsession.CommentEntry{}, err
	}
	if _, err := w.promote(ctx); err != nil {
		return gitsession.CommentEntry{}, err
	}
	cur, err := w.current(ctx, args.Path)
	if err != nil {
		return gitsession.CommentEntry{}, err
	}
	if args.ContentHash != "" && args.ContentHash != wireHash(cur) {
		return gitsession.CommentEntry{}, ErrWorkingChanged
	}
	return w.entry.AddWorkingComment(ctx, w.branch, args.Path, cur, w.head, args.Range, args.Body, args.Kind)
}

func warnPromote(branchID string, err error) {
	slog.Warn("ade: promote uncommitted review", "scope", "ade", "branch", branchID, "err", err)
}

// ReviewWorkingStamp digests a stat of the listed files (no git, no content read), so a window
// notices edits no agent hook announced.
func (b *TaskBoard) ReviewWorkingStamp(ctx context.Context, branchID string, paths []string) (string, error) {
	_, _, worktree, err := b.reviewWorktree(ctx, branchID)
	if err != nil {
		return "", err
	}
	if worktree == "" {
		return "", nil
	}
	files, err := codeworkspace.Files(worktree)
	if err != nil {
		return "", err
	}
	h := sha256.New()
	for _, p := range paths {
		if _, err := files.Path(p); err != nil {
			return "", invalid("bad path: %v", err)
		}
		fi, err := files.Stat(p)
		switch {
		case errors.Is(err, fs.ErrNotExist):
			fmt.Fprintf(h, "%s\x00absent\n", p)
		case err != nil:
			return "", err
		default:
			fmt.Fprintf(h, "%s\x00%d\x00%d\x00%d\n", p, fi.Size, fi.ModTime.UnixNano(), fi.Mode)
		}
	}
	return hex.EncodeToString(h.Sum(nil)), nil
}

func (b *TaskBoard) workingHashMemo(codeRepoID string) *ttlcache.Cache[workingStatKey, string] {
	caches, _ := b.cachesFor(codeRepoID)
	return caches.hashes
}
