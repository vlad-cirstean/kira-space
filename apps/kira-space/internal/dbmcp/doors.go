package dbmcp

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// ScriptsOver serves the script and operation tools over the core's door.
func ScriptsOver(s out.Scripts) (ScriptControl, ScriptRunControl) {
	d := doorScripts{s}
	return d, d
}

type doorScripts struct{ s out.Scripts }

func (d doorScripts) Exposed() ([]ExposedScript, error) {
	res, err := d.s.Exposed(context.Background(), door.Empty{})
	if err != nil {
		return nil, ipcerr.Plain(err)
	}
	list := make([]ExposedScript, len(res.Scripts))
	for i, s := range res.Scripts {
		params := make([]ScriptParamInfo, len(s.Params))
		for j, p := range s.Params {
			params[j] = ScriptParamInfo(p)
		}
		list[i] = ExposedScript{ID: s.ID, Name: s.Name, Description: s.Description, Run: s.Run, Mode: s.Mode, Params: params}
	}
	return list, nil
}

func (d doorScripts) Plan(scriptID string, params map[string][]string) (ScriptPlan, error) {
	p, err := d.s.Plan(context.Background(), door.ScriptPlanArgs{ScriptID: scriptID, Params: params})
	if err != nil {
		return ScriptPlan{}, ipcerr.Plain(err)
	}
	return ScriptPlan{
		Hash: p.Hash, Command: p.Command, Cwd: p.Cwd, Blocker: p.Blocker, Missing: p.Missing,
		Params: approvalValuesOf(p.Params), Env: approvalValuesOf(p.Env), EnvSecret: p.EnvSecret,
	}, nil
}

func approvalValuesOf(list []door.ScriptValue) []ApprovalValue {
	values := make([]ApprovalValue, len(list))
	for i, v := range list {
		values[i] = ApprovalValue{Name: v.Name, Value: v.Value, Secret: v.Secret, Saved: v.Saved, FromVar: v.FromVar}
	}
	return values
}

func (d doorScripts) Start(scriptID string, params map[string][]string, hash string) (string, error) {
	res, err := d.s.Start(context.Background(), door.ScriptStart{ScriptID: scriptID, Params: params, Hash: hash})
	if err != nil {
		return "", ipcerr.Plain(err)
	}
	return res.RunID, nil
}

func (d doorScripts) Run(runID string) (ScriptRun, bool, error) {
	res, err := d.s.Run(context.Background(), door.ScriptRunRef{RunID: runID})
	if err != nil {
		return ScriptRun{}, false, ipcerr.Plain(err)
	}
	return ScriptRun(res.Run), res.Found, nil
}

func (d doorScripts) Wait(ctx context.Context, runID string) (ScriptRun, error) {
	res, err := d.s.Wait(ctx, door.ScriptRunRef{RunID: runID})
	if err == nil {
		return ScriptRun(res.Run), nil
	}
	// Across a pipe the caller's time limit ends the call itself, so the run is asked for as it is.
	if ctx.Err() != nil {
		if run, found, runErr := d.Run(runID); runErr == nil && found {
			return run, nil
		}
	}
	return ScriptRun{}, ipcerr.Plain(err)
}

func (d doorScripts) Log(runID string, q ScriptLogQuery) (ScriptLog, error) {
	res, err := d.s.Log(context.Background(), door.ScriptLogArgs{RunID: runID, FromEnd: q.FromEnd, Limit: q.Limit, Contains: q.Contains})
	if err != nil {
		return ScriptLog{}, ipcerr.Plain(err)
	}
	lines := make([]ScriptLogLine, len(res.Lines))
	for i, l := range res.Lines {
		lines[i] = ScriptLogLine(l)
	}
	return ScriptLog{Lines: lines, Matched: res.Matched, Truncated: res.Truncated}, nil
}

func (d doorScripts) Live() ([]LiveRun, error) {
	res, err := d.s.Live(context.Background(), door.Empty{})
	if err != nil {
		return nil, ipcerr.Plain(err)
	}
	runs := make([]LiveRun, len(res.Runs))
	for i, r := range res.Runs {
		runs[i] = LiveRun(r)
	}
	return runs, nil
}

func (d doorScripts) Stop(runID string) error {
	_, err := d.s.Stop(context.Background(), door.ScriptRunRef{RunID: runID})
	return ipcerr.Plain(err)
}

type opIDKey struct{}

// WithOpID names the operation log row that the run in ctx belongs to.
func WithOpID(ctx context.Context, id string) context.Context {
	return context.WithValue(ctx, opIDKey{}, id)
}

// GitOver serves exec's git over the core's door; the command is parsed here, once.
func GitOver(g out.Git) GitExec { return doorGit{g} }

type doorGit struct{ g out.Git }

func parsedGit(argv []string) (door.GitCommand, error) {
	c, err := execcmd.ParseGit(argv)
	if err != nil {
		return door.GitCommand{}, err
	}
	return door.GitCommand{
		Dir: c.Dir, Verb: c.Verb, Sub: c.Sub, Op: c.Op, Effect: string(c.Effect), Branch: c.Branch, From: c.From,
		Path: c.Path, Remote: c.Remote, URL: c.URL, Target: c.Target, Lease: c.Lease, PlusRef: c.PlusRef,
		Flags: c.Flags, Argv: c.Argv,
	}, nil
}

func gitOriginOf(o ApprovalOrigin) door.GitOrigin {
	return door.GitOrigin{
		Client: o.Client, Cwd: o.Cwd, SessionID: o.SessionID, TaskID: o.TaskID, StepID: o.StepID,
		RunID: o.RunID, CallID: o.CallID,
	}
}

func (d doorGit) PlanGit(ctx context.Context, o ApprovalOrigin, argv []string) (GitPlan, error) {
	cmd, err := parsedGit(argv)
	if err != nil {
		return GitPlan{}, err
	}
	p, err := d.g.Plan(ctx, door.GitPlanArgs{Origin: gitOriginOf(o), Command: cmd})
	if err != nil {
		return GitPlan{}, ipcerr.Plain(err)
	}
	return GitPlan(p), nil
}

func (d doorGit) RunGit(ctx context.Context, o ApprovalOrigin, argv []string) (GitOutcome, error) {
	cmd, err := parsedGit(argv)
	if err != nil {
		return GitOutcome{}, err
	}
	opID, _ := ctx.Value(opIDKey{}).(string)
	res, err := d.g.Run(ctx, door.GitRunArgs{Origin: gitOriginOf(o), Command: cmd, OpID: opID})
	if err != nil {
		return GitOutcome{}, ipcerr.Plain(err)
	}
	return GitOutcome(res), nil
}

func (d doorGit) ProtectedFiles(o ApprovalOrigin) ([]string, error) {
	res, err := d.g.ProtectedFiles(context.Background(), door.GitProtectedArgs{Origin: gitOriginOf(o)})
	if err != nil {
		return nil, ipcerr.Plain(err)
	}
	return res.Paths, nil
}

func (d doorGit) WriteProtected(root, path string) (bool, error) {
	res, err := d.g.WriteProtected(context.Background(), door.GitWriteTarget{Root: root, Path: path})
	if err != nil {
		return false, ipcerr.Plain(err)
	}
	return res.Protected, nil
}
