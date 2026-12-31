package mobileweb

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
)

// Reader is the read-only slice of the ADE task service the phone sees; *bridge.AdeTaskService
// satisfies it and no write method is listed.
type Reader interface {
	Board(ctx context.Context) (adewire.Board, error)
	History(ctx context.Context) (adewire.HistoryResult, error)
	ChangeRequests(ctx context.Context) (adewire.ChangeRequestsResult, error)
	Sessions(ctx context.Context) (adewire.SessionsResult, error)
	Workflows(ctx context.Context) (adewire.WorkflowsResult, error)
	Repos(ctx context.Context) (adewire.ReposResult, error)
	ReadLog(ctx context.Context, args adewire.ReadLogArgs) (adewire.LogPage, error)
	Timeline(ctx context.Context, args adewire.TaskArgs) (adewire.TaskTimeline, error)
	TaskReviewComments(ctx context.Context, args adewire.TaskArgs) (adewire.TaskReviewComments, error)
	ArchivedTask(ctx context.Context, args adewire.TaskArgs) (adewire.ArchivedTask, error)
	HostProviders(ctx context.Context) (githost.Providers, error)
}

// DeviceStore is the trust store for paired phones (storage/repos.MobileDevicesRepo).
type DeviceStore interface {
	ByID(id string) (repos.MobileDeviceRow, bool, error)
	Insert(row repos.MobileDeviceRow) error
	TouchLastSeen(id string, now int64, ip string) error
	Revoke(id string, now int64) error
}
