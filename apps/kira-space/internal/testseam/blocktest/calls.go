//go:build kiratest

// Package blocktest is the test calls that reach into the Go block, served by whichever process
// holds it: the backend's test build, or the block's own program.
package blocktest

import (
	"context"
	"slices"
	"strings"
	"sync"
	"sync/atomic"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apifiles/apifilestest"
	goblock "github.com/kirathecat/kira-studio/apps/kira-space/internal/block"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// Test serves the block's calls of testseam.Calls; boundmethods reads its name.
type Test struct {
	block func() *goblock.Block
	// execScale and execPath are the test's exec time cap scale and search path.
	execScale atomic.Pointer[float64]
	execPath  atomic.Pointer[string]
	// grants maps a DbMcpGrant id to what ends it.
	grants sync.Map
}

// New serves the calls over the block block returns, which may be built later.
func New(block func() *goblock.Block) *Test { return &Test{block: block} }

// Duration is a document value the app reads 0 of as its own default: a written 0 is 1 ns, no
// wait. nil stays 0.
func Duration(ms *int64) time.Duration {
	switch {
	case ms == nil:
		return 0
	case *ms == 0:
		return time.Nanosecond
	}
	return time.Duration(*ms) * time.Millisecond
}

// Port is the port the test's block listens on: the document's, else a free one.
func Port(m testopts.DbMcp) int {
	if m.Port != 0 {
		return m.Port
	}
	return dbmcp.EphemeralPort
}

// Wire puts the document's database MCP settings and the exec overrides on the block, before
// anything serves.
func Wire(t *Test, m testopts.DbMcp) {
	svc := t.block().DbMcp
	svc.ExecTimeCapScale = func() float64 {
		if scale := t.execScale.Load(); scale != nil {
			return *scale
		}
		return 0
	}
	if env := svc.ExecEnv; env != nil {
		svc.ExecEnv = func() execcmd.Env {
			out := env()
			if path := t.execPath.Load(); path != nil {
				out.Path = *path
			}
			return out
		}
	}
	svc.Limits = append(svc.Limits, extraLimits(m.ExtraLimits)...)
	if m.HeldPerResultBytes != nil && m.HeldTotalBytes != nil {
		svc.Approvals.SetHeldCaps(*m.HeldPerResultBytes, *m.HeldTotalBytes)
	}
	if m.ApprovalTimeoutMs != nil {
		svc.Approvals.SetTimeout(Duration(m.ApprovalTimeoutMs))
	}
}

// await is wait that ends with ctx; wait then goes on alone.
func await(ctx context.Context, wait func()) error {
	done := make(chan struct{})
	go func() {
		defer close(done)
		wait()
	}()
	select {
	case <-done:
		return nil
	case <-ctx.Done():
		return ctx.Err()
	}
}

func (t *Test) SyncApiFiles(context.Context) error {
	t.block().ApiFiles.Sync()
	t.block().EnvFiles.Sync()
	return nil
}

func (t *Test) seeder() apifilestest.Seeder {
	return apifilestest.Seeder{Store: t.block().ApiFiles, Env: t.block().EnvFiles}
}

func seedVars(in []testseam.SeedVariable) []apifilestest.Var {
	out := make([]apifilestest.Var, len(in))
	for i, v := range in {
		out[i] = apifilestest.Var(v)
	}
	return out
}

func (t *Test) SeedCollection(_ context.Context, a testseam.SeedCollectionArgs) (testseam.SeedResult, error) {
	file, err := t.seeder().AddCollection(a.Name, environments.Binding(a.Binding), seedVars(a.Variables)...)
	return testseam.SeedResult{File: file}, ipcerr.Wrap(err)
}

func (t *Test) SeedEnvironment(_ context.Context, a testseam.SeedEnvironmentArgs) (testseam.SeedResult, error) {
	file, err := t.seeder().AddEnvironment(a.Name, seedVars(a.Variables)...)
	return testseam.SeedResult{File: file}, ipcerr.Wrap(err)
}

func (t *Test) Operations(_ context.Context, a testseam.OperationsArgs) (testseam.OperationsResult, error) {
	var out testseam.OperationsResult
	for _, op := range t.block().Router().RunningOps() {
		out.Running = append(out.Running, testseam.Operation{
			OpID: op.OpID, Kind: op.Kind, Source: op.Source, StartedAt: op.StartedAt, ConnectionID: op.ConnectionID,
		})
	}
	slices.SortFunc(out.Running, func(a, b testseam.Operation) int { return strings.Compare(a.OpID, b.OpID) })
	if a.ConnectionID != "" {
		out.ReadLaneOpen = t.block().Router().ReadLaneOpen(a.ConnectionID)
	}
	return out, nil
}

func (t *Test) CancelOperation(ctx context.Context, a testseam.CancelOperationArgs) (testseam.CancelOperationResult, error) {
	found, err := t.block().Router().Host().CancelOp(ctx, a.OpID)
	return testseam.CancelOperationResult{Found: found}, ipcerr.Wrap(err)
}

func (t *Test) ExecuteWithoutOpID(ctx context.Context, a testseam.ExecuteWithoutOpIDArgs) error {
	_, err := t.block().Router().Execute(ctx, adapterhost.ExecuteRequestWire{
		ConnectionID: a.ConnectionID, Statements: a.Statements,
	})
	return ipcerr.Wrap(err)
}

func (t *Test) SetExec(_ context.Context, a testseam.SetExecArgs) error {
	t.execScale.Store(a.TimeCapScale)
	t.execPath.Store(a.SearchPath)
	return nil
}

func (t *Test) SetHeldCaps(_ context.Context, a testseam.SetHeldCapsArgs) error {
	t.block().DbMcp.Approvals.SetHeldCaps(a.PerResultBytes, a.TotalBytes)
	return nil
}

func (t *Test) KeepVariable(_ context.Context, a testseam.KeepVariableArgs) (keptvars.Meta, error) {
	meta, err := t.block().Kept.Put(keptvars.Put{
		Scope: a.Scope, Name: a.Name, Value: a.Value, Secret: a.Secret, Source: a.Source, Origin: a.Origin,
		TTL: time.Duration(a.TTLMs) * time.Millisecond,
	})
	return meta, ipcerr.Wrap(err)
}

func (t *Test) WaitMaskReview(ctx context.Context, a testseam.WaitMaskReviewArgs) (testseam.WaitMaskReviewResult, error) {
	review := t.block().MaskReview()
	if err := await(ctx, review.Wait); err != nil {
		return testseam.WaitMaskReviewResult{}, err
	}
	return testseam.WaitMaskReviewResult{Pending: review.PendingCount(a.ConnectionID)}, nil
}

// DbMcpGrant grants a database MCP session as the door does, and returns its token.
func (t *Test) DbMcpGrant(_ context.Context, a testseam.DbMcpGrantArgs) (testseam.Grant, error) {
	grant, release, err := t.block().DbMcpSessions.Grant(dbmcp.SessionIdentity{
		SessionID: a.SessionID, TaskID: a.TaskID, StepID: a.StepID, RunID: a.RunID, Cwd: a.Cwd,
		Scope: a.Scope, RunnerPort: a.RunnerPort,
	})
	if err != nil {
		return testseam.Grant{}, ipcerr.Wrap(err)
	}
	id := ids.NewID()
	t.grants.Store(id, release)
	return testseam.Grant{
		ID: id, URL: grant.URL, Token: strings.TrimPrefix(string(grant.Headers["Authorization"]), "Bearer "),
	}, nil
}

// Release ends a grant of DbMcpGrant.
func (t *Test) Release(_ context.Context, a testseam.HoldArgs) error {
	if release, ok := t.grants.LoadAndDelete(a.ID); ok {
		release.(func())()
	}
	return nil
}
