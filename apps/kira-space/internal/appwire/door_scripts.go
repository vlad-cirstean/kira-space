package appwire

import (
	"context"
	"database/sql"
	"errors"
	"slices"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/scriptruns"
	"github.com/kirathecat/kira-studio/internal/scripts"
)

// scriptsDoor serves the block's script tools: only MCP-enabled normal scripts and their runs.
type scriptsDoor struct{ w *Wired }

// mcpScript reports whether a script is an MCP-enabled normal script.
func mcpScript(rec scripts.CustomScript) bool {
	return rec.Kind != scripts.KindSmart && rec.MCP != nil && rec.MCP.Enabled
}

func (d scriptsDoor) Exposed(context.Context, door.Empty) (door.ExposedScripts, error) {
	all, err := d.w.runs.Scripts.List()
	if err != nil {
		return door.ExposedScripts{}, ipcerr.InternalErr(err)
	}
	out := door.ExposedScripts{Scripts: []door.ExposedScript{}}
	for _, rec := range all {
		if !mcpScript(rec) {
			continue
		}
		e := door.ExposedScript{ID: rec.ID, Name: rec.Name, Description: rec.MCP.Description, Run: rec.MCP.Run, Mode: rec.MCP.Mode, Params: make([]door.ScriptParam, 0, len(rec.Params))}
		for _, p := range rec.Params {
			e.Params = append(e.Params, door.ScriptParam{
				Name: p.Name, Type: p.Type, Options: p.Options, Default: p.Default, Required: p.Required,
				Secret: p.Secret, Saved: p.Secret && slices.Contains(rec.SavedSecrets, p.Name),
			})
		}
		out.Scripts = append(out.Scripts, e)
	}
	return out, nil
}

// scriptValues maps env entries to approval values, params or environment; a secret keeps no value.
func scriptValues(env []scriptruns.EnvVar, params bool) []door.ScriptValue {
	out := make([]door.ScriptValue, 0, len(env))
	for _, e := range env {
		if params && e.FromEnvironment() {
			continue
		}
		name := e.Name
		if params {
			name = e.FromVar
		}
		v := door.ScriptValue{Name: name, Value: e.Value, Secret: e.Secret, Saved: e.Saved, FromVar: e.FromVar}
		if e.Secret {
			v.Value = ""
		}
		out = append(out, v)
	}
	return out
}

// Plan keeps the script-run service's error: it is the caller's to fix.
func (d scriptsDoor) Plan(_ context.Context, a door.ScriptPlanArgs) (door.ScriptPlan, error) {
	pv, err := d.w.runs.PlanMCP(scriptruns.RunArgs{ScriptID: a.ScriptID, Params: a.Params})
	if err != nil {
		return door.ScriptPlan{}, ipcerr.BadRequest(err.Error())
	}
	return door.ScriptPlan{
		Hash: pv.Hash, Command: pv.Command, Cwd: pv.Dir.Path, Blocker: pv.Blocker, Missing: pv.Missing,
		Params: scriptValues(pv.Env, true), Env: scriptValues(pv.Env, false), EnvSecret: pv.EnvSecret,
	}, nil
}

func (d scriptsDoor) Start(_ context.Context, a door.ScriptStart) (door.ScriptStarted, error) {
	started, err := d.w.runs.StartMCP(scriptruns.StartArgs{RunArgs: scriptruns.RunArgs{ScriptID: a.ScriptID, Params: a.Params}, Hash: a.Hash})
	if err != nil {
		return door.ScriptStarted{}, ipcerr.BadRequest(err.Error())
	}
	return door.ScriptStarted{RunID: started.RunID}, nil
}

func scriptRun(r scriptruns.Run) door.ScriptRun {
	out := door.ScriptRun{
		ID: r.ID, ScriptID: r.ScriptID, ScriptName: r.ScriptName, State: r.State, Trigger: string(r.Trigger),
		StartedAt: r.StartedAt, FinishedAt: r.FinishedAt, Headless: r.TerminalID == "",
	}
	if r.Outcome != nil {
		out.Reason, out.ExitCode = r.Outcome.Reason, r.Outcome.ExitCode
	}
	return out
}

func (d scriptsDoor) Run(_ context.Context, r door.ScriptRunRef) (door.ScriptRunFound, error) {
	run, err := d.w.runs.Runs.Get(r.RunID)
	if errors.Is(err, sql.ErrNoRows) {
		return door.ScriptRunFound{}, nil
	}
	if err != nil {
		return door.ScriptRunFound{}, ipcerr.InternalErr(err)
	}
	return door.ScriptRunFound{Run: scriptRun(run), Found: true}, nil
}

func (d scriptsDoor) Wait(ctx context.Context, r door.ScriptRunRef) (door.ScriptRunResult, error) {
	run, err := d.w.runs.Wait(ctx, r.RunID)
	if err != nil {
		return door.ScriptRunResult{}, ipcerr.InternalErr(err)
	}
	return door.ScriptRunResult{Run: scriptRun(run)}, nil
}

func (d scriptsDoor) Log(_ context.Context, a door.ScriptLogArgs) (door.ScriptLog, error) {
	slice, err := d.w.runs.Runs.QueryLog(a.RunID, scriptruns.LogQuery{FromEnd: a.FromEnd, Limit: a.Limit, Contains: a.Contains})
	if err != nil {
		return door.ScriptLog{}, ipcerr.InternalErr(err)
	}
	lines := make([]door.ScriptLogLine, 0, len(slice.Chunks))
	for _, ch := range slice.Chunks {
		lines = append(lines, door.ScriptLogLine{Seq: ch.Seq, Stream: ch.Stream, Text: ch.Text})
	}
	return door.ScriptLog{Lines: lines, Matched: slice.Matched, Truncated: slice.Truncated}, nil
}

// Live lists only runs of MCP-exposed scripts.
func (d scriptsDoor) Live(context.Context, door.Empty) (door.ScriptLiveRuns, error) {
	runs, err := d.w.runs.Runs.Live()
	if err != nil {
		return door.ScriptLiveRuns{}, ipcerr.InternalErr(err)
	}
	var out door.ScriptLiveRuns
	exposed := map[string]bool{}
	for _, r := range runs {
		ok, seen := exposed[r.ScriptID]
		if !seen {
			rec, err := d.w.runs.Scripts.Get(r.ScriptID)
			if err != nil {
				return door.ScriptLiveRuns{}, ipcerr.InternalErr(err)
			}
			ok = rec != nil && mcpScript(*rec)
			exposed[r.ScriptID] = ok
		}
		if ok {
			out.Runs = append(out.Runs, door.ScriptLiveRun{ID: r.ID, ScriptName: r.ScriptName, State: r.State, Trigger: string(r.Trigger), StartedAt: r.StartedAt})
		}
	}
	return out, nil
}

func (d scriptsDoor) Stop(_ context.Context, r door.ScriptRunRef) (door.Empty, error) {
	if err := d.w.runs.Stop(r.RunID); err != nil {
		return door.Empty{}, ipcerr.InternalErr(err)
	}
	return door.Empty{}, nil
}
