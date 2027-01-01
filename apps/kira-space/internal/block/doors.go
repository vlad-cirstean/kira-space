package block

import (
	"context"
	"errors"
	"log/slog"

	"github.com/google/uuid"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/in"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/tokenauth"
)

// In is the block as the core calls it, one field per group of door/in.
type In struct {
	Life         in.Life
	Sessions     in.Sessions
	Audit        in.Audit
	Approvals    in.Approvals
	Ops          in.Ops
	Settings     in.Settings
	Texts        in.Texts
	Environments in.Environments
	Removed      in.Removed
}

type (
	lifeDoor         struct{ b *Block }
	sessionsDoor     struct{ b *Block }
	auditDoor        struct{ b *Block }
	approvalsDoor    struct{ b *Block }
	opsDoor          struct{ b *Block }
	settingsDoor     struct{ b *Block }
	textsDoor        struct{ b *Block }
	environmentsDoor struct{ b *Block }
	removedDoor      struct{ b *Block }
)

// Start settles what a quit left, starts the MCP server when enabled, then watches the config
// folders. The home and key it carries are the ones New already got.
func (d lifeDoor) Start(context.Context, door.LifeStart) (door.Empty, error) {
	b := d.b
	b.mu.Lock()
	defer b.mu.Unlock()
	if b.started {
		return door.Empty{}, ipcerr.Contract("the block is already started")
	}
	b.started = true
	if err := b.deps.Repos.DbAudit.ReconcileRunning("app exited"); err != nil {
		slog.Warn("db audit: reconcile", "scope", "startup", "err", err)
	}
	// A failure to start is logged, never fatal.
	bridge.StartDbMcpIfEnabled(b.DbMcp)
	b.detach = bridge.AttachDb(b.deps.Out.Events, bridge.DbSources{Connections: b.deps.Connections})
	b.ApiFiles.Start()
	b.EnvFiles.Start()
	b.deps.ConnectionFiles.Start()
	// An unchanged folder reports nothing, so held connections are announced here.
	b.deps.Connections.SyncNotices()
	return door.Empty{}, nil
}

// Reconcile deletes the history of scratch tabs and the audit trail of tasks that are gone.
func (d lifeDoor) Reconcile(_ context.Context, refs door.LiveRefs) (door.LiveConnections, error) {
	own := d.b.deps.Repos
	err := errors.Join(
		dropScratch(own.ResponseHistory, refs.TabIDs),
		dropScratch(own.GrpcHistory, refs.TabIDs),
		dropGoneTasks(d.b, refs.TaskIDs),
	)
	if err != nil {
		return door.LiveConnections{}, ipcerr.InternalErr(err)
	}
	list, err := d.b.deps.Connections.List()
	if err != nil {
		return door.LiveConnections{}, ipcerr.InternalErr(err)
	}
	ids := make([]string, len(list))
	for i, c := range list {
		ids[i] = c.ID
	}
	return door.LiveConnections{ConnectionIDs: ids}, nil
}

type scratchHistory interface {
	ScratchTabIDs() ([]string, error)
	DeleteScratch(tabIDs []string) error
}

func dropScratch(h scratchHistory, live []string) error {
	ids, err := h.ScratchTabIDs()
	if err != nil {
		return err
	}
	return h.DeleteScratch(without(ids, live))
}

func dropGoneTasks(b *Block, live []string) error {
	ids, err := b.deps.Repos.DbAudit.TaskIDs()
	if err != nil {
		return err
	}
	return b.deps.Repos.DbAudit.DeleteTasks(without(ids, live))
}

func without(ids, live []string) []string {
	keep := make(map[string]bool, len(live))
	for _, id := range live {
		keep[id] = true
	}
	var out []string
	for _, id := range ids {
		if !keep[id] {
			out = append(out, id)
		}
	}
	return out
}

// Stop ends the server and the connections and closes the config folders, once.
func (d lifeDoor) Stop(context.Context, door.Empty) (door.Empty, error) {
	d.b.stopOnce()
	return door.Empty{}, nil
}

func (d sessionsDoor) Grant(_ context.Context, g door.SessionGrant) (door.Grant, error) {
	server, release, err := d.b.DbMcpSessions.Grant(dbmcp.SessionIdentity{
		SessionID: g.SessionID, TaskID: g.TaskID, StepID: g.StepID, RunID: g.RunID, Cwd: g.Cwd,
		Scope: dbmcp.Scope(g.Scope), RunnerPort: g.RunnerPort,
	})
	if err != nil {
		return door.Grant{}, ipcerr.InternalErr(err)
	}
	headers := make(door.SecretMap, len(server.Headers))
	for k, v := range server.Headers {
		headers[k] = door.Secret(v)
	}
	return door.Grant{
		GrantID: d.b.holdRelease(release), Name: server.Name, URL: server.URL, Headers: headers,
		TimeoutMs: server.Timeout.Milliseconds(),
	}, nil
}

func (b *Block) holdRelease(release func()) string {
	id := uuid.NewString()
	b.mu.Lock()
	defer b.mu.Unlock()
	b.releases[id] = release
	return id
}

func (d sessionsDoor) Release(_ context.Context, ref door.GrantRef) (door.Empty, error) {
	d.b.mu.Lock()
	release := d.b.releases[ref.GrantID]
	delete(d.b.releases, ref.GrantID)
	d.b.mu.Unlock()
	if release != nil {
		release()
	}
	return door.Empty{}, nil
}

