package bridge

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/mobileweb"
)

// MobileWriter is the phone's write path, forwarding to the AdeTaskService methods desktop calls so
// rules and errors match; never bound to Wails.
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

// SetTaskStatus builds the patch itself: the phone sets a status and its waiting line only.
func (w *MobileWriter) SetTaskStatus(ctx context.Context, taskID, status, waitingOn string) (adewire.Task, error) {
	return w.Svc.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: taskID, Patch: adewire.TaskPatch{Status: &status, WaitingOn: &waitingOn}})
}

// SetTaskDone builds the patch itself: Mark done and Reopen change the flag and nothing else.
func (w *MobileWriter) SetTaskDone(ctx context.Context, taskID string, done bool) (adewire.Task, error) {
	return w.Svc.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: taskID, Patch: adewire.TaskPatch{Done: &done}})
}

func (w *MobileWriter) SetTaskStep(ctx context.Context, args adewire.SetTaskStepArgs) (adewire.Task, error) {
	return w.Svc.SetTaskStep(ctx, args)
}

func (w *MobileWriter) StartRun(ctx context.Context, args adewire.StartRunArgs) (adewire.StartRunResult, error) {
	return w.Svc.StartRun(ctx, args)
}

func (w *MobileWriter) MarkSessionSeen(ctx context.Context, args adewire.MarkSessionSeenArgs) (bool, error) {
	return w.Svc.MarkSessionSeen(ctx, args)
}

func (w *MobileWriter) Send(ctx context.Context, args adewire.SendArgs) error {
	return w.Svc.Send(ctx, args)
}

// LaunchStep opens the task's interactive step session, then waits for a desktop window to open
// its terminal.
func (w *MobileWriter) LaunchStep(ctx context.Context, args adewire.LaunchStepArgs) (mobileweb.LaunchResult, error) {
	l, err := w.Svc.LaunchStep(ctx, args)
	if err != nil {
		return mobileweb.LaunchResult{}, err
	}
	return w.open(ctx, l, args.TaskID, "")
}

// TakeOver continues a session in an interactive terminal, opened in a desktop window.
func (w *MobileWriter) TakeOver(ctx context.Context, args adewire.TakeOverArgs) (mobileweb.LaunchResult, error) {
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

func (w *MobileWriter) open(ctx context.Context, l adewire.Launch, taskID, branchID string) (mobileweb.LaunchResult, error) {
	if err := w.Launches.Open(ctx, l, taskID, branchID); err != nil {
		return mobileweb.LaunchResult{}, err
	}
	return mobileweb.LaunchResult{SessionID: l.SessionID}, nil
}
