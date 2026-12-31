package ade

import (
	"context"
	"errors"
	"log/slog"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// TaskReviewComments lists the task's review comment threads per branch row. A row without comments
// costs no git call.
func (b *TaskBoard) TaskReviewComments(ctx context.Context, taskID string) (adewire.TaskReviewComments, error) {
	out := adewire.TaskReviewComments{Branches: []adewire.ReviewBranchComments{}}
	store, err := b.reviewStore()
	if err != nil {
		return out, err
	}
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		return out, err
	}
	commented := map[string][]string{}
	for _, sb := range tc.branches {
		if sb.Name == "" {
			continue
		}
		entry, err := b.openRepo(ctx, sb.CodeRepoID)
		if err != nil {
			slog.Warn("ade: review comments", "scope", "ade", "branch", sb.ID, "err", err)
			continue
		}
		repoID := entry.Summary.RepoID
		branches, ok := commented[repoID]
		if !ok {
			if branches, err = store.CommentedBranches(ctx, repoID); err != nil {
				return out, err
			}
			commented[repoID] = branches
		}
		key, ok := sessionKey(ctx, entry, branches, sb.Name)
		if !ok {
			continue
		}
		row, err := b.branchThreads(ctx, tc, store, entry, sb, key)
		if err != nil {
			return out, err
		}
		if len(row.Comments) > 0 {
			out.Branches = append(out.Branches, row)
		}
	}
	return out, nil
}

// sessionKey finds the review session of a branch: its name, else a remote-qualified spelling.
func sessionKey(ctx context.Context, entry *gitsession.RepoEntry, keys []string, name string) (string, bool) {
	if slices.Contains(keys, name) {
		return name, true
	}
	if len(keys) == 0 {
		return "", false
	}
	remotes, err := entry.Remotes(ctx)
	if err != nil {
		slog.Warn("ade: review comments remotes", "scope", "ade", "branch", name, "err", err)
		return "", false
	}
	for _, remote := range remotes {
		if key := remote + "/" + name; slices.Contains(keys, key) {
			return key, true
		}
	}
	return "", false
}

// branchThreads is one row's threads, anchored as the review window shows them; a failed git read
// leaves the stored ranges under the branch key found.
func (b *TaskBoard) branchThreads(ctx context.Context, tc *taskCtx, store *gitreview.Store, entry *gitsession.RepoEntry, sb model.AdeTaskBranch, key string) (adewire.ReviewBranchComments, error) {
	row := adewire.ReviewBranchComments{
		BranchID: sb.ID, Repo: tc.nick[sb.CodeRepoID], Branch: sb.Name, GitRepoID: entry.Summary.RepoID,
	}
	if err := b.reviewableBranch(tc, sb); err != nil {
		row.SendBlocked = strings.TrimPrefix(err.Error(), ErrInvalidInput.Error()+": ")
	}
	tgt, targetErr := b.reviewTarget(ctx, tc, sb)
	if targetErr != nil {
		slog.Warn("ade: review comments target", "scope", "ade", "branch", sb.ID, "err", targetErr)
	} else {
		key = tgt.Branch
	}
	stored, err := store.Comments(ctx, row.GitRepoID, key)
	if err != nil || len(stored) == 0 {
		return row, err
	}
	var anchors map[string]gitsession.CommentEntry
	if targetErr == nil {
		_, tip, _ := entry.WorktreeHead(ctx, tgt.Worktree)
		anchors = b.commentAnchors(ctx, entry, tgt, tip)
	}
	for _, c := range stored {
		e, ok := anchors[c.ID]
		if !ok {
			anchor := gitreview.AnchorStale
			if c.Origin == gitreview.OriginWorking {
				anchor = gitreview.AnchorUncommitted
			}
			e = gitsession.ToCommentEntry(gitreview.AnchoredComment{Comment: c, Anchor: anchor, Range: c.Range})
		}
		if c.State == gitreview.CommentStateOpen && c.SentAt == nil {
			row.Unsent++
		}
		row.Comments = append(row.Comments, e)
	}
	return row, nil
}

// withReviewRow runs fn under the task mutex with the branch row's review session.
func (b *TaskBoard) withReviewRow(ctx context.Context, branchID string, fn func(entry *gitsession.RepoEntry, branch string) error) error {
	sb, err := b.deps.Tasks.GetBranch(branchID)
	if err != nil {
		return err
	}
	mu := b.taskMu(sb.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.loadTaskCtx(sb.TaskID)
	if err != nil {
		return err
	}
	if err := b.reviewableBranch(tc, sb); err != nil {
		return err
	}
	tgt, err := b.reviewTarget(ctx, tc, sb)
	if err != nil {
		return err
	}
	entry, err := b.openRepo(ctx, sb.CodeRepoID)
	if err != nil {
		return err
	}
	if err := fn(entry, tgt.Branch); err != nil {
		return err
	}
	b.emitReview(sb.TaskID, sb.ID)
	return nil
}

func errCommentGone() error {
	return invalid("%s", i18n.T("backend.space.gitrpc.commentGone.body", nil))
}

// SetReviewCommentState resolves or reopens a comment from the phone; reopening clears its sent
// stamp.
func (b *TaskBoard) SetReviewCommentState(ctx context.Context, branchID, id, state string) error {
	if state != gitreview.CommentStateOpen && state != gitreview.CommentStateAddressed {
		return invalid("state must be open or addressed")
	}
	return b.withReviewRow(ctx, branchID, func(entry *gitsession.RepoEntry, branch string) error {
		changed, err := entry.SetCommentState(ctx, branch, id, state)
		if err == nil && !changed {
			return errCommentGone()
		}
		return err
	})
}

// ReplyReviewComment adds the owner's reply from the phone.
func (b *TaskBoard) ReplyReviewComment(ctx context.Context, branchID, id, text string) (gitsession.CommentEntry, error) {
	var out gitsession.CommentEntry
	body := gitreview.NormalizeBody(text)
	if body == "" {
		return out, invalid("%s", i18n.T("backend.space.gitrpc.commentEmpty.body", nil))
	}
	if len(body) > gitreview.MaxCommentBytes {
		return out, invalid("%s", i18n.T("backend.space.gitrpc.commentTooLong.body", nil))
	}
	err := b.withReviewRow(ctx, branchID, func(entry *gitsession.RepoEntry, branch string) error {
		var err error
		out, err = entry.ReplyComment(ctx, branch, id, body)
		if errors.Is(err, gitreview.ErrCommentNotFound) {
			return errCommentGone()
		}
		return err
	})
	return out, err
}
