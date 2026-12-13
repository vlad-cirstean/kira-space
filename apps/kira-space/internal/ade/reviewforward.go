package ade

import (
	"context"
	"fmt"
	"log/slog"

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

// commentAnchor is a comment's range in the worktree's current content; stale when the anchor could
// not follow the code (rebase, deleted lines), so the range is the one it was written at.
type commentAnchor struct {
	rng   gitreview.LineRange
	stale bool
}

// commentAnchors projects every comment of the review session onto the worktree tip, as the review
// window shows them. A failure yields no entry: commentVars then falls back to the stored range.
func (b *TaskBoard) commentAnchors(ctx context.Context, entry *gitsession.RepoEntry, tgt adewire.ReviewWindowTarget, head string) map[string]commentAnchor {
	out := map[string]commentAnchor{}
	add := func(es []gitsession.CommentEntry) {
		for _, e := range es {
			stale := e.Anchor == gitreview.AnchorStale || e.Anchor == gitreview.AnchorRemoved
			out[e.ID] = commentAnchor{rng: e.Range, stale: stale}
		}
	}
	listed, err := entry.ListComments(ctx, tgt.Branch, head)
	if err != nil {
		slog.Warn("ade: anchor review comments", "scope", "ade", "branch", tgt.BranchID, "err", err)
		return out
	}
	for _, e := range listed.Comments {
		if e.Origin != gitreview.OriginWorking {
			add([]gitsession.CommentEntry{e})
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
	add(working)
	return out
}

func commentVars(comments []gitreview.Comment, anchors map[string]commentAnchor) []llmprompts.ReviewCommentVar {
	out := make([]llmprompts.ReviewCommentVar, len(comments))
	for i, c := range comments {
		rng, stale := c.Range, false
		if a, ok := anchors[c.ID]; ok {
			rng, stale = a.rng, a.stale
		}
		lines := fmt.Sprint(rng.Start)
		if rng.End > rng.Start {
			lines = fmt.Sprintf("%d-%d", rng.Start, rng.End)
		}
		out[i] = llmprompts.ReviewCommentVar{ID: c.ID, Kind: c.Kind, Path: c.Path, Lines: lines, Body: c.Body,
			Uncommitted: c.Origin == gitreview.OriginWorking, Stale: stale}
	}
	return out
}

// forwardMessage composes the forward message for the branch's open comments; task mutex held.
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
	open, err := store.OpenComments(ctx, tgt.GitRepoID, tgt.Branch)
	if err != nil {
		return "", nil, none, nil, err
	}
	if len(open) == 0 && !approve {
		return "", nil, none, nil, invalid("%s", i18n.T("backend.space.ade.reviewStep.noOpen.body", nil))
	}
	var anchors map[string]commentAnchor
	if entry, err := b.openRepo(ctx, sb.CodeRepoID); err == nil {
		_, tip, _ := entry.WorktreeHead(ctx, tgt.Worktree)
		anchors = b.commentAnchors(ctx, entry, tgt, tip)
	}
	message := llmprompts.AdeReviewForwardMessage.Text(b.prompts(), llmprompts.ReviewRoundVars{
		Title: taskTitle(tc.task, tc.branches), JiraKey: tc.task.JiraKey, JiraURL: tc.task.JiraURL,
		Repo: tc.nick[sb.CodeRepoID], Branch: sb.Name, Base: tgt.Base, Worktree: tgt.Worktree,
		Comments: commentVars(open, anchors), Approve: approve,
	})
	return message, open, tgt, store, nil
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

// ForwardReviewComments posts the branch's open review comments, or an approval, to the task's
// orchestrator as a Kira request, removes the comments and returns their count.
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
	message, open, tgt, store, err := b.forwardMessage(ctx, tc, sb, args.Approve)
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
	d := eventData{Text: message, Request: request, BranchID: sb.ID, Branch: sb.Name, Count: len(open)}
	if _, err := b.postMessage(sb.TaskID, kiraActor, mailOrchestrator, d, mailTargets(sessions, mailOrchestrator)); err != nil {
		return 0, err
	}
	ids := make([]string, len(open))
	for i, c := range open {
		ids[i] = c.ID
	}
	// The orchestrator has the comments: failing here would invite a second send that posts them
	// again.
	if len(ids) > 0 {
		if _, err := store.RemoveComments(ctx, tgt.GitRepoID, tgt.Branch, ids); err != nil {
			slog.Warn("ade: remove forwarded review comments", "scope", "ade", "branch", sb.ID, "err", err)
		}
	}
	b.emitReview(sb.TaskID, sb.ID)
	return len(open), nil
}
