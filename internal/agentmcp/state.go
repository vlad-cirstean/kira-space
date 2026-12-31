package agentmcp

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"slices"
	"strings"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// The state tool covers every task state change; a bad {action, args} call is an invalid item with
// a fix, never a protocol error.

// Field kinds of an action.
const (
	kindString  = 's'
	kindInt     = 'i'
	kindBool    = 'b'
	kindList    = 'l'
	kindObjects = 'o'
)

type stateField struct {
	name string
	req  bool
	kind byte
}

type stateAction struct {
	name    string
	fields  []stateField
	example string
	line    llmprompts.Prompt[llmprompts.NoVars]
	enabled func(toolSet) bool
}

func spaceOnly(ts toolSet) bool { return ts.space }

func orchestratorOnly(ts toolSet) bool { return ts.orchestrator }

func agentsOnly(ts toolSet) bool { return ts.agents }

var stateActions = []stateAction{
	{"operation.cancel", []stateField{{"opId", true, kindString}}, `"opId": "op-7"`, llmprompts.HeadlessStateOperationCancel, spaceOnly},
	{"steps.set", []stateField{{"steps", true, kindObjects}}, `"steps": [{"name": "Plan", "state": "done"}]`, llmprompts.HeadlessStateStepsSet, spaceOnly},
	{"step.enter", []stateField{{"name", true, kindString}}, `"name": "Plan"`, llmprompts.HeadlessStateStepEnter, orchestratorOnly},
	{"step.goto", []stateField{{"to", true, kindString}, {"reason", false, kindString}}, `"to": "Plan", "reason": "the design changed"`, llmprompts.HeadlessStateStepGoto, orchestratorOnly},
	{"step.decide", []stateField{{"name", true, kindString}, {"decision", true, kindString}, {"reason", false, kindString}},
		`"name": "Plan", "decision": "accept", "reason": "matches the goal"`, llmprompts.HeadlessStateStepDecide, orchestratorOnly},
	{"workflow.pick", []stateField{{"workflow", true, kindString}, {"reason", false, kindString}}, `"workflow": "feature", "reason": "new endpoint"`, llmprompts.HeadlessStateWorkflowPick, orchestratorOnly},
	{"status.set", []stateField{{"text", true, kindString}, {"reason", false, kindString}}, `"text": "review"`, llmprompts.HeadlessStateStatusSet, orchestratorOnly},
	{"note.add", []stateField{{"text", true, kindString}}, `"text": "Chose option B: fewer migrations."`, llmprompts.HeadlessStateNoteAdd, spaceOnly},
	{"agent.spawn", []stateField{{"name", true, kindString}, {"prompt", true, kindString}, {"repo", false, kindString}, {"worktree", false, kindString},
		{"provider", false, kindString}, {"model", false, kindString}, {"effort", false, kindString}},
		`"name": "reviewer", "prompt": "Review the diff of api.", "repo": "api", "model": "sonnet"`, llmprompts.HeadlessStateAgentSpawn, agentsOnly},
	{"comment.reply", []stateField{{"id", true, kindString}, {"text", true, kindString}, {"resolve", false, kindBool}},
		`"id": "0190b5c2-comment", "text": "Renamed to isValid.", "resolve": true`, llmprompts.HeadlessStateCommentReply, spaceOnly},
	{"message.send", []stateField{{"to", true, kindString}, {"text", true, kindString}, {"branch", false, kindString}}, `"to": "orchestrator", "text": "Blocked on the API key."`, llmprompts.HeadlessStateMessageSend, spaceOnly},
	{"agent.read", []stateField{{"name", true, kindString}, {"limit", false, kindInt}}, `"name": "reviewer"`, llmprompts.HeadlessStateAgentRead, spaceOnly},
	{"worktree.prepare", []stateField{{"repo", false, kindString}}, `"repo": "api"`, llmprompts.HeadlessStateWorktreePrepare, spaceOnly},
	{"step.finish", []stateField{{"status", true, kindString}, {"name", false, kindString}, {"reason", false, kindString}},
		`"status": "done"`, llmprompts.HeadlessStateStepFinish, spaceOnly},
}

