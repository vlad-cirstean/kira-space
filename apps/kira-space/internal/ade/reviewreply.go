package ade

import (
	"context"
	"errors"
	"fmt"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
)

const noSuchComment = agentmcp.ToolError("No review comment with this id in your task. Copy the id from the review message.")

// ReplyComment is an agent's answer to a forwarded comment on a live branch row of its task.
func (b *TaskBoard) ReplyComment(ctx context.Context, call agentmcp.SpaceCall, id, text string, resolve bool) (agentmcp.CommentReplyResult, error) {
	none := agentmcp.CommentReplyResult{}
	body := gitreview.NormalizeBody(text)
	if body == "" || len(body) > gitreview.MaxCommentBytes {
		return none, agentmcp.ToolError(fmt.Sprintf("text needs 1 to %d bytes.", gitreview.MaxCommentBytes))
	}
	mu := b.taskMu(call.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.spaceCtx(call.TaskID)
	if err != nil {
		return none, err
	}
	store, err := b.reviewStore()
	if err != nil {
		return none, toolErr(err)
	}
	repoID, branch, ok, err := store.CommentPlace(ctx, id)
	if err != nil {
		return none, err
	}
	if !ok {
		return none, noSuchComment
	}
	for _, sb := range tc.branches {
		if b.reviewableBranch(tc, sb) != nil {
			continue
		}
		rowRepo, rowBranch, err := b.reviewSession(ctx, sb)
		if err != nil || rowRepo != repoID || rowBranch != branch {
			continue
		}
		c, resolved, err := store.AgentReply(ctx, id, body, resolve, time.Now())
		if errors.Is(err, gitreview.ErrCommentNotFound) {
			return none, noSuchComment
		}
		if err != nil {
			return none, err
		}
		b.emitReview(sb.TaskID, sb.ID)
		return agentmcp.CommentReplyResult{Resolved: resolved, Open: c.State == gitreview.CommentStateOpen}, nil
	}
	return none, noSuchComment
}
