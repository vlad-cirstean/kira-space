package gitrpc

import (
	"context"
	"encoding/json"
	"regexp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// Thin dispatch, five handlers: decode, validate, entryFor, one RepoEntry call, marshal.

// objectIDPattern checks `at`: a lowercase sha-1 or sha-256 id.
var objectIDPattern = regexp.MustCompile(`^[0-9a-f]{40}$|^[0-9a-f]{64}$`)

func validObjectID(field, value string) error {
	if !objectIDPattern.MatchString(value) {
		return ipcerr.Contract("gitrpc: %s must be a 40- or 64-character lowercase hex object id", field)
	}
	return nil
}

// validReviewScope validates review.comment.list/.export's branch+at: branch required; at optional
// ("" is the tip), shape-checked when given.
func validReviewScope(branch, at string) error {
	if err := validRefArg("branch", branch); err != nil {
		return err
	}
	if at != "" {
		if err := validObjectID("at", at); err != nil {
			return err
		}
	}
	return nil
}

func (r *Router) handleReviewCommentAdd(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	var body string // set by resolve, read by call — the body is normalised once.
	return handleRepoCall(ctx, c, "review.comment.add", params,
		func(p ReviewCommentAddParams) (string, error) {
			if err := requireNonEmpty("review.comment.add", "repoId", p.RepoID, "path", p.Path); err != nil {
				return "", err
			}
			if err := validRefArg("branch", p.Branch); err != nil {
				return "", err
			}
			if err := validObjectID("at", p.At); err != nil {
				return "", err
			}
			if p.Range.Start < 1 || p.Range.End < p.Range.Start {
				return "", ipcerr.Contract("gitrpc: review.comment.add: range must satisfy 1 <= start <= end")
			}
			if p.Kind != "" && p.Kind != gitreview.CommentKindChange && p.Kind != gitreview.CommentKindQuestion {
				return "", ipcerr.Contract("gitrpc: review.comment.add: kind must be change or question")
			}
			body = gitreview.NormalizeBody(p.Body)
			if body == "" {
				return "", ipcerr.T(ipcerr.CodeBadRequest, "backend.space.gitrpc.commentEmpty.body", nil)
			}
			if len(body) > gitreview.MaxCommentBytes {
				return "", ipcerr.T(ipcerr.CodeBadRequest, "backend.space.gitrpc.commentTooLong.body", nil)
			}
			return p.RepoID, nil
		},
		func(ctx context.Context, entry *gitsession.RepoEntry, p ReviewCommentAddParams) (ReviewCommentAddResult, error) {
			comment, err := entry.AddComment(ctx, p.Branch, p.Path, p.At, p.Range, body, p.Kind)
			if err != nil {
				return ReviewCommentAddResult{}, mapDetailError(err)
			}
			return ReviewCommentAddResult{Comment: comment}, nil
		},
	)
}

func (r *Router) handleReviewCommentList(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	return handleRepoCall(ctx, c, "review.comment.list", params,
		func(p ReviewCommentListParams) (string, error) {
			if err := requireNonEmpty("review.comment.list", "repoId", p.RepoID); err != nil {
				return "", err
			}
			if err := validReviewScope(p.Branch, p.At); err != nil {
				return "", err
			}
			return p.RepoID, nil
		},
		func(ctx context.Context, entry *gitsession.RepoEntry, p ReviewCommentListParams) (json.RawMessage, error) {
			result, err := entry.ListComments(ctx, p.Branch, p.At)
			if err != nil {
				return nil, mapDetailError(err)
			}

			// Unreachable in practice, but this result has no tooLarge arm, so it is an E_TOO_LARGE
			// ipcerr.
			raw, merr := json.Marshal(result)
			if merr != nil {
				return nil, ipcerr.Internal(merr.Error())
			}
			if len(raw) > MaxResultBytes {
				return nil, ipcerr.T(ipcerr.CodeTooLarge, "backend.space.gitrpc.resultTooLarge.body", nil)
			}
			return json.RawMessage(raw), nil
		},
	)
}

func (r *Router) handleReviewCommentRemove(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	return handleRepoCall(ctx, c, "review.comment.remove", params,
		func(p ReviewCommentRemoveParams) (string, error) {
			if err := requireNonEmpty("review.comment.remove", "repoId", p.RepoID); err != nil {
				return "", err
			}
			if err := validRefArg("branch", p.Branch); err != nil {
				return "", err
			}
			if p.ID == "" {
				return "", ipcerr.Contract("gitrpc: review.comment.remove: id must not be empty")
			}
			return p.RepoID, nil
		},
		func(ctx context.Context, entry *gitsession.RepoEntry, p ReviewCommentRemoveParams) (ReviewCommentRemoveResult, error) {
			removed, err := entry.RemoveComment(ctx, p.Branch, p.ID)
			if err != nil {
				return ReviewCommentRemoveResult{}, mapDetailError(err)
			}
			return ReviewCommentRemoveResult{Removed: removed}, nil
		},
	)
}

func (r *Router) handleReviewCommentSetState(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	return handleRepoCall(ctx, c, "review.comment.setState", params,
		func(p ReviewCommentSetStateParams) (string, error) {
			if err := requireNonEmpty("review.comment.setState", "repoId", p.RepoID); err != nil {
				return "", err
			}
			if err := validRefArg("branch", p.Branch); err != nil {
				return "", err
			}
			if p.ID == "" {
				return "", ipcerr.Contract("gitrpc: review.comment.setState: id must not be empty")
			}
			if p.State != gitreview.CommentStateOpen && p.State != gitreview.CommentStateAddressed {
				return "", ipcerr.Contract("gitrpc: review.comment.setState: state must be open or addressed")
			}
			return p.RepoID, nil
		},
		func(ctx context.Context, entry *gitsession.RepoEntry, p ReviewCommentSetStateParams) (ReviewCommentSetStateResult, error) {
			changed, err := entry.SetCommentState(ctx, p.Branch, p.ID, p.State)
			if err != nil {
				return ReviewCommentSetStateResult{}, mapDetailError(err)
			}
			return ReviewCommentSetStateResult{Changed: changed}, nil
		},
	)
}

func (r *Router) handleReviewCommentReply(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	var body string // set by resolve, read by call.
	return handleRepoCall(ctx, c, "review.comment.reply", params,
		func(p ReviewCommentReplyParams) (string, error) {
			if err := requireNonEmpty("review.comment.reply", "repoId", p.RepoID); err != nil {
				return "", err
			}
			if err := validRefArg("branch", p.Branch); err != nil {
				return "", err
			}
			if p.ID == "" {
				return "", ipcerr.Contract("gitrpc: review.comment.reply: id must not be empty")
			}
			body = gitreview.NormalizeBody(p.Body)
			if body == "" {
				return "", ipcerr.T(ipcerr.CodeBadRequest, "backend.space.gitrpc.commentEmpty.body", nil)
			}
			if len(body) > gitreview.MaxCommentBytes {
				return "", ipcerr.T(ipcerr.CodeBadRequest, "backend.space.gitrpc.commentTooLong.body", nil)
			}
			return p.RepoID, nil
		},
		func(ctx context.Context, entry *gitsession.RepoEntry, p ReviewCommentReplyParams) (ReviewCommentReplyResult, error) {
			comment, err := entry.ReplyComment(ctx, p.Branch, p.ID, body)
			if err != nil {
				return ReviewCommentReplyResult{}, mapDetailError(err)
			}
			return ReviewCommentReplyResult{Comment: comment}, nil
		},
	)
}

func (r *Router) handleReviewCommentEdit(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	var body string // set by resolve, read by call.
	return handleRepoCall(ctx, c, "review.comment.edit", params,
		func(p ReviewCommentEditParams) (string, error) {
			if err := requireNonEmpty("review.comment.edit", "repoId", p.RepoID); err != nil {
				return "", err
			}
			if err := validRefArg("branch", p.Branch); err != nil {
				return "", err
			}
			if p.ID == "" {
				return "", ipcerr.Contract("gitrpc: review.comment.edit: id must not be empty")
			}
			if p.Kind != gitreview.CommentKindChange && p.Kind != gitreview.CommentKindQuestion {
				return "", ipcerr.Contract("gitrpc: review.comment.edit: kind must be change or question")
			}
			body = gitreview.NormalizeBody(p.Body)
			if body == "" {
				return "", ipcerr.T(ipcerr.CodeBadRequest, "backend.space.gitrpc.commentEmpty.body", nil)
			}
			if len(body) > gitreview.MaxCommentBytes {
				return "", ipcerr.T(ipcerr.CodeBadRequest, "backend.space.gitrpc.commentTooLong.body", nil)
			}
			return p.RepoID, nil
		},
		func(ctx context.Context, entry *gitsession.RepoEntry, p ReviewCommentEditParams) (ReviewCommentEditResult, error) {
			changed, err := entry.EditComment(ctx, p.Branch, p.ID, body, p.Kind)
			if err != nil {
				return ReviewCommentEditResult{}, mapDetailError(err)
			}
			return ReviewCommentEditResult{Changed: changed}, nil
		},
	)
}

func (r *Router) handleReviewCommentClear(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	return handleRepoCall(ctx, c, "review.comment.clear", params,
		func(p ReviewCommentClearParams) (string, error) {
			if err := requireNonEmpty("review.comment.clear", "repoId", p.RepoID); err != nil {
				return "", err
			}
			if err := validRefArg("branch", p.Branch); err != nil {
				return "", err
			}
			return p.RepoID, nil
		},
		func(ctx context.Context, entry *gitsession.RepoEntry, p ReviewCommentClearParams) (ReviewCommentClearResult, error) {
			n, err := entry.ClearComments(ctx, p.Branch)
			if err != nil {
				return ReviewCommentClearResult{}, mapDetailError(err)
			}
			return ReviewCommentClearResult{Removed: n}, nil
		},
	)
}

func (r *Router) handleReviewCommentExport(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	return handleRepoCall(ctx, c, "review.comment.export", params,
		func(p ReviewCommentExportParams) (string, error) {
			if err := requireNonEmpty("review.comment.export", "repoId", p.RepoID); err != nil {
				return "", err
			}
			if err := validReviewScope(p.Branch, p.At); err != nil {
				return "", err
			}
			return p.RepoID, nil
		},
		func(ctx context.Context, entry *gitsession.RepoEntry, p ReviewCommentExportParams) (json.RawMessage, error) {
			at, text, err := entry.ExportComments(ctx, p.Branch, p.At)
			if err != nil {
				return nil, mapDetailError(err)
			}
			result := ReviewCommentExportResult{At: at, Text: text}

			raw, merr := json.Marshal(result)
			if merr != nil {
				return nil, ipcerr.Internal(merr.Error())
			}
			if len(raw) > MaxResultBytes {
				return nil, ipcerr.T(ipcerr.CodeTooLarge, "backend.space.gitrpc.resultTooLarge.body", nil)
			}
			return json.RawMessage(raw), nil
		},
	)
}
