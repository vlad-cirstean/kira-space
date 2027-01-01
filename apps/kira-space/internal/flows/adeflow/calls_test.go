package adeflow_test

import (
	"context"
	"encoding/json"
	"errors"
	"regexp"
	"strings"
	"sync"
	"testing"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/livework"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
)

// boardTools calls the agent tools as the session a SpaceCall describes would.
type boardTools struct {
	t   *testing.T
	app *wireapp.App

	mu sync.Mutex
	by map[agentmcp.SpaceCall]*mcp.ClientSession
	// ids are the grants behind by.
	ids []string
}

func tools(t *testing.T, app *wireapp.App) *boardTools {
	return &boardTools{t: t, app: app, by: map[agentmcp.SpaceCall]*mcp.ClientSession{}}
}

func grantArgs(call agentmcp.SpaceCall) testseam.AgentGrantArgs {
	orchestrator := call.Role == agentmcp.RoleOrchestrator
	return testseam.AgentGrantArgs{
		TaskID: call.TaskID, RunID: call.RunID, StepID: call.StepID, SessionID: call.SessionID, Role: call.Role,
		Space: true, Spawn: orchestrator, SpawnAgents: true,
	}
}

// session is the agent-tool client of call's grant. Call it on the test goroutine.
func (b *boardTools) session(call agentmcp.SpaceCall) *mcp.ClientSession {
	b.t.Helper()
	b.mu.Lock()
	defer b.mu.Unlock()
	if s := b.by[call]; s != nil {
		return s
	}
	grant, err := b.app.Test.AgentGrant(ctx, grantArgs(call))
	if err != nil {
		b.t.Fatalf("AgentGrant %+v: %v", call, err)
	}
	s := b.app.AgentTools(grant)
	b.by[call] = s
	b.ids = append(b.ids, grant.ID)
	return s
}

// release ends the grants, for a test where a registered agent that runs no tool counts.
func (b *boardTools) release() {
	b.t.Helper()
	b.mu.Lock()
	defer b.mu.Unlock()
	for _, id := range b.ids {
		if err := b.app.Test.Release(ctx, testseam.HoldArgs{ID: id}); err != nil {
			b.t.Fatalf("release grant: %v", err)
		}
	}
	b.ids, b.by = nil, map[agentmcp.SpaceCall]*mcp.ClientSession{}
}

// OnStop is the text a stop of the session would yield.
func (b *boardTools) OnStop(sessionID string) string {
	b.t.Helper()
	r, err := b.app.Test.StopCheck(ctx, testseam.SessionArgs{SessionID: sessionID})
	if err != nil {
		b.t.Fatalf("StopCheck: %v", err)
	}
	return r.Text
}

// StopAnswer is what Kira answers the session's stop hook.
func (b *boardTools) StopAnswer(sessionID string) string {
	b.t.Helper()
	r, err := b.app.Test.StopAnswer(ctx, testseam.SessionArgs{SessionID: sessionID})
	if err != nil {
		b.t.Fatalf("StopAnswer: %v", err)
	}
	return r.Text
}

// held is the runner sessions the desktop follows.
func held(t *testing.T, app *wireapp.App) []livework.Item {
	t.Helper()
	res, err := app.Test.RunnerHeld(ctx, testseam.RunnerHeldArgs{})
	if err != nil {
		t.Fatalf("RunnerHeld: %v", err)
	}
	return res.Items
}

// keeps reports whether a quit that keeps work would leave item running.
func keeps(t *testing.T, app *wireapp.App, item livework.Item) bool {
	t.Helper()
	res, err := app.Test.RunnerHeld(ctx, testseam.RunnerHeldArgs{Item: &item})
	if err != nil {
		t.Fatalf("RunnerHeld: %v", err)
	}
	return res.Keeps
}

// workTotal is every counted item of a summary.
func workTotal(s livework.Summary) int { return s.Agents + s.Runs + s.Scripts + s.Other }

// runner session tags.
const (
	tagAgent = "agent"
	tagRun   = "run"
)

