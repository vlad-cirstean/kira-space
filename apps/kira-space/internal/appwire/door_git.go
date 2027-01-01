package appwire

import (
	"context"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/internal/agentsandbox"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

type gitDoor struct{ w *Wired }

var errGitNotReady = ipcerr.New(string(ipcerr.CodeUnavailable), "git is not ready yet")

// lateGit holds the task board's git, which is built after the block.
type lateGit struct {
	mu sync.RWMutex
	g  ade.GitExec
}

func (l *lateGit) Bind(g ade.GitExec) {
	l.mu.Lock()
	defer l.mu.Unlock()
	l.g = g
}

func (l *lateGit) get() (ade.GitExec, error) {
	l.mu.RLock()
	defer l.mu.RUnlock()
	if l.g == nil {
		return nil, errGitNotReady
	}
	return l.g, nil
}

func (d gitDoor) Plan(ctx context.Context, a door.GitPlanArgs) (door.GitPlan, error) {
	g, err := d.w.execGit.get()
	if err != nil {
		return door.GitPlan{}, err
	}
	p, err := g.PlanGit(ctx, a.Origin, a.Command)
	if err != nil {
		return door.GitPlan{}, ipcerr.BadRequest(err.Error())
	}
	return p, nil
}

func (d gitDoor) Run(ctx context.Context, a door.GitRunArgs) (door.GitOutcome, error) {
	g, err := d.w.execGit.get()
	if err != nil {
		return door.GitOutcome{}, err
	}
	if op := d.w.blockOps.op(a.OpID); op != nil {
		ctx = oplog.WithOp(ctx, op)
	}
	out, err := g.RunGit(ctx, a.Origin, a.Command)
	if err != nil {
		return door.GitOutcome{}, ipcerr.BadRequest(err.Error())
	}
	return out, nil
}

func (d gitDoor) ProtectedFiles(_ context.Context, a door.GitProtectedArgs) (door.GitProtectedFiles, error) {
	g, err := d.w.execGit.get()
	if err != nil {
		return door.GitProtectedFiles{}, err
	}
	return door.GitProtectedFiles{Paths: g.ProtectedFiles(a.Origin)}, nil
}

func (d gitDoor) WriteProtected(_ context.Context, t door.GitWriteTarget) (door.GitWriteVerdict, error) {
	g, ok, err := agentsandbox.ProbeGit(t.Root)
	if err != nil {
		return door.GitWriteVerdict{}, ipcerr.InternalErr(err)
	}
	return door.GitWriteVerdict{Protected: ok && g.WriteProtected(t.Path)}, nil
}
