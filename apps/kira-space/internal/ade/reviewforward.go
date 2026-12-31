package ade

import (
	"context"
	"fmt"
	"log/slog"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/codeworkspace"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

func (b *TaskBoard) reviewStore() (*gitreview.Store, error) {
	if b.deps.Registry == nil || b.deps.Registry.Review == nil {
		return nil, invalid("review is not available")
	}
	return b.deps.Registry.Review, nil
}

func (b *TaskBoard) emitReview(taskID, branchID string) {
	if b.deps.OnReview != nil {
		b.deps.OnReview(adewire.ReviewEvent{TaskID: taskID, BranchID: branchID})
	}
}

// commentAnchors projects every comment of the review session onto the worktree tip, as the review
// window shows them, by id. A failure yields no entry: callers then keep the stored range.
func (b *TaskBoard) commentAnchors(ctx context.Context, entry *gitsession.RepoEntry, tgt adewire.ReviewWindowTarget, head string) map[string]gitsession.CommentEntry {
	out := map[string]gitsession.CommentEntry{}
	listed, err := entry.ListComments(ctx, tgt.Branch, head)
	if err != nil {
		slog.Warn("ade: anchor review comments", "scope", "ade", "branch", tgt.BranchID, "err", err)
		return out
	}
	for _, e := range listed.Comments {
		if e.Origin != gitreview.OriginWorking {
			out[e.ID] = e
		}
	}
	if tgt.Worktree == "" {
		return out
	}
	files, err := codeworkspace.Files(tgt.Worktree)
	if err != nil {
		slog.Warn("ade: open worktree for review comments", "scope", "ade", "branch", tgt.BranchID, "err", err)
		return out
	}
	w := &workingReview{entry: entry, files: files, worktree: tgt.Worktree, head: head, branch: tgt.Branch}
	working, err := entry.ListWorkingComments(ctx, tgt.Branch, func(path string) (gitsession.WorkingContent, error) {
		return w.current(ctx, path)
	})
	if err != nil {
		slog.Warn("ade: anchor uncommitted review comments", "scope", "ade", "branch", tgt.BranchID, "err", err)
		return out
	}
	for _, e := range working {
		out[e.ID] = e
	}
	return out
}

// commentVars words each comment. A range the anchor could not follow (rebase, deleted lines) is
// marked stale: it is where the comment was written.
func commentVars(comments []gitreview.Comment, anchors map[string]gitsession.CommentEntry) []llmprompts.ReviewCommentVar {
	out := make([]llmprompts.ReviewCommentVar, len(comments))
	for i, c := range comments {
		rng, stale := c.Range, false
		if a, ok := anchors[c.ID]; ok {
			rng, stale = a.Range, a.Anchor == gitreview.AnchorStale || a.Anchor == gitreview.AnchorRemoved
		}
		lines := fmt.Sprint(rng.Start)
		if rng.End > rng.Start {
			lines = fmt.Sprintf("%d-%d", rng.Start, rng.End)
		}
		var replies []llmprompts.ReviewReplyVar
		for _, r := range c.Replies {
			author := "You"
			if r.Author == gitreview.AuthorUser {
				author = "User"
			}
			replies = append(replies, llmprompts.ReviewReplyVar{Author: author, Body: r.Body})
		}
		out[i] = llmprompts.ReviewCommentVar{ID: c.ID, Kind: c.Kind, Path: c.Path, Lines: lines, Body: c.Body,
			Uncommitted: c.Origin == gitreview.OriginWorking, Stale: stale, Replies: replies}
	}
	return out
}

// forwardMessage composes the forward message for the branch's unsent comments; task mutex held.
func (b *TaskBoard) forwardMessage(ctx context.Context, tc *taskCtx, sb model.AdeTaskBranch, approve bool) (string, []gitreview.Comment, adewire.ReviewWindowTarget, *gitreview.Store, error) {
	none := adewire.ReviewWindowTarget{}
	if err := b.reviewableBranch(tc, sb); err != nil {
		return "", nil, none, nil, err
	}
	store, err := b.reviewStore()
	if err != nil {
		return "", nil, none, nil, err
	}
	tgt, err := b.reviewTarget(ctx, tc, sb)
	if err != nil {
		return "", nil, none, nil, err
	}
	if err := b.promoteBranchReview(ctx, sb); err != nil {
		return "", nil, none, nil, err
	}
	unsent, err := store.UnsentComments(ctx, tgt.GitRepoID, tgt.Branch)
	if err != nil {
		return "", nil, none, nil, err
	}
	if len(unsent) == 0 && !approve {
		return "", nil, none, nil, invalid("%s", i18n.T("backend.space.ade.reviewStep.noOpen.body", nil))
	}
	var anchors map[string]gitsession.CommentEntry
	if entry, err := b.openRepo(ctx, sb.CodeRepoID); err == nil {
		_, tip, _ := entry.WorktreeHead(ctx, tgt.Worktree)
		anchors = b.commentAnchors(ctx, entry, tgt, tip)
	}
	message := llmprompts.AdeReviewForwardMessage.Text(b.prompts(), llmprompts.ReviewRoundVars{
		Title: taskTitle(tc.task, tc.branches), JiraKey: tc.task.JiraKey, JiraURL: tc.task.JiraURL,
		Repo: tc.nick[sb.CodeRepoID], Branch: sb.Name, Base: tgt.Base, Worktree: tgt.Worktree,
		Comments: commentVars(unsent, anchors), Approve: approve,
	})
	return message, unsent, tgt, store, nil
}

// ReviewForwardText returns the message ForwardReviewComments would send, without sending or
// stamping.
func (b *TaskBoard) ReviewForwardText(ctx context.Context, branchID string) (string, error) {
	sb, err := b.deps.Tasks.GetBranch(branchID)
	if err != nil {
		return "", err
	}
	mu := b.taskMu(sb.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.loadTaskCtx(sb.TaskID)
	if err != nil {
		return "", err
	}
	message, _, _, _, err := b.forwardMessage(ctx, tc, sb, false)
	return message, err
}

// ForwardReviewComments posts the branch's unsent review comments, or an approval, to the task's
// orchestrator as a Kira request, marks them sent and returns their count.
func (b *TaskBoard) ForwardReviewComments(ctx context.Context, args adewire.ForwardReviewArgs) (int, error) {
	sb, err := b.deps.Tasks.GetBranch(args.BranchID)
	if err != nil {
		return 0, err
	}
	mu := b.taskMu(sb.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.loadTaskCtx(sb.TaskID)
	if err != nil {
		return 0, err
	}
	if err := b.reviewableBranch(tc, sb); err != nil {
		return 0, err
	}
	message, unsent, tgt, store, err := b.forwardMessage(ctx, tc, sb, args.Approve)
	if err != nil {
		return 0, err
	}
	sessions, err := b.deps.Sessions.ListRunning(sb.TaskID)
	if err != nil {
		return 0, err
	}
	request := adewire.RequestReview
	if args.Approve {
		request = adewire.RequestApprove
	}
	d := eventData{Text: message, Request: request, BranchID: sb.ID, Branch: sb.Name, Count: len(unsent)}
	if _, err := b.postMessage(sb.TaskID, kiraActor, mailOrchestrator, d, mailTargets(sessions, mailOrchestrator)); err != nil {
		return 0, err
	}
	sent := make([]gitreview.SentComment, len(unsent))
	for i, c := range unsent {
		sent[i] = gitreview.SentComment{ID: c.ID, Body: c.Body}
		for _, r := range c.Replies {
			if r.Author == gitreview.AuthorUser {
				sent[i].UserReplies++
			}
		}
	}
	// The orchestrator has the comments: failing here would invite a second send that posts them
	// again.
	if err := store.MarkSent(ctx, tgt.GitRepoID, tgt.Branch, sent, time.Now()); err != nil {
		slog.Warn("ade: mark forwarded review comments", "scope", "ade", "branch", sb.ID, "err", err)
	}
	b.emitReview(sb.TaskID, sb.ID)
	return len(unsent), nil
}
