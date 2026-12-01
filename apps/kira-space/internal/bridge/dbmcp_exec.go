package bridge

import (
	"context"
	"os"

	"golang.org/x/sync/errgroup"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/clisetup"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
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

// ExecRecorder records each exec run as a connectionless op row of kind exec.
type ExecRecorder struct {
	Host *adapterhost.Host
}

// Record implements execcmd.Recorder.
func (r ExecRecorder) Record(ctx context.Context, command string, fn func(context.Context) error) error {
	_, _, err := r.Host.RunOp(ctx, adapterhost.OpSpec{Kind: "exec"}, func(ctx context.Context, op *adapters.OpCtx) (any, error) {
		op.SetCommand(command)
		return nil, fn(ctx)
	})
	return err
}