// state makes one state call and returns its item; a refused or failed item is an error with the
// item's message.
func (b *boardTools) state(ctx context.Context, call agentmcp.SpaceCall, action string, args map[string]any) (agentmcp.Item, error) {
	b.t.Helper()
	res, err := b.session(call).CallTool(ctx, &mcp.CallToolParams{Name: "state", Arguments: map[string]any{"action": action, "args": args}})
	if err != nil {
		return agentmcp.Item{}, err
	}
	if res.IsError {
		return agentmcp.Item{}, errors.New(resultText(res))
	}
	var reply struct {
		Items []agentmcp.Item `json:"items"`
	}
	if err := structured(res, &reply); err != nil {
		return agentmcp.Item{}, err
	}
	if len(reply.Items) == 0 {
		return agentmcp.Item{}, errors.New("state " + action + ": no item")
	}
	it := reply.Items[0]
	if it.Status == agentmcp.StatusInvalid || it.Status == agentmcp.StatusFailed || it.Status == agentmcp.StatusDenied {
		return it, errors.New(it.Message)
	}
	return it, nil
}

func structured(res *mcp.CallToolResult, into any) error {
	raw, err := json.Marshal(res.StructuredContent)
	if err != nil {
		return err
	}
	return json.Unmarshal(raw, into)
}

// said is the message of a done item, less the lead-in the tool puts before the step list.
func said(it agentmcp.Item, err error, lead *regexp.Regexp) (string, error) {
	if err != nil {
		return "", err
	}
	return lead.ReplaceAllString(it.Message, ""), nil
}

var (
	setLead    = regexp.MustCompile(`^\d+ (sub)?steps\.\n`)
	enterLead  = regexp.MustCompile(`^Entered\.\n`)
	gotoLead   = regexp.MustCompile(`^Moved\.\n`)
	decideLead = regexp.MustCompile(`^Decided\.\n`)
	noLead     = regexp.MustCompile(`^`)
)

func (b *boardTools) SetSteps(ctx context.Context, call agentmcp.SpaceCall, steps []agentmcp.StepEntry) (string, error) {
	b.t.Helper()
	it, err := b.state(ctx, call, "steps.set", map[string]any{"steps": steps})
	return said(it, err, setLead)
}

func (b *boardTools) EnterStep(ctx context.Context, call agentmcp.SpaceCall, name string) (string, error) {
	b.t.Helper()
	it, err := b.state(ctx, call, "step.enter", map[string]any{"name": name})
	return said(it, err, enterLead)
}

func (b *boardTools) GotoStep(ctx context.Context, call agentmcp.SpaceCall, to, reason string) (string, error) {
	b.t.Helper()
	it, err := b.state(ctx, call, "step.goto", map[string]any{"to": to, "reason": reason})
	return said(it, err, gotoLead)
}

func (b *boardTools) DecideStep(ctx context.Context, call agentmcp.SpaceCall, name, decision, reason string) (string, error) {
	b.t.Helper()
	it, err := b.state(ctx, call, "step.decide", map[string]any{"name": name, "decision": decision, "reason": reason})
	return said(it, err, decideLead)
}

func (b *boardTools) FinishStep(ctx context.Context, call agentmcp.SpaceCall, a agentmcp.FinishStepArgs) (string, error) {
	b.t.Helper()
	it, err := b.state(ctx, call, "step.finish", map[string]any{"status": a.Outcome, "name": a.Name, "reason": a.Reason})
	return said(it, err, noLead)
}

func (b *boardTools) PickWorkflow(ctx context.Context, call agentmcp.SpaceCall, workflow, reason string) error {
	b.t.Helper()
	_, err := b.state(ctx, call, "workflow.pick", map[string]any{"workflow": workflow, "reason": reason})
	return err
}

func (b *boardTools) SetStatus(ctx context.Context, call agentmcp.SpaceCall, text, reason string) error {
	b.t.Helper()
	_, err := b.state(ctx, call, "status.set", map[string]any{"text": text, "reason": reason})
	return err
}