// removedStateActions maps an action that no longer exists to what to do instead.
var removedStateActions = map[string]string{
	"waiting.set":     `The orchestrator sets the task status: status.set {text}, max 20 characters. Any other agent tells it with message.send {to: "orchestrator", text}.`,
	"branch.switch":   "Run git switch in Bash in your worktree; Kira follows it.",
	"branch.rename":   "Run git branch -m in Bash; Kira follows it.",
	"branch.base":     "Rebase in Bash; Kira follows the new base.",
	"worktree.add":    "Call state worktree.prepare; or run git worktree add in Bash under the task worktree folder.",
	"worktree.remove": "Run git worktree remove in Bash; Kira drops the row once the branch is merged or deleted.",
	"repo.declare":    "Call agent.spawn {repo}, or add a worktree of the repo in Bash under the task worktree folder; Kira adds the repo to the task.",
}

func stateActionsOf(ts toolSet) []stateAction {
	var out []stateAction
	for _, a := range stateActions {
		if a.enabled(ts) {
			out = append(out, a)
		}
	}
	return out
}

func stateActionByName(actions []stateAction, name string) *stateAction {
	for i := range actions {
		if actions[i].name == name {
			return &actions[i]
		}
	}
	return nil
}

func (a *stateAction) fieldNamed(name string) (stateField, bool) {
	for _, f := range a.fields {
		if f.name == name {
			return f, true
		}
	}
	return stateField{}, false
}

func exampleCall(action string) string {
	for _, a := range stateActions {
		if a.name == action {
			return `{"action": "` + a.name + `", "args": {` + a.example + `}}`
		}
	}
	return exampleCall(stateActions[0].name)
}

func actionNames(actions []stateAction) []string {
	n := make([]string, len(actions))
	for i, a := range actions {
		n[i] = a.name
	}
	return n
}

func (s *Server) stateTool(ts toolSet) *mcp.Tool {
	actions := stateActionsOf(ts)
	var desc strings.Builder
	for _, a := range actions {
		desc.WriteString("\n- " + a.line.Text(s.prompts, llmprompts.NoVars{}))
	}
	sch := llmprompts.InputSchema[stateArgs](s.prompts, llmprompts.HeadlessToolState.ID(), nil)
	return &mcp.Tool{Name: "state", Description: llmprompts.HeadlessToolState.Text(s.prompts, llmprompts.NoVars{}) + desc.String(), InputSchema: sch}
}

type stateArgs struct {
	Action string         `json:"action"`
	Args   map[string]any `json:"args,omitempty"`
}

type stateInvalid struct{ class, msg, fix string }

func fixOf(action, why string) string {
	return strings.TrimSpace(why+" Call state again with "+exampleCall(action)) + "."
}

type stateCallArgs struct {
	action string
	fields map[string]json.RawMessage
}

func (d stateCallArgs) str(k string) string {
	var v string
	_ = json.Unmarshal(d.fields[k], &v)
	return strings.TrimSpace(v)
}

func (d stateCallArgs) boolean(k string) bool {
	var v bool
	_ = json.Unmarshal(d.fields[k], &v)
	return v
}

func (d stateCallArgs) raw(k string) string {
	var v string
	_ = json.Unmarshal(d.fields[k], &v)
	return v
}

