package bridge

import (
	"context"
	"errors"
	"log/slog"
	"os"
	"slices"
	"sync"

	"golang.org/x/sync/errgroup"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/clisetup"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/kiratime"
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
	// Review is false for a CLI whose output is never held (git).
	Review bool `json:"review"`
}

// ExecToolsResult is ExecTools' result.
type ExecToolsResult struct {
	Tools []ExecTool `json:"tools"`
}

// ExecTools lists exec CLIs with install status and rules; probes run the version command only,
// reading no credentials.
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
			Verbs: e.RuleVerbs(), Target: string(e.Target), Effects: effectNames(e.Effects()), Defaults: e.Defaults, Review: !e.NoReview,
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

// Op row statuses, the words the core's log stores.
const (
	opOK        = "ok"
	opError     = "error"
	opCancelled = "cancelled"
)

// ExecRuns records each exec run as a row of the core's operation log, and keeps the running ones:
// the operations tool lists them and the panel's Stop reaches them.
type ExecRuns struct {
	Ops out.Ops

	mu      sync.Mutex
	running []execRun // newest first
}

type execRun struct {
	op     dbmcp.ExecOp
	taskID string
	cancel context.CancelCauseFunc
}

// Record implements execcmd.Recorder. A failed log call is logged and the command still runs.
func (r *ExecRuns) Record(ctx context.Context, note execcmd.OpNote, fn func(context.Context) error) error {
	source := note.Source
	if source == "" {
		source = "MCP exec"
	}
	id := ids.NewID()
	runCtx, cancel := context.WithCancelCause(dbmcp.WithOpID(ctx, id))
	defer cancel(nil)
	if note.Cap.Limit > 0 {
		var stop context.CancelFunc
		runCtx, stop = context.WithTimeoutCause(runCtx, note.Cap.Limit, execcmd.ErrTimeCap)
		defer stop()
	}
	// Listed before the row exists, so an early Stop finds it.
	r.add(execRun{
		op:     dbmcp.ExecOp{ID: id, Kind: note.Binary, Source: source, StartedAt: kiratime.NowISO()},
		taskID: note.TaskID, cancel: cancel,
	})
	defer r.remove(id)
	// The row outlives a call the agent gave up on.
	logCtx := context.WithoutCancel(ctx)
	if _, err := r.Ops.Start(logCtx, door.OpStart{ID: id, Kind: note.Binary, Target: note.Target, Command: note.Command, Source: source, TaskID: note.TaskID}); err != nil {
		slog.Warn("db mcp: log an exec run", "scope", "dbmcp", "err", err)
	}
	err := fn(runCtx)
	end := door.OpFinish{ID: id, Status: opOK}
	switch cause := context.Cause(runCtx); {
	case err == nil:
	case errors.Is(cause, execcmd.ErrStopped):
		end.Status, end.Error = opCancelled, "Stopped by user"
	case errors.Is(cause, execcmd.ErrTimeCap):
		end.Status, end.Error = opError, "Stopped after "+note.Cap.String()
	case ctx.Err() != nil:
		end.Status, end.Error = opCancelled, "Agent call ended"
	default:
		end.Status, end.Error = opError, err.Error()
	}
	r.remove(id)
	if _, ferr := r.Ops.Finish(logCtx, end); ferr != nil {
		slog.Warn("db mcp: finish an exec row", "scope", "dbmcp", "err", ferr)
	}
	return err
}

func (r *ExecRuns) add(run execRun) {
	r.mu.Lock()
	defer r.mu.Unlock()
	r.running = slices.Insert(r.running, 0, run)
}

func (r *ExecRuns) remove(id string) {
	r.mu.Lock()
	defer r.mu.Unlock()
	r.running = slices.DeleteFunc(r.running, func(run execRun) bool { return run.op.ID == id })
}

// RunningExec implements dbmcp.ExecOpsControl.
func (r *ExecRuns) RunningExec(taskID string) []dbmcp.ExecOp {
	r.mu.Lock()
	defer r.mu.Unlock()
	var out []dbmcp.ExecOp
	for _, run := range r.running {
		if run.taskID == taskID {
			out = append(out, run.op)
		}
	}
	return out
}

// StopExec implements dbmcp.ExecOpsControl. It only ends the run's context, so it may be called
// from inside the core's log.
func (r *ExecRuns) StopExec(id string) bool {
	r.mu.Lock()
	defer r.mu.Unlock()
	i := slices.IndexFunc(r.running, func(run execRun) bool { return run.op.ID == id })
	if i < 0 {
		return false
	}
	r.running[i].cancel(execcmd.ErrStopped)
	return true
}
