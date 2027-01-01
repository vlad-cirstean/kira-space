package appwire

import (
	"context"
	"log/slog"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/in"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
)

// blockCancel cancels an operation of the block for the operations panel.
type blockCancel struct{ ops in.Ops }

func (c blockCancel) Cancel(ctx context.Context, opID string) (bool, error) {
	res, err := c.ops.Cancel(ctx, door.OpRef{OpID: opID})
	return res.Known, err
}

// opsDoor keeps the operation log row of each of the block's runs, under the block's id.
type opsDoor struct {
	w   *Wired
	mu  sync.Mutex
	ops map[string]*oplog.Op
}

func (d *opsDoor) Start(ctx context.Context, s door.OpStart) (door.Empty, error) {
	octx := oplog.WithOrigin(ctx, oplog.Origin{Module: oplog.ModuleExec, Trigger: oplog.TriggerMCP, Label: s.Source, TaskID: s.TaskID})
	op := d.w.Git.opLog.Start(octx, oplog.Meta{Category: oplog.CategoryExec, Kind: s.Kind, Subject: s.Target, Source: s.Source})
	op.SetCommand(s.Command)
	op.SetCancel(func() bool {
		res, err := d.w.blockIn.Ops.Cancel(context.Background(), door.OpRef{OpID: s.ID})
		if err != nil {
			slog.Warn("cancel a block operation", "scope", "oplog", "err", err)
		}
		return res.Known
	})
	d.mu.Lock()
	defer d.mu.Unlock()
	if d.ops == nil {
		d.ops = map[string]*oplog.Op{}
	}
	d.ops[s.ID] = op
	return door.Empty{}, nil
}

func (d *opsDoor) Finish(_ context.Context, f door.OpFinish) (door.Empty, error) {
	d.mu.Lock()
	op := d.ops[f.ID]
	delete(d.ops, f.ID)
	d.mu.Unlock()
	op.Finish(f.Status, f.Error)
	return door.Empty{}, nil
}

// op is the row of a run, nil when unknown.
func (d *opsDoor) op(id string) *oplog.Op {
	d.mu.Lock()
	defer d.mu.Unlock()
	return d.ops[id]
}