// decodeState runs the shape step ({action, args}, args exactly the action's typed fields), then
// the field step; values are the action's check.
func decodeState(raw json.RawMessage, actions []stateAction) (stateCallArgs, *stateInvalid) {
	var d stateCallArgs
	top := map[string]json.RawMessage{}
	if len(raw) > 0 {
		if err := json.Unmarshal(raw, &top); err != nil {
			return d, &stateInvalid{"shape", "arguments are not a JSON object.", fixOf("step.finish", "Send an object with action.")}
		}
	}
	_ = json.Unmarshal(top["action"], &d.action)
	example := d.action
	if stateActionByName(actions, example) == nil {
		example = "step.finish"
		if len(actions) > 0 {
			example = actions[0].name
		}
	}
	if stray := strayKeys(top, func(k string) bool { return k == "action" || k == "args" }); len(stray) > 0 {
		return d, &stateInvalid{"shape", "fields " + strings.Join(stray, ", ") + " are at the top level; they belong under args.", fixOf(example, "Move them under args.")}
	}
	fields := map[string]json.RawMessage{}
	if a, ok := top["args"]; ok && string(a) != "null" {
		if err := json.Unmarshal(a, &fields); err != nil {
			return d, argsNotObject(a, example)
		}
	}
	act := stateActionByName(actions, d.action)
	if act == nil {
		if fix, gone := removedStateActions[d.action]; gone {
			return d, &stateInvalid{"removed", d.action + " is no longer a state action.", fix}
		}
		msg := "action is missing."
		if d.action != "" {
			msg = "unknown action " + d.action + "."
			if stateActionByName(stateActions, d.action) != nil {
				msg = d.action + " is for the orchestrator. Ask it with message.send."
			}
		}
		return d, &stateInvalid{"action", msg + " Actions: " + strings.Join(actionNames(actions), ", ") + ".", fixOf(example, "Pick one action.")}
	}
	d.fields = fields
	return d, checkFields(act, fields)
}

func strayKeys(m map[string]json.RawMessage, known func(string) bool) []string {
	var stray []string
	for k := range m {
		if !known(k) {
			stray = append(stray, k)
		}
	}
	slices.Sort(stray)
	return stray
}

func argsNotObject(a json.RawMessage, example string) *stateInvalid {
	var str string
	if json.Unmarshal(a, &str) == nil && json.Unmarshal([]byte(str), &map[string]json.RawMessage{}) == nil {
		return &stateInvalid{"args-string", "args is a JSON string; it must be an object.", fixOf(example, "Pass args as an object, not as a string.")}
	}
	return &stateInvalid{"shape", "args must be an object.", fixOf(example, "Pass args as an object.")}
}

// checkFields is the field step: no stray field, every required one present, each of its kind.
func checkFields(act *stateAction, fields map[string]json.RawMessage) *stateInvalid {
	known := func(k string) bool { _, ok := act.fieldNamed(k); return ok }
	if stray := strayKeys(fields, known); len(stray) > 0 {
		return &stateInvalid{"stray", act.name + " has no field " + strings.Join(stray, ", ") + ".", fixOf(act.name, "Use only the fields of "+act.name+".")}
	}
	for _, f := range act.fields {
		v, ok := fields[f.name]
		if !ok {
			if f.req {
				return &stateInvalid{"missing", act.name + " needs " + f.name + ".", fixOf(act.name, act.name+" needs "+f.name+".")}
			}
			continue
		}
		if !kindOK(f.kind, v) {
			return &stateInvalid{"value", f.name + " has the wrong type.", fixOf(act.name, f.name+" has the wrong type.")}
		}
	}
	return nil
}

func kindOK(kind byte, raw json.RawMessage) bool {
	switch kind {
	case kindString:
		var v string
		return json.Unmarshal(raw, &v) == nil
	case kindInt:
		var v int
		return json.Unmarshal(raw, &v) == nil
	case kindBool:
		var v bool
		return json.Unmarshal(raw, &v) == nil
	case kindObjects:
		var v []map[string]json.RawMessage
		return json.Unmarshal(raw, &v) == nil
	default:
		var v []string
		return json.Unmarshal(raw, &v) == nil
	}
}

// stateOutcome is what one action returns: the reply and extra content blocks (the artifacts of a
// finish).
type stateOutcome struct {
	reply Reply
	extra []mcp.Content
}

func invalidItem(action, msg string) Item {
	return Item{ID: "call", Status: StatusInvalid, Message: msg, Fix: fixOf(action, "")}
}

// stateFail turns an action error into an item: a ToolError is the agent's to fix, anything else
// generic.
func stateFail(action, id string, err error) Item {
	var te ToolError
	if errors.As(err, &te) {
		return Item{ID: id, Status: StatusInvalid, Message: te.Error(), Fix: exampleCall(action)}
	}
	slog.Warn("agentmcp: state action", "scope", "ade", "action", action, "err", err)
	return Item{ID: id, Status: StatusFailed, Message: "Kira could not complete that. Try again, or ask the user."}
}

