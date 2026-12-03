package bridge

import (
	"context"
	"errors"
	"os"

	"golang.org/x/sync/errgroup"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/clisetup"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
)

// ExecToolsArgs is ExecTools' argument; it takes none.
type ExecToolsArgs struct{}

// ExecTool is one CLI exec supports: what it is, whether it is installed, and the rule vocabulary.
type ExecTool struct {
	Binary  string         `json:"binary"`
	Label   string         `json:"label"`
	Builtin bool           `json:"builtin"`
	Setup   clisetup.Setup `json:"setup"` // every OS; the UI picks the running one
	Status  execcmd.Status `json:"status"`
	Verbs   []string       `json:"verbs"`
	Target  string         `json:"target"`
	Effects []string       `json:"effects"` // effects the table can produce, in rank order
	// Defaults is the built-in action per effect.
	Defaults execcmd.Levels `json:"defaults"`
}

// ExecToolsResult is ExecTools' result.
type ExecToolsResult struct {
	Tools []ExecTool `json:"tools"`
}

// ExecTools lists the registered exec CLIs with their install status and rule vocabulary. Each probe is
// one short spawn of the CLI's version command; none reads credentials.
func (s *DbMcpService) ExecTools(ctx context.Context, _ ExecToolsArgs) (ExecToolsResult, error) {
	path := os.Getenv("PATH")
	if s.ExecEnv != nil {
		path = s.ExecEnv().Path
	}
	entries := execcmd.Entries()
	tools := make([]ExecTool, len(entries))
	var g errgroup.Group
	for i, e := range entries {
		tools[i] = ExecTool{
			Binary: e.Binary, Label: e.Label, Builtin: e.Builtin, Setup: e.Setup,
			Verbs: e.RuleVerbs(), Target: string(e.Target), Effects: effectNames(e.Effects()), Defaults: e.Defaults,
		}
		if tools[i].Setup.Steps == nil {
			tools[i].Setup.Steps = []clisetup.Step{}
		}
		g.Go(func() error {
			tools[i].Status = execcmd.Detect(ctx, e, path)
			return nil
		})
	}
	_ = g.Wait() // a probe reports failure in its Status
	return ExecToolsResult{Tools: tools}, nil
}

func effectNames(es []execcmd.Effect) []string {
	out := make([]string, len(es))
	for i, e := range es {
		out[i] = string(e)
	}
	return out
}

// ExecRecorder records each exec run as an op row of category exec on the op log, so the panel lists it
// running with a Stop that ends the run's context.
type ExecRecorder struct {
	Log *oplog.Log
}

// Record implements execcmd.Recorder.
func (r ExecRecorder) Record(ctx context.Context, note execcmd.OpNote, fn func(context.Context) error) error {
	source := note.Source
	if source == "" {
		source = "MCP exec"
	}
	octx := oplog.WithOrigin(ctx, oplog.Origin{Module: oplog.ModuleExec, Trigger: oplog.TriggerMCP, Label: source, TaskID: note.TaskID})
	op := r.Log.Start(octx, oplog.Meta{Category: oplog.CategoryExec, Kind: note.Binary, Subject: note.Target, Source: source})
	op.SetCommand(note.Command)
	runCtx, cancel := context.WithCancelCause(octx)
	defer cancel(nil)
	if note.Cap.Limit > 0 {
		var stop context.CancelFunc
		runCtx, stop = context.WithTimeoutCause(runCtx, note.Cap.Limit, execcmd.ErrTimeCap)
		defer stop()
	}
	op.SetCancel(func() bool { cancel(execcmd.ErrStopped); return true })
	err := fn(oplog.WithOp(runCtx, op))
	switch cause := context.Cause(runCtx); {
	case err == nil:
		op.Finish(oplog.StatusOK, "")
	case errors.Is(cause, execcmd.ErrStopped):
		op.Finish(oplog.StatusCancelled, "Stopped by user")
	case errors.Is(cause, execcmd.ErrTimeCap):
		op.Finish(oplog.StatusError, "Stopped after "+note.Cap.String())
	case ctx.Err() != nil:
		op.Finish(oplog.StatusCancelled, "Agent call ended")
	default:
		op.Finish(oplog.StatusError, err.Error())
	}
	return err
}

// ExecOps lists and stops exec rows of the op log for the operations tool.
type ExecOps struct {
	Log *oplog.Log
}

// RunningExec implements dbmcp.ExecOpsControl.
func (e ExecOps) RunningExec(taskID string) []dbmcp.ExecOp {
	var out []dbmcp.ExecOp
	for _, r := range e.Log.CancellableRunning(taskID) {
		if r.Category == oplog.CategoryExec {
			out = append(out, dbmcp.ExecOp{ID: r.ID, Kind: r.Kind, Source: r.Source, StartedAt: r.StartedAt})
		}
	}
	return out
}

// StopExec implements dbmcp.ExecOpsControl.
func (e ExecOps) StopExec(id string) bool { return e.Log.Cancel(id) }
