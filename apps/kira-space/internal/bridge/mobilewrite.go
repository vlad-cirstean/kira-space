package bridge

import (
	"cmp"
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/mobileweb"
)

// MobileWriter is the phone's write path, forwarding to the AdeTaskService methods desktop calls so
// rules and errors match; never bound.
type MobileWriter struct {
	Svc      *AdeTaskService
	Launches *WindowLaunches
}

var _ mobileweb.Writer = (*MobileWriter)(nil)

func (w *MobileWriter) CaptureTask(ctx context.Context, args adewire.CaptureTaskArgs) (adewire.Task, error) {
	return w.Svc.CaptureTask(ctx, args)
}

func (w *MobileWriter) ShelveTask(ctx context.Context, args adewire.ShelveTaskArgs) error {
	return w.Svc.ShelveTask(ctx, args)
}

// SetTaskStatus builds the patch itself: the phone sets a waiting line only.
func (w *MobileWriter) SetTaskStatus(ctx context.Context, taskID, status string) (adewire.Task, error) {
	return w.Svc.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: taskID, Patch: adewire.TaskPatch{Status: &status}})
}

// SetTaskDone builds the patch itself: Mark done and Reopen change the flag and nothing else.
func (w *MobileWriter) SetTaskDone(ctx context.Context, taskID string, done bool) (adewire.Task, error) {
	return w.Svc.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: taskID, Patch: adewire.TaskPatch{Done: &done}})
}

func (w *MobileWriter) AckSandboxDenial(ctx context.Context, args adewire.AckSandboxDenialArgs) error {
	return w.Svc.AckSandboxDenial(ctx, args)
}

func (w *MobileWriter) AttachWorktree(ctx context.Context, args adewire.AttachWorktreeArgs) error {
	return w.Svc.AttachWorktree(ctx, args)
}

func (w *MobileWriter) MarkSessionSeen(ctx context.Context, args adewire.MarkSessionSeenArgs) (bool, error) {
	return w.Svc.MarkSessionSeen(ctx, args)
}

func (w *MobileWriter) Send(ctx context.Context, args adewire.SendArgs) error {
	return w.Svc.Send(ctx, args)
}

func (w *MobileWriter) SetReviewCommentState(ctx context.Context, args adewire.ReviewCommentStateArgs) error {
	if err := cmp.Or(validateAdeItemID(args.BranchID, "branchId"), validateAdeItemID(args.ID, "id")); err != nil {
		return err
	}
	return adeTaskError(w.Svc.Engine.SetReviewCommentState(adeUserCtx(ctx), args.BranchID, args.ID, args.State))
}

func (w *MobileWriter) ReplyReviewComment(ctx context.Context, args adewire.ReviewCommentReplyArgs) (gitsession.CommentEntry, error) {
	if err := cmp.Or(validateAdeItemID(args.BranchID, "branchId"), validateAdeItemID(args.ID, "id")); err != nil {
		return gitsession.CommentEntry{}, err
	}
	c, err := w.Svc.Engine.ReplyReviewComment(adeUserCtx(ctx), args.BranchID, args.ID, args.Text)
	return c, adeTaskError(err)
}

func (w *MobileWriter) SendReviewComments(ctx context.Context, branchID string) (adewire.ForwardReviewResult, error) {
	return w.Svc.ForwardReviewComments(ctx, adewire.ForwardReviewArgs{BranchID: branchID})
}

// TakeOver continues a session in an interactive terminal, opened in a desktop window.
func (w *MobileWriter) TakeOver(ctx context.Context, args adewire.TakeOverArgs) (mobileweb.LaunchResult, error) {
	if err := w.Launches.Require(); err != nil {
		return mobileweb.LaunchResult{}, err
	}
	l, err := w.Svc.TakeOver(ctx, args)
	if err != nil {
		return mobileweb.LaunchResult{}, err
	}
	// The window shows the new session under the old one's task; a failed lookup only loses that
	// selection.
	var taskID, branchID string
	if res, err := w.Svc.Sessions(ctx); err == nil {
		for _, s := range res.Sessions {
			if s.ID == args.SessionID {
				taskID, branchID = s.TaskID, s.BranchID
				break
			}
		}
	}
	return w.open(ctx, l, taskID, branchID)
}

// StartTask starts the task's orchestrator, opened in a desktop window selecting the task.
func (w *MobileWriter) StartTask(ctx context.Context, taskID string) (mobileweb.LaunchResult, error) {
	if err := w.Launches.Require(); err != nil {
		return mobileweb.LaunchResult{}, err
	}
	l, err := w.Svc.StartTask(ctx, adewire.StartTaskArgs{TaskID: taskID})
	if err != nil {
		return mobileweb.LaunchResult{}, err
	}
	return w.open(ctx, l, taskID, "")
}

func (w *MobileWriter) open(ctx context.Context, l adewire.Launch, taskID, branchID string) (mobileweb.LaunchResult, error) {
	if err := w.Launches.Open(ctx, l, taskID, branchID); err != nil {
		return mobileweb.LaunchResult{}, err
	}
	return mobileweb.LaunchResult{SessionID: l.SessionID}, nil
}