func (s *Server) stateCall(ctx context.Context, req *mcp.CallToolRequest) (*mcp.CallToolResult, error) {
	var g Grant
	var ok bool
	if req.Extra != nil {
		g, ok = s.grant(req.Extra.TokenInfo)
	}
	if !ok || g.TaskID == "" {
		return toolError("Kira tools are not available for this session."), nil
	}
	ts := s.toolSetOf(g)
	actions := stateActionsOf(ts)
	d, bad := decodeState(req.Params.Arguments, actions)
	if bad != nil {
		return oneItem(Item{ID: "call", Status: StatusInvalid, Message: bad.msg, Fix: bad.fix}, "Fix the call and call state again.").result(), nil
	}
	ctx, done := s.callCtx(ctx, req)
	defer done()
	ctx = withProgress(ctx, req)
	out := s.runState(ctx, req, g, d)
	if ctx.Err() != nil {
		return toolError("The call ended: its run or session is gone."), nil // a Kira fault, not an item
	}
	return out.reply.result(out.extra...), nil
}

func oneOut(it Item, next string) stateOutcome {
	return stateOutcome{reply: oneItem(it, next)}
}

func (s *Server) runState(ctx context.Context, req *mcp.CallToolRequest, g Grant, d stateCallArgs) stateOutcome {
	call := SpaceCall{TaskID: g.TaskID, RunID: g.RunID, StepID: g.StepID, SessionID: g.SessionID, Role: g.Role}
	switch d.action {
	case "operation.cancel":
		opID := d.str("opId")
		res, err := s.space.CancelOperation(ctx, call.TaskID, opID)
		if err != nil {
			return oneOut(stateFail(d.action, opID, err), "")
		}
		return oneOut(Item{ID: opID, Status: StatusDone, Message: fmt.Sprintf("Cancelled the %s operation.", res.Kind)}, "")
	case "comment.reply":
		return s.commentReply(ctx, call, d)
	case "agent.spawn":
		return s.stateAgentLaunch(ctx, call, d)
	case "worktree.prepare":
		return s.worktreePrepare(ctx, call, d)
	case "agent.read":
		return s.agentRead(ctx, call, d)
	case "steps.set", "step.enter", "step.goto", "step.decide", "workflow.pick", "status.set", "note.add", "message.send":
		return s.timelineState(ctx, call, d)
	default: // step.finish
		return s.finishState(ctx, req, g, d)
	}
}

// stateAgentLaunch runs agent.spawn: Kira starts the session, so host and Docker stay its own.
func (s *Server) stateAgentLaunch(ctx context.Context, call SpaceCall, d stateCallArgs) stateOutcome {
	name := d.str("name")
	prompt := d.raw("prompt")
	if strings.TrimSpace(prompt) == "" || len(prompt) > MaxMessageBytes {
		return oneOut(invalidItem(d.action, fmt.Sprintf("prompt needs 1 to %d bytes.", MaxMessageBytes)), "")
	}
	if !LaunchMessageFits(prompt) {
		return oneOut(invalidItem(d.action, fmt.Sprintf("prompt is too long once quoted for the command line (limit %d bytes; each ' and \\ counts 4).", MaxLaunchQuotedBytes)), "")
	}
	res, err := s.space.LaunchAgent(ctx, call, LaunchAgentArgs{
		Name: name, Prompt: prompt, Repo: d.str("repo"), Worktree: d.str("worktree"),
		Provider: d.str("provider"), Model: d.str("model"), Effort: d.str("effort"),
	})
	if err != nil {
		return oneOut(stateFail(d.action, name, err), "")
	}
	msg := fmt.Sprintf("Started %s (%s) in %s.", res.Name, strings.TrimSpace(res.Provider+" "+res.Model+" "+res.Effort), res.Worktree)
	if res.Note != "" {
		msg += " " + res.Note
	}
	return oneOut(Item{ID: res.Name, Status: StatusDone, Message: msg}, "Reach it with message.send {to: \""+res.Name+"\", text}.")
}

