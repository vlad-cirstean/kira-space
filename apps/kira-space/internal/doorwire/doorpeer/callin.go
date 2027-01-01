//go:build kiratest

package doorpeer

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/in"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/doorwire"
	"github.com/kirathecat/kira-studio/internal/sidecar/client"
)

// CallIn asks the block behind conn.
func CallIn(conn *client.Conn) doorwire.Block {
	p := peer{conn}
	return doorwire.Block{
		Life: life{p}, Sessions: sessions{p}, Audit: audit{p}, Approvals: approvals{p}, Ops: ops{p},
		Settings: settings{p}, Texts: texts{p}, Environments: environments{p}, Removed: removed{p},
	}
}

// CallKey asks the program behind conn for the storage key.
func CallKey(conn *client.Conn) in.Key { return key{peer{conn}} }

type peer struct{ conn *client.Conn }

func call[R any](ctx context.Context, p peer, method string, args any) (R, error) {
	var result R
	err := p.conn.Call(ctx, method, []any{args}, &result)
	return result, err
}

type (
	life         struct{ p peer }
	sessions     struct{ p peer }
	audit        struct{ p peer }
	approvals    struct{ p peer }
	ops          struct{ p peer }
	settings     struct{ p peer }
	texts        struct{ p peer }
	environments struct{ p peer }
	removed      struct{ p peer }
	key          struct{ p peer }
)

func (k key) Read(ctx context.Context, a door.KeyRead) (door.StorageKey, error) {
	return call[door.StorageKey](ctx, k.p, "DoorKey.Read", a)
}

func (l life) Start(ctx context.Context, a door.LifeStart) (door.Empty, error) {
	return call[door.Empty](ctx, l.p, "DoorLife.Start", a)
}
func (l life) Reconcile(ctx context.Context, a door.LiveRefs) (door.LiveConnections, error) {
	return call[door.LiveConnections](ctx, l.p, "DoorLife.Reconcile", a)
}
func (l life) Stop(ctx context.Context, a door.Empty) (door.Empty, error) {
	return call[door.Empty](ctx, l.p, "DoorLife.Stop", a)
}

func (s sessions) Grant(ctx context.Context, a door.SessionGrant) (door.Grant, error) {
	return call[door.Grant](ctx, s.p, "DoorSessions.Grant", a)
}
func (s sessions) Release(ctx context.Context, a door.GrantRef) (door.Empty, error) {
	return call[door.Empty](ctx, s.p, "DoorSessions.Release", a)
}
func (s sessions) Restore(ctx context.Context, a door.SessionRef) (door.Restored, error) {
	return call[door.Restored](ctx, s.p, "DoorSessions.Restore", a)
}
func (s sessions) Keep(ctx context.Context, a door.SessionSet) (door.Empty, error) {
	return call[door.Empty](ctx, s.p, "DoorSessions.Keep", a)
}
func (s sessions) Port(ctx context.Context, a door.Empty) (door.SessionPort, error) {
	return call[door.SessionPort](ctx, s.p, "DoorSessions.Port", a)
}

func (x audit) ForTask(ctx context.Context, a door.AuditQuery) (door.AuditTrail, error) {
	return call[door.AuditTrail](ctx, x.p, "DoorAudit.ForTask", a)
}

func (x approvals) Answer(ctx context.Context, a door.ApprovalAnswer) (door.Empty, error) {
	return call[door.Empty](ctx, x.p, "DoorApprovals.Answer", a)
}

func (o ops) Cancel(ctx context.Context, a door.OpRef) (door.OpCancelled, error) {
	return call[door.OpCancelled](ctx, o.p, "DoorOps.Cancel", a)
}

func (s settings) Changed(ctx context.Context, a door.Settings) (door.Empty, error) {
	return call[door.Empty](ctx, s.p, "DoorSettings.Changed", a)
}
func (s settings) Check(ctx context.Context, a door.ExecSettings) (door.ExecVerdict, error) {
	return call[door.ExecVerdict](ctx, s.p, "DoorSettings.Check", a)
}

func (x texts) Changed(ctx context.Context, a door.Texts) (door.Empty, error) {
	return call[door.Empty](ctx, x.p, "DoorTexts.Changed", a)
}

func (e environments) RunEnv(ctx context.Context, a door.EnvBinding) (door.RunEnv, error) {
	return call[door.RunEnv](ctx, e.p, "DoorEnvironments.RunEnv", a)
}

func (r removed) Tabs(ctx context.Context, a door.IDs) (door.Empty, error) {
	return call[door.Empty](ctx, r.p, "DoorRemoved.Tabs", a)
}
func (r removed) Tasks(ctx context.Context, a door.IDs) (door.Empty, error) {
	return call[door.Empty](ctx, r.p, "DoorRemoved.Tasks", a)
}
