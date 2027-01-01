package appwire

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

type scriptsDoor struct{ w *Wired }

func (d scriptsDoor) control() dbmcp.ScriptControl { return bridge.NewScriptControl(d.w.runs) }

func (d scriptsDoor) runs() dbmcp.ScriptRunControl { return bridge.NewScriptRunControl(d.w.runs) }

func (d scriptsDoor) Exposed(context.Context, door.Empty) (door.ExposedScripts, error) {
	list, err := d.control().Exposed()
	if err != nil {
		return door.ExposedScripts{}, ipcerr.InternalErr(err)
	}
	out := door.ExposedScripts{Scripts: make([]door.ExposedScript, len(list))}
	for i, s := range list {
		params := make([]door.ScriptParam, len(s.Params))
		for j, p := range s.Params {
			params[j] = door.ScriptParam(p)
		}
		out.Scripts[i] = door.ExposedScript{ID: s.ID, Name: s.Name, Description: s.Description, Run: s.Run, Mode: s.Mode, Params: params}
	}
	return out, nil
}

// Plan keeps the script-run service's error: it is the caller's to fix.
func (d scriptsDoor) Plan(_ context.Context, a door.ScriptPlanArgs) (door.ScriptPlan, error) {
	p, err := d.control().Plan(a.ScriptID, a.Params)
	if err != nil {
		return door.ScriptPlan{}, ipcerr.BadRequest(err.Error())
	}
	return door.ScriptPlan{
		Hash: p.Hash, Command: p.Command, Cwd: p.Cwd, Blocker: p.Blocker, Missing: p.Missing,
		Params: scriptValues(p.Params), Env: scriptValues(p.Env), EnvSecret: p.EnvSecret,
	}, nil
}

func scriptValues(list []dbmcp.ApprovalValue) []door.ScriptValue {
	out := make([]door.ScriptValue, len(list))
	for i, v := range list {
		out[i] = door.ScriptValue{Name: v.Name, Value: v.Value, Secret: v.Secret, Saved: v.Saved, FromVar: v.FromVar}
	}
	return out
}

func (d scriptsDoor) Start(_ context.Context, a door.ScriptStart) (door.ScriptStarted, error) {
	id, err := d.control().Start(a.ScriptID, a.Params, a.Hash)
	if err != nil {
		return door.ScriptStarted{}, ipcerr.BadRequest(err.Error())
	}
	return door.ScriptStarted{RunID: id}, nil
}

func scriptRun(r dbmcp.ScriptRun) door.ScriptRun { return door.ScriptRun(r) }

func (d scriptsDoor) Run(_ context.Context, r door.ScriptRunRef) (door.ScriptRunFound, error) {
	run, found, err := d.control().Run(r.RunID)
	if err != nil {
		return door.ScriptRunFound{}, ipcerr.InternalErr(err)
	}
	return door.ScriptRunFound{Run: scriptRun(run), Found: found}, nil
}

func (d scriptsDoor) Wait(ctx context.Context, r door.ScriptRunRef) (door.ScriptRunResult, error) {
	run, err := d.control().Wait(ctx, r.RunID)
	if err != nil {
		return door.ScriptRunResult{}, ipcerr.InternalErr(err)
	}
	return door.ScriptRunResult{Run: scriptRun(run)}, nil
}

func (d scriptsDoor) Log(_ context.Context, a door.ScriptLogArgs) (door.ScriptLog, error) {
	log, err := d.control().Log(a.RunID, dbmcp.ScriptLogQuery{FromEnd: a.FromEnd, Limit: a.Limit, Contains: a.Contains})
	if err != nil {
		return door.ScriptLog{}, ipcerr.InternalErr(err)
	}
	lines := make([]door.ScriptLogLine, len(log.Lines))
	for i, l := range log.Lines {
		lines[i] = door.ScriptLogLine(l)
	}
	return door.ScriptLog{Lines: lines, Matched: log.Matched, Truncated: log.Truncated}, nil
}

func (d scriptsDoor) Live(context.Context, door.Empty) (door.ScriptLiveRuns, error) {
	list, err := d.runs().Live()
	if err != nil {
		return door.ScriptLiveRuns{}, ipcerr.InternalErr(err)
	}
	out := door.ScriptLiveRuns{Runs: make([]door.ScriptLiveRun, len(list))}
	for i, r := range list {
		out.Runs[i] = door.ScriptLiveRun(r)
	}
	return out, nil
}

func (d scriptsDoor) Stop(_ context.Context, r door.ScriptRunRef) (door.Empty, error) {
	if err := d.runs().Stop(r.RunID); err != nil {
		return door.Empty{}, ipcerr.InternalErr(err)
	}
	return door.Empty{}, nil
}