// agentRead is agent.read: another agent's state and last message; it changes nothing.
func (s *Server) agentRead(ctx context.Context, call SpaceCall, d stateCallArgs) stateOutcome {
	name, limit := d.str("name"), DefaultReadBytes
	if raw, ok := d.fields["limit"]; ok {
		_ = json.Unmarshal(raw, &limit)
	}
	if name == "" || limit < 1 || limit > harness.MaxReplyBytes {
		return oneOut(invalidItem(d.action, fmt.Sprintf("name is an agent; limit is 1 to %d bytes.", harness.MaxReplyBytes)), "")
	}
	text, err := s.space.ReadAgent(ctx, call, name, limit)
	if err != nil {
		return oneOut(stateFail(d.action, name, err), "")
	}
	return stateDone(name, text)
}

// worktreePrepare runs worktree.prepare: the engine gives each repo row its worktree and prepare
// script, asking the user where someone else's code would run.
func (s *Server) worktreePrepare(ctx context.Context, call SpaceCall, d stateCallArgs) stateOutcome {
	repo := d.str("repo")
	res, err := s.space.PrepareWorktrees(ctx, call, repo)
	if err != nil {
		id := repo
		if id == "" {
			id = "worktrees"
		}
		return oneOut(stateFail(d.action, id, err), "")
	}
	return stateOutcome{reply: newReply(res.Items, res.Next)}
}

// finishState is step.finish: a run's finish (outcome goes to Kira) or a session stage's (draft
// handover finished, task move requested); either also lands on the task timeline.
func (s *Server) finishState(ctx context.Context, req *mcp.CallToolRequest, g Grant, d stateCallArgs) stateOutcome {
	args := finishArgs{Status: d.str("status"), Reason: d.raw("reason")}
	fail := func(msg string) stateOutcome {
		return stateOutcome{reply: oneItem(Item{ID: "step", Status: StatusInvalid, Message: msg, Fix: exampleCall("step.finish")}, "")}
	}
	name := d.str("name")
	if msg := tooLong("name", name, maxStepName); msg != "" {
		return fail(msg)
	}
	if s.space == nil {
		return fail("step.finish is not available for this session.")
	}
	call := SpaceCall{TaskID: g.TaskID, RunID: g.RunID, StepID: g.StepID, SessionID: g.SessionID, Role: g.Role}
	record := func(outcome string) (string, error) {
		return s.space.FinishStep(ctx, call, FinishStepArgs{Name: name, Outcome: outcome, Reason: strings.TrimSpace(args.Reason)})
	}
	if g.RunID == "" {
		outcome := map[string]string{finishStatusDone: "done", "failed": "failed", finishStatusSkipped: "skipped"}[args.Status]
		if outcome == "" {
			return fail("status is done, failed or skipped. To ask the user something, say it in your reply.")
		}
		note, err := record(outcome)
		if err != nil {
			return stateOutcome{reply: oneItem(stateFail("step.finish", "step", err), "")}
		}
		return stateOutcome{reply: oneItem(Item{ID: "step", Status: StatusDone, Message: note}, "")}
	}
	if args.Status == finishStatusSkipped {
		block, err := record("skipped")
		if err != nil {
			return stateOutcome{reply: oneItem(stateFail("step.finish", "step", err), "")}
		}
		return stateOutcome{reply: oneItem(Item{ID: "step", Status: StatusDone, Message: "Skip recorded; the run is still open. Call step.finish again with one of the step statuses to end it.\n" + block}, "")}
	}
	ack, refuse, err := s.finishRun(ctx, req, g, args)
	switch {
	case err != nil:
		return stateOutcome{reply: oneItem(stateFail("step.finish", "step", err), "")}
	case refuse != "":
		return fail(refuse)
	}
	outcome := "failed"
	switch {
	case args.Status == finishStatusDone:
		outcome = "done"
	case args.Status == finishStatusSkipped:
		outcome = "skipped"
	}
	if block, err := record(outcome); err != nil {
		slog.Warn("agentmcp: record step finish", "scope", "ade", "err", err)
	} else if block != "" {
		ack += "\n" + block
	}
	return stateOutcome{reply: oneItem(Item{ID: "step", Status: StatusDone, Message: ack}, ""), extra: s.artifactBlocks(ctx, req, g)}
}

func (s *Server) addStateTool(srv *mcp.Server, ts toolSet) {
	srv.AddTool(s.stateTool(ts), s.stateCall)
}
