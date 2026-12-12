package ade

import (
	"context"
	"errors"
	"fmt"
	"maps"
	"slices"
	"time"

	"github.com/kirathecat/kira-studio/internal/llmprompts"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentcfg"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/runoutcome"
	"github.com/kirathecat/kira-studio/internal/scripts"
)

// smartStep is a workflow step that runs a smart script: its prompt, tools, model and budget
// replace the step prompt.
type smartStep struct {
	script  scripts.CustomScript
	prompt  string
	env     []string
	dir     string
	timeout time.Duration
	secrets []string
}

// planSmartStep resolves def's smart script for a run on sb; its only side effect is creating the
// script's own folder.
func (b *TaskBoard) planSmartStep(tc *taskCtx, sb model.AdeTaskBranch, path string, def stepDef) (*smartStep, error) {
	fail := func(format string, a ...any) (*smartStep, error) {
		return nil, invalid("smart script %q: %s", def.SmartScript, fmt.Sprintf(format, a...))
	}
	all, err := b.listScripts()
	if err != nil {
		return nil, err
	}
	res, err := b.resolveScriptRef(all, workflowUse, def.SmartScript, def.Params, b.adeVars(tc, sb, path), path)
	if err != nil {
		var r refReason
		if errors.As(err, &r) {
			return fail("%s", r)
		}
		return nil, err
	}
	script, rendered := res.script, res.rendered
	step := &smartStep{script: script, env: res.env, dir: res.dir, timeout: script.Smart.TimeoutDuration(), secrets: res.secrets}
	if def.Timeout != "" {
		step.timeout = parseStepTimeout(def.Timeout)
	}
	body := scripts.PlainText(scripts.Compose(script.Command, rendered))
	files := ""
	v := b.filesVarsFor(tc, def.ID, "", def.Agent, false)
	v.Draft = "" // a smart step needs no draft (see smartStepOf)
	if v.Folder != "" {
		files = "\n" + llmprompts.HeadlessSpaceFiles.Text(b.prompts(), v)
	}
	step.prompt = body + "\n\n" + agentmcp.SpaceNote(b.prompts()) + files + "\n\n" + agentmcp.FinishInstruction(b.prompts(), resultSpecs(def.Results))
	return step, nil
}

// smartStepOf reports whether step stepID runs a smart script; its runs hand over by the ok
// finish's reason, as its tools are its own.
func smartStepOf(tc *taskCtx, stepID string) bool {
	if tc.wf == nil {
		return false
	}
	for _, s := range tc.wf.Steps {
		if s.ID == stepID {
			return s.SmartScript != ""
		}
	}
	return false
}

// secretParams is the step's param values with saved secrets filled from the sealed value; a
// workflow file never carries a secret.
func (b *TaskBoard) secretParams(script scripts.CustomScript, given map[string][]string, file string) (map[string][]string, error) {
	out := make(map[string][]string, len(given))
	maps.Copy(out, given)
	for _, p := range script.Params {
		if p.Secret && len(given[p.Name]) == 0 {
			delete(out, p.Name)
		}
	}
	var want []string
	for _, p := range script.Params {
		if !p.Secret {
			continue
		}
		if len(given[p.Name]) > 0 {
			return nil, fmt.Errorf("%s is a secret param: save its value in the script, not in the %s", p.Name, file)
		}
		if slices.Contains(script.SavedSecrets, p.Name) {
			want = append(want, p.Name)
		}
	}
	if len(want) == 0 {
		return out, nil
	}
	vals, unreadable, err := b.deps.CustomScripts.SecretValues(script.ID)
	if err != nil {
		return nil, err
	}
	for _, n := range want {
		if v, ok := vals[n]; ok {
			out[n] = []string{v}
		} else if e, bad := unreadable[n]; bad {
			return nil, fmt.Errorf("the saved value of %s cannot be read, set it again in the script: %w", n, e)
		}
	}
	return out, nil
}