func (d sessionsDoor) Restore(_ context.Context, s door.SessionRef) (door.Restored, error) {
	rows, err := d.b.deps.Repos.RunnerGrants.List(s.SessionID, tokenauth.KindDB)
	if err != nil {
		return door.Restored{}, ipcerr.InternalErr(err)
	}
	if len(rows) == 0 {
		return door.Restored{}, nil
	}
	release, err := d.b.DbMcpSessions.Restore(s.SessionID)
	if err != nil {
		return door.Restored{}, ipcerr.InternalErr(err)
	}
	return door.Restored{GrantID: d.b.holdRelease(release)}, nil
}

func (d sessionsDoor) Keep(_ context.Context, s door.SessionSet) (door.Empty, error) {
	if err := d.b.deps.Repos.RunnerGrants.PruneKind(tokenauth.KindDB, s.SessionIDs); err != nil {
		return door.Empty{}, ipcerr.InternalErr(err)
	}
	return door.Empty{}, nil
}

func (d sessionsDoor) Port(context.Context, door.Empty) (door.SessionPort, error) {
	return door.SessionPort{Port: d.b.DbMcpSessions.Port()}, nil
}

func (d auditDoor) ForTask(_ context.Context, q door.AuditQuery) (door.AuditTrail, error) {
	calls, total, err := d.b.deps.Repos.DbAudit.ListForTask(q.TaskID, q.Limit)
	if err != nil {
		return door.AuditTrail{}, ipcerr.InternalErr(err)
	}
	out := door.AuditTrail{Calls: make([]door.AuditCall, len(calls)), Total: total}
	for i, c := range calls {
		out.Calls[i] = auditCall(c)
	}
	return out, nil
}

func auditCall(c model.DbAuditCall) door.AuditCall {
	approvals := make([]door.AuditApproval, len(c.Approvals))
	for i, a := range c.Approvals {
		approvals[i] = door.AuditApproval(a)
	}
	return door.AuditCall{
		ID: c.ID, TaskID: c.TaskID, SessionID: c.SessionID, StepID: c.StepID, RunID: c.RunID,
		StartedMs: c.StartedMs, EndedMs: c.EndedMs, Status: c.Status, Tool: c.Tool,
		ConnectionID: c.ConnectionID, ConnectionName: c.ConnectionName, Mode: c.Mode, Target: c.Target,
		Statement: c.Statement, StatementLen: c.StatementLen, StatementWithheld: c.StatementWithheld,
		StatementTruncated: c.StatementTruncated, Summary: c.Summary, Error: c.Error, Approvals: approvals,
	}
}

func (d approvalsDoor) Answer(_ context.Context, a door.ApprovalAnswer) (door.Empty, error) {
	return door.Empty{}, d.b.DbMcp.Approvals.Answer(a.Ref, a.Approve, a.Options)
}

func (d opsDoor) Cancel(ctx context.Context, ref door.OpRef) (door.OpCancelled, error) {
	if (bridge.ExecOps{Log: d.b.DbMcp.OpLog}).StopExec(ref.OpID) {
		return door.OpCancelled{Known: true}, nil
	}
	known, err := d.b.Router().Cancel(ctx, ref.OpID)
	if err != nil {
		return door.OpCancelled{}, ipcerr.InternalErr(err)
	}
	return door.OpCancelled{Known: known}, nil
}

func (d settingsDoor) Changed(_ context.Context, s door.Settings) (door.Empty, error) {
	var m model.Settings
	m.Cache.L2BudgetMb = s.CacheBudgetMb
	d.b.Router().PushCacheConfig(m)
	return door.Empty{}, nil
}

func (d settingsDoor) Check(ctx context.Context, s door.ExecSettings) (door.ExecVerdict, error) {
	return ExecCheck{}.Check(ctx, s)
}

// Changed does nothing: a block in the core's process reads the core's own prompt store.
func (textsDoor) Changed(context.Context, door.Texts) (door.Empty, error) { return door.Empty{}, nil }

func (d environmentsDoor) RunEnv(_ context.Context, b door.EnvBinding) (door.RunEnv, error) {
	env, err := d.b.deps.Environments.RunEnv(b.Binding, b.Shell)
	if err != nil {
		return door.RunEnv{}, err
	}
	var vars door.RunEnvVars
	for _, v := range env.Vars {
		vars = append(vars, door.RunEnvVar{Name: v.Name, Value: door.Secret(v.Value), Secret: v.Secret})
	}
	return door.RunEnv{Name: env.Name, Vars: vars, Skipped: env.Skipped, HasSecret: env.HasSecret}, nil
}

func (d removedDoor) Tabs(_ context.Context, ids door.IDs) (door.Empty, error) {
	own := d.b.deps.Repos
	if err := errors.Join(own.ResponseHistory.DeleteScratch(ids.IDs), own.GrpcHistory.DeleteScratch(ids.IDs)); err != nil {
		return door.Empty{}, ipcerr.InternalErr(err)
	}
	return door.Empty{}, nil
}

func (d removedDoor) Tasks(_ context.Context, ids door.IDs) (door.Empty, error) {
	if err := d.b.deps.Repos.DbAudit.DeleteTasks(ids.IDs); err != nil {
		return door.Empty{}, ipcerr.InternalErr(err)
	}
	return door.Empty{}, nil
}