func (b *boardTools) RecordNote(ctx context.Context, call agentmcp.SpaceCall, text string) error {
	b.t.Helper()
	_, err := b.state(ctx, call, "note.add", map[string]any{"text": text})
	return err
}

var queuedRe = regexp.MustCompile(`^Queued for (.*): no session is open; the next session gets it when it starts\.(?: (.*))?$`)

// SendMessage reads the reply back into a MessageResult. A delivered message's reply names no
// recipient, so Delivered stays empty.
func (b *boardTools) SendMessage(ctx context.Context, call agentmcp.SpaceCall, to, text, branch string) (agentmcp.MessageResult, error) {
	b.t.Helper()
	args := map[string]any{"to": to, "text": text}
	if branch != "" {
		args["branch"] = branch
	}
	it, err := b.state(ctx, call, "message.send", args)
	if err != nil {
		return agentmcp.MessageResult{}, err
	}
	var out agentmcp.MessageResult
	if it.Status == agentmcp.StatusPending {
		m := queuedRe.FindStringSubmatch(it.Message)
		if m == nil {
			return out, errors.New("unread message.send reply: " + it.Message)
		}
		out.Queued, out.Note = strings.Split(m[1], ", "), m[2]
	}
	return out, nil
}

func (b *boardTools) ReadAgent(ctx context.Context, call agentmcp.SpaceCall, name string, limit int) (string, error) {
	b.t.Helper()
	it, err := b.state(ctx, call, "agent.read", map[string]any{"name": name, "limit": limit})
	return said(it, err, noLead)
}

var startedRe = regexp.MustCompile(`^Started (\S+) \(([^)]*)\) in (.*?)\.(?: (.*))?$`)

// LaunchAgent reads the reply back into a result. The reply words provider, model and effort as one
// run of words, split only when all three are there.
func (b *boardTools) LaunchAgent(ctx context.Context, call agentmcp.SpaceCall, a agentmcp.LaunchAgentArgs) (agentmcp.LaunchAgentResult, error) {
	b.t.Helper()
	// The tool refuses an empty prompt before it looks at any other argument.
	if a.Prompt == "" {
		a.Prompt = "go"
	}
	args := map[string]any{"name": a.Name, "prompt": a.Prompt}
	for k, v := range map[string]string{"repo": a.Repo, "worktree": a.Worktree, "provider": a.Provider, "model": a.Model, "effort": a.Effort} {
		if v != "" {
			args[k] = v
		}
	}
	it, err := b.state(ctx, call, "agent.spawn", args)
	if err != nil {
		return agentmcp.LaunchAgentResult{}, err
	}
	m := startedRe.FindStringSubmatch(it.Message)
	if m == nil {
		return agentmcp.LaunchAgentResult{}, errors.New("unread agent.spawn reply: " + it.Message)
	}
	res := agentmcp.LaunchAgentResult{Name: m[1], Provider: m[2], Worktree: m[3], Note: m[4]}
	if f := strings.Fields(m[2]); len(f) == 3 {
		res.Provider, res.Model, res.Effort = f[0], f[1], f[2]
	}
	return res, nil
}

// SpawnTask calls create_task and waits for its answer.
func (b *boardTools) SpawnTask(ctx context.Context, call agentmcp.SpaceCall, a agentmcp.CreateTaskArgs) (agentmcp.CreateTaskResult, error) {
	b.t.Helper()
	res, err := b.session(call).CallTool(ctx, &mcp.CallToolParams{Name: "create_task", Arguments: a})
	var out agentmcp.CreateTaskResult
	switch {
	case err != nil:
		return out, err
	case res.IsError:
		return out, errors.New(resultText(res))
	}
	return out, structured(res, &out)
}

// agentEvent reports what an agent's hook reports.
func agentEvent(t *testing.T, app *wireapp.App, e testseam.AgentEventArgs) {
	t.Helper()
	if err := app.Test.AgentEvent(context.Background(), e); err != nil {
		t.Errorf("AgentEvent %s: %v", e.Event, err)
	}
}