func (s *smartStep) mcpNames() []string {
	names := make([]string, 0, len(s.script.Smart.MCP))
	for _, c := range s.script.Smart.MCP {
		names = append(names, c.Server)
	}
	return names
}

// checkMCP fails with harness.ErrServerGone when a ticked server is missing from its source (never
// a project's `.mcp.json`): a removed server stops the step.
func (s *smartStep) checkMCP(ctx context.Context, src agentcfg.ServerSource, agent harness.Provider, home string) error {
	names := s.mcpNames()
	if len(names) == 0 {
		return nil
	}
	missing, _, err := src.Missing(ctx, agent, home, names, true)
	if err != nil {
		return err
	}
	if missing != "" {
		return src.Gone(agent, missing)
	}
	return nil
}

func (s *smartStep) spec(agent harness.Provider, base harness.HeadlessSpec, space bool) harness.HeadlessSpec {
	var extra []string
	if space {
		extra = harness.ToolNames(agent, agentmcp.SpaceToolIDs...) // state ends a Space run
	} else {
		extra = harness.ToolNames(agent, agentmcp.FinishStep)
	}
	base.Dir, base.Model, base.MaxBudgetUSD, base.Isolated = s.dir, s.script.Smart.Model, s.script.Smart.MaxBudgetUSD, true
	base.Tools, base.AllowedTools = agent.ToolArgs(s.script.Smart.ToolPolicy(extra))
	base.Config = harness.ConfigNone
	base.Env = append(base.Env, s.env...)
	base.Timeout = s.timeout
	return base
}

// smartOutcome is a smart step's outcome: a finish_step call wins, then the result event, then how
// the process ended.
func (b *TaskBoard) smartOutcome(an runoutcome.Agent, runID string, exit harness.Exit, runErr error, res *harness.Result, step *smartStep, results []adewire.StepResult, lastErr string, resumeLost bool) outcome {
	var out outcome
	if f, finished := b.takeFinish(runID); finished {
		code := exit.Code
		out = fromFinish(f, &code, results)
	} else if lost, ok := lostOutcome(an, resumeLost, lastErr); ok {
		out = lost
	} else if o, ok := agentmcp.ResultOutcome(an, res, exit.Code, step.script.Smart.MaxBudgetUSD); ok {
		out = fromOutcome(model.AdeRunFailed, o.WithLastError(lastErr))
	} else {
		o := runoutcome.ForProcess(agentEnd(an, exit, runErr, formatTimeout(step.timeout))).WithLastError(lastErr)
		out = fromOutcome(model.AdeRunFailed, o)
	}
	out.out.Outcome = agentmcp.ApplyResult(out.out.Outcome, res)
	out.note = out.out.Reason
	return out
}

// workflowSecretParam names the first secret param a smart step of wf carries a value for, or "";
// Save and validation refuse it.
func (b *TaskBoard) workflowSecretParam(wf *adewire.Workflow) (step, param string) {
	if wf == nil || b.deps.CustomScripts == nil {
		return "", ""
	}
	var all []scripts.CustomScript
	listed := false
	for _, st := range wf.Steps {
		if st.SmartScript == "" || len(st.Params) == 0 {
			continue
		}
		if !listed {
			all, _ = b.deps.CustomScripts.List()
			listed = true
		}
		for _, sc := range all {
			if sc.Kind != scripts.KindSmart || sc.Name != st.SmartScript {
				continue
			}
			for _, p := range sc.Params {
				if p.Secret && len(st.Params[p.Name]) > 0 {
					return st.Name, p.Name
				}
			}
		}
	}
	return "", ""
}

func formatTimeout(d time.Duration) string {
	switch {
	case d%time.Hour == 0:
		return fmt.Sprintf("%dh", d/time.Hour)
	case d%time.Minute == 0:
		return fmt.Sprintf("%dm", d/time.Minute)
	}
	return d.String()
}
