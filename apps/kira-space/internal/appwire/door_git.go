package appwire

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/internal/agentsandbox"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

type gitDoor struct{ w *Wired }

var errGitNotReady = ipcerr.New(string(ipcerr.CodeUnavailable), "git is not ready yet")

func gitOrigin(o door.GitOrigin) dbmcp.ApprovalOrigin {
	return dbmcp.ApprovalOrigin{
		Client: o.Client, Cwd: o.Cwd, SessionID: o.SessionID, TaskID: o.TaskID, StepID: o.StepID,
		RunID: o.RunID, CallID: o.CallID,
	}
}

// Plan and Run parse argv again on the board; the block's parsed command is not needed here.
func (d gitDoor) Plan(ctx context.Context, a door.GitPlanArgs) (door.GitPlan, error) {
	if !d.w.execGit.Ready() {
		return door.GitPlan{}, errGitNotReady
	}
	p, err := d.w.execGit.PlanGit(ctx, gitOrigin(a.Origin), a.Argv)
	if err != nil {
		return door.GitPlan{}, ipcerr.BadRequest(err.Error())
	}
	return door.GitPlan(p), nil
}

func (d gitDoor) Run(ctx context.Context, a door.GitRunArgs) (door.GitOutcome, error) {
	if !d.w.execGit.Ready() {
		return door.GitOutcome{}, errGitNotReady
	}
	if op := d.w.blockOps.op(a.OpID); op != nil {
		ctx = oplog.WithOp(ctx, op)
	}
	out, err := d.w.execGit.RunGit(ctx, gitOrigin(a.Origin), a.Argv)
	if err != nil {
		return door.GitOutcome{}, ipcerr.BadRequest(err.Error())
	}
	return door.GitOutcome(out), nil
}

func (d gitDoor) ProtectedFiles(_ context.Context, a door.GitProtectedArgs) (door.GitProtectedFiles, error) {
	if !d.w.execGit.Ready() {
		return door.GitProtectedFiles{}, errGitNotReady
	}
	return door.GitProtectedFiles{Paths: d.w.execGit.ProtectedFiles(gitOrigin(a.Origin))}, nil
}

func (d gitDoor) WriteProtected(_ context.Context, t door.GitWriteTarget) (door.GitWriteVerdict, error) {
	g, ok, err := agentsandbox.ProbeGit(t.Root)
	if err != nil {
		return door.GitWriteVerdict{}, ipcerr.InternalErr(err)
	}
	return door.GitWriteVerdict{Protected: ok && g.WriteProtected(t.Path)}, nil
}
