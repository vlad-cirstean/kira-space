package mobileweb

import (
	"context"
	"net/http"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
)

// LaunchResult is what a phone learns from a launch or take over: the ADE session id, never the
// terminal id.
type LaunchResult struct {
	SessionID string `json:"sessionId"`
}

// Writer is the phone's write slice of the ADE task service; *bridge.MobileWriter forwards each
// method to the desktop's, so rules and errors match.
type Writer interface {
	CaptureTask(ctx context.Context, args adewire.CaptureTaskArgs) (adewire.Task, error)
	ShelveTask(ctx context.Context, args adewire.ShelveTaskArgs) error
	SetTaskStatus(ctx context.Context, taskID, status string) (adewire.Task, error)
	SetTaskDone(ctx context.Context, taskID string, done bool) (adewire.Task, error)
	// AckSandboxDenial clears the standing sandbox denial; the phone never edits the sandbox.
	AckSandboxDenial(ctx context.Context, args adewire.AckSandboxDenialArgs) error
	// AttachWorktree gives an unattached worktree to a task.
	AttachWorktree(ctx context.Context, args adewire.AttachWorktreeArgs) error
	Send(ctx context.Context, args adewire.SendArgs) error
	// SetReviewCommentState resolves or reopens a review comment; ReplyReviewComment answers it.
	SetReviewCommentState(ctx context.Context, args adewire.ReviewCommentStateArgs) error
	ReplyReviewComment(ctx context.Context, args adewire.ReviewCommentReplyArgs) (gitsession.CommentEntry, error)
	// SendReviewComments posts a branch's unsent comments to the orchestrator.
	SendReviewComments(ctx context.Context, branchID string) (adewire.ForwardReviewResult, error)
	TakeOver(ctx context.Context, args adewire.TakeOverArgs) (LaunchResult, error)
	// StartTask starts the task's orchestrator, opened in a desktop window.
	StartTask(ctx context.Context, taskID string) (LaunchResult, error)
	// MarkSessionSeen clears the finished-not-viewed marker; attaching a terminal is the phone's
	// view.
	MarkSessionSeen(ctx context.Context, args adewire.MarkSessionSeenArgs) (bool, error)
}

// TerminalBroker owns phone-attached agent terminals (internal/mobileterm); Serve upgrades to a
// WebSocket after resolving the ADE session id.
type TerminalBroker interface {
	Serve(w http.ResponseWriter, r *http.Request, dev repos.MobileDeviceRow, sessionID string, authorized func() bool)
	ReleaseDevice(deviceID string)
	ReleaseAll(reason string)
}
