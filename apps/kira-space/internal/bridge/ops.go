package bridge

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/in"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// OpsService serves the op log of every module.
type OpsService struct {
	Log *oplog.Log
	// Canceller takes cancels of database ops, and of ids the log has not seen yet. A database op's
	// scheduler remembers a cancel that arrives before the op starts.
	Canceller in.Ops
}

type OpsRecentArgs struct {
	Limit int `json:"limit"`
}

func (s *OpsService) Recent(args OpsRecentArgs) ([]oplog.Record, error) {
	if args.Limit <= 0 {
		return nil, ipcerr.Contract("limit must be positive")
	}
	return s.Log.Recent(args.Limit), nil
}

type OpsCancelArgs struct {
	OpID string `json:"opId"`
}

// Cancel is not an error when the op already finished or is not cancellable.
func (s *OpsService) Cancel(args OpsCancelArgs) error {
	if args.OpID == "" {
		return ipcerr.Required("opId")
	}
	if rec, ok := s.Log.Lookup(args.OpID); ok && rec.Category != oplog.CategoryDB {
		s.Log.Cancel(args.OpID)
		return nil
	}
	if s.Canceller == nil {
		return nil
	}
	_, err := s.Canceller.Cancel(context.Background(), door.OpRef{OpID: args.OpID})
	return err
}

// filesCtx stamps spawns started by a Files-module call.
func filesCtx(ctx context.Context) context.Context {
	return oplog.WithOrigin(ctx, oplog.Origin{Module: oplog.ModuleFiles, Trigger: oplog.TriggerUser, Label: "Kira Space files"})
}

// adeUserCtx stamps spawns started by an ADE UI call, or a phone via AdeTaskService.
func adeUserCtx(ctx context.Context) context.Context {
	return oplog.WithOrigin(ctx, oplog.Origin{Module: oplog.ModuleADE, Trigger: oplog.TriggerUser, Label: "Kira Space ade board"})
}
