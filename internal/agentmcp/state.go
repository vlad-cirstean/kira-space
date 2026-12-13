package agentmcp

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"slices"
	"strconv"
	"strings"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// The state tool covers every task state change; a bad {action, args} call is an invalid item with
// a fix, never a protocol error.

// Bounds on state call fields.
const (
	// maxStateRepos bounds repo.declare's list.
	maxStateRepos = maxDeclareRepos
)

// Field kinds of an action.
const (
	kindString  = 's'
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

// The CLI keeps the first schema a conversation loads, and a review round resumes the implementer's
// Space conversation: a Space state lists review.reply too.
func reviewOrSpace(ts toolSet) bool { return ts.review || ts.space }

var stateActions = []stateAction{
	{"repo.declare", []stateField{{"repos", true, kindList}}, `"repos": ["api", "app"]`, llmprompts.HeadlessStateRepoDeclare, spaceOnly},
	{"worktree.add", []stateField{{"repo", false, kindString}, {"branch", true, kindString}, {"base", false, kindString}},
		`"repo": "api", "branch": "feat/x", "base": "main"`, llmprompts.HeadlessStateWorktreeAdd, orchestratorOnly},
	{"branch.switch", []stateField{{"worktree", false, kindString}, {"branch", true, kindString}, {"base", false, kindString}},
		`"branch": "feat/y", "base": "main"`, llmprompts.HeadlessStateBranchSwitch, orchestratorOnly},
	{"branch.rename", []stateField{{"repo", false, kindString}, {"branch", false, kindString}, {"name", true, kindString}},
		`"name": "feat/z"`, llmprompts.HeadlessStateBranchRename, orchestratorOnly},
	{"worktree.remove", []stateField{{"repo", false, kindString}, {"branch", false, kindString}, {"worktree", false, kindString}},
		`"worktree": "/work/app/feature-x"`, llmprompts.HeadlessStateWorktreeRemove, spaceOnly},
	{"operation.cancel", []stateField{{"opId", true, kindString}}, `"opId": "op-7"`, llmprompts.HeadlessStateOperationCancel, spaceOnly},
	{"remote.fetch", []stateField{{"remote", false, kindString}}, `"remote": "origin"`, llmprompts.HeadlessStateRemoteFetch, func(ts toolSet) bool { return ts.sandbox }},
	{"branch.push", []stateField{{"force", false, kindBool}}, `"force": false`, llmprompts.HeadlessStateBranchPush, func(ts toolSet) bool { return ts.sandbox && ts.push }},
	{"branch.base", []stateField{{"repo", false, kindString}, {"branch", false, kindString}, {"base", true, kindString}},
		`"repo": "api", "base": "develop"`, llmprompts.HeadlessStateBranchBase, orchestratorOnly},
	{"review.reply", []stateField{{"id", true, kindString}, {"reply", true, kindString}, {"resolved", false, kindBool}},
		`"id": "c-17", "reply": "Done.", "resolved": true`, llmprompts.HeadlessStateReviewReply, reviewOrSpace},
	{"steps.set", []stateField{{"steps", true, kindObjects}}, `"steps": [{"name": "Plan", "state": "done"}]`, llmprompts.HeadlessStateStepsSet, spaceOnly},
	{"step.enter", []stateField{{"name", true, kindString}}, `"name": "Plan"`, llmprompts.HeadlessStateStepEnter, orchestratorOnly},
	{"step.goto", []stateField{{"to", true, kindString}, {"reason", true, kindString}}, `"to": "Plan", "reason": "the design changed"`, llmprompts.HeadlessStateStepGoto, orchestratorOnly},
	{"step.decide", []stateField{{"name", true, kindString}, {"decision", true, kindString}, {"reason", true, kindString}},
		`"name": "Plan", "decision": "accept", "reason": "matches the goal"`, llmprompts.HeadlessStateStepDecide, orchestratorOnly},
	{"workflow.pick", []stateField{{"workflow", true, kindString}, {"reason", true, kindString}}, `"workflow": "feature", "reason": "new endpoint"`, llmprompts.HeadlessStateWorkflowPick, orchestratorOnly},
	{"status.set", []stateField{{"status", true, kindString}, {"waitingOn", false, kindString}, {"reason", false, kindString}}, `"status": "wip"`, llmprompts.HeadlessStateStatusSet, orchestratorOnly},
	{"note.add", []stateField{{"text", true, kindString}}, `"text": "Chose option B: fewer migrations."`, llmprompts.HeadlessStateNoteAdd, spaceOnly},
	{"agent.spawn", []stateField{{"name", true, kindString}, {"prompt", true, kindString}, {"repo", false, kindString}, {"worktree", false, kindString},
		{"provider", false, kindString}, {"model", false, kindString}, {"effort", false, kindString}, {"sandbox", false, kindString}},
		`"name": "reviewer", "prompt": "Review the diff of api.", "repo": "api", "model": "sonnet"`, llmprompts.HeadlessStateAgentSpawn, orchestratorOnly},
	{"message.send", []stateField{{"to", true, kindString}, {"text", true, kindString}, {"branch", false, kindString}}, `"to": "orchestrator", "text": "Blocked on the API key."`, llmprompts.HeadlessStateMessageSend, spaceOnly},
	{"step.finish", []stateField{{"status", true, kindString}, {"name", false, kindString}, {"reason", false, kindString}},
		`"status": "done"`, llmprompts.HeadlessStateStepFinish, spaceOnly},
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
	return exampleCall("repo.declare")
}

// DeclareCall is the repo.declare call for one repo, for refusals that name the fix.
func DeclareCall(repo string) string {
	for _, a := range stateActions {
		if a.name == "repo.declare" {
			return strings.Replace(exampleCall(a.name), a.example, `"repos": [`+strconv.Quote(repo)+`]`, 1)
		}
	}
	return ""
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
	enum := make([]any, len(actions))
	var desc strings.Builder
	for i, a := range actions {
		enum[i] = a.name
		desc.WriteString("\n- " + a.line.Text(s.prompts, llmprompts.NoVars{}))
	}
	sch := llmprompts.InputSchema[stateArgs](s.prompts, llmprompts.HeadlessToolState.ID(), nil)
	sch.Properties["action"].Enum = enum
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

func (d stateCallArgs) raw(k string) string {
	var v string
	_ = json.Unmarshal(d.fields[k], &v)
	return v
}

func (d stateCallArgs) boolean(k string) bool {
	var v bool
	_ = json.Unmarshal(d.fields[k], &v)
	return v
}

func (d stateCallArgs) list(k string) []string {
	var v []string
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
			return d, &stateInvalid{"shape", "arguments are not a JSON object.", fixOf("repo.declare", "Send an object with action.")}
		}
	}
	_ = json.Unmarshal(top["action"], &d.action)
	example := d.action
	if stateActionByName(actions, example) == nil {
		example = "repo.declare"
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
	case "repo.declare":
		return s.stateRepoDeclare(ctx, call, d)
	case "worktree.remove":
		return s.stateWorktreeRemove(ctx, call, d)
	case "operation.cancel":
		opID := d.str("opId")
		res, err := s.space.CancelOperation(ctx, call.TaskID, opID)
		if err != nil {
			return oneOut(stateFail(d.action, opID, err), "")
		}
		return oneOut(Item{ID: opID, Status: StatusDone, Message: fmt.Sprintf("Cancelled the %s operation.", res.Kind)}, "")
	case "remote.fetch":
		return s.sandboxState(ctx, req, d, func(ctx context.Context, g Grant) (RemoteResult, error) {
			remote := remoteName(d.str("remote"))
			if len(remote) > 255 || strings.HasPrefix(remote, "-") {
				return RemoteResult{}, ToolError("remote must be a remote name of your repo.")
			}
			return s.sandbox.FetchRemote(ctx, g.RunID, remote)
		})
	case "branch.push":
		return s.sandboxState(ctx, req, d, func(ctx context.Context, g Grant) (RemoteResult, error) {
			if !g.Sandbox.Push {
				return RemoteResult{}, ToolError("push is not allowed in a read-only step.")
			}
			return s.sandbox.PushBranch(ctx, g.RunID, d.boolean("force"))
		})
	case "branch.base":
		res, err := s.space.SetAgentBase(ctx, call, SetBaseArgs{Repo: d.str("repo"), Branch: d.str("branch"), Base: d.str("base")})
		if err != nil {
			return oneOut(stateFail(d.action, cmpNonEmpty(d.str("repo"), d.str("branch")), err), "")
		}
		return oneOut(Item{ID: res.Repo + "/" + res.Branch, Status: StatusDone, Message: fmt.Sprintf("Base of %s is %s.", res.Branch, res.Base)}, "")
	case "worktree.add", "branch.switch", "branch.rename":
		return s.stateGitBookkeeping(ctx, call, d)
	case "agent.spawn":
		return s.stateAgentLaunch(ctx, call, d)
	case "review.reply":
		return oneOut(s.reviewState(g, d), "")
	case "steps.set", "step.enter", "step.goto", "step.decide", "workflow.pick", "status.set", "note.add", "message.send":
		return s.timelineState(ctx, call, d)
	default: // step.finish
		return s.finishState(ctx, req, g, d)
	}
}

func (s *Server) stateRepoDeclare(ctx context.Context, call SpaceCall, d stateCallArgs) stateOutcome {
	repos := d.list("repos")
	if n := len(repos); n == 0 || n > maxStateRepos {
		return oneOut(invalidItem(d.action, "repos needs 1 to 20 entries."), "")
	}
	info, err := s.space.DeclareRepos(ctx, call.TaskID, repos)
	if err != nil {
		return oneOut(stateFail(d.action, "repos", err), "")
	}
	return oneOut(Item{ID: "repos", Status: StatusDone, Message: declaredText(info)}, "Create branches with state worktree.add or branch.switch.")
}

// stateGitBookkeeping runs worktree.add, branch.switch and branch.rename: the git is Kira's, the
// agent names the branch.
func (s *Server) stateGitBookkeeping(ctx context.Context, call SpaceCall, d stateCallArgs) stateOutcome {
	var res GitStateResult
	var err error
	switch d.action {
	case "worktree.add":
		res, err = s.space.AddWorktree(ctx, call, AddWorktreeArgs{Repo: d.str("repo"), Branch: d.str("branch"), Base: d.str("base")})
	case "branch.switch":
		res, err = s.space.SwitchBranch(ctx, call, SwitchBranchArgs{Worktree: d.str("worktree"), Branch: d.str("branch"), Base: d.str("base")})
	default:
		res, err = s.space.RenameBranch(ctx, call, RenameBranchArgs{Repo: d.str("repo"), Branch: d.str("branch"), Name: d.str("name")})
	}
	if err != nil {
		return oneOut(stateFail(d.action, cmpNonEmpty(d.str("branch"), d.str("name")), err), "")
	}
	msg := gitStateText(d.action, res)
	if len(res.Notes) > 0 {
		msg += "\n" + strings.Join(res.Notes, "\n")
	}
	return oneOut(Item{ID: res.Repo + "/" + res.Branch, Status: StatusDone, Message: msg}, "")
}

func gitStateText(action string, r GitStateResult) string {
	switch action {
	case "worktree.add":
		return fmt.Sprintf("Added worktree %s on branch %s of %s.", r.Worktree, r.Branch, r.Repo)
	case "branch.switch":
		return fmt.Sprintf("Worktree %s is on branch %s of %s.", r.Worktree, r.Branch, r.Repo)
	}
	return fmt.Sprintf("Branch is now %s in %s.", r.Branch, r.Repo)
}

// stateAgentLaunch runs agent.spawn: Kira starts the session, so host, Docker and sandbox stay
// its own.
func (s *Server) stateAgentLaunch(ctx context.Context, call SpaceCall, d stateCallArgs) stateOutcome {
	name := d.str("name")
	prompt := d.raw("prompt")
	if strings.TrimSpace(prompt) == "" || len(prompt) > MaxHandoverBytes {
		return oneOut(invalidItem(d.action, "prompt needs 1 to 16384 bytes."), "")
	}
	res, err := s.space.LaunchAgent(ctx, call, LaunchAgentArgs{
		Name: name, Prompt: prompt, Repo: d.str("repo"), Worktree: d.str("worktree"),
		Provider: d.str("provider"), Model: d.str("model"), Effort: d.str("effort"), Sandbox: d.str("sandbox"),
	})
	if err != nil {
		return oneOut(stateFail(d.action, name, err), "")
	}
	msg := fmt.Sprintf("Started %s (%s) in %s.", res.Name, strings.TrimSpace(res.Provider+" "+res.Model+" "+res.Effort), res.Worktree)
	if res.Sandbox != "" {
		msg += " Sandbox: " + res.Sandbox + "."
	}
	if res.Note != "" {
		msg += " " + res.Note
	}
	return oneOut(Item{ID: res.Name, Status: StatusDone, Message: msg}, "Reach it with message.send {to: \""+res.Name+"\", text}.")
}

func (s *Server) stateWorktreeRemove(ctx context.Context, call SpaceCall, d stateCallArgs) stateOutcome {
	repo, branch, wt := d.str("repo"), d.str("branch"), d.str("worktree")
	if wt == "" && (repo == "" || branch == "") {
		return oneOut(invalidItem(d.action, "repo and branch, or worktree, are required."), "")
	}
	res, err := s.space.RemoveWorktree(ctx, call, RemoveWorktreeArgs{Repo: repo, Branch: branch, Worktree: wt})
	if err != nil {
		return oneOut(stateFail(d.action, strings.TrimSuffix(cmpNonEmpty(repo, wt)+"/"+branch, "/"), err), "")
	}
	id := res.Repo + "/" + res.Branch
	return oneOut(removedItem(id, res.Outcome, res.Next), "")
}

func cmpNonEmpty(a, b string) string {
	if a != "" {
		return a
	}
	return b
}

func declaredText(info TaskInfo) string {
	parts := make([]string, 0, len(info.Repos))
	for _, r := range info.Repos {
		if r.Branch != nil {
			parts = append(parts, r.Repo+" ("+*r.Branch+")")
		} else {
			parts = append(parts, r.Repo+" (no branch yet)")
		}
	}
	return "Task repos: " + strings.Join(parts, ", ") + "."
}

func removedItem(id, outcome, next string) Item {
	switch outcome {
	case BranchRemoved:
		return Item{ID: id, Status: StatusDone, Message: next}
	case BranchDenied:
		return Item{ID: id, Status: StatusDenied, Message: next}
	}
	return Item{ID: id, Status: StatusFailed, Message: next}
}

func (s *Server) sandboxState(ctx context.Context, req *mcp.CallToolRequest, d stateCallArgs, run func(context.Context, Grant) (RemoteResult, error)) stateOutcome {
	g, ok := s.runGrant(req)
	if !ok || s.sandbox == nil {
		return stateOutcome{reply: oneItem(Item{ID: d.action, Status: StatusInvalid, Message: d.action + " is not available for this session."}, "")}
	}
	res, err := run(ctx, g)
	if err != nil {
		return stateOutcome{reply: oneItem(stateFail(d.action, d.action, err), "")}
	}
	msg := fmt.Sprintf("%s %s.", map[string]string{"remote.fetch": "Fetched", "branch.push": "Pushed"}[d.action], res.Remote)
	if res.Branch != "" && d.action == "branch.push" {
		msg = fmt.Sprintf("Pushed %s to %s.", res.Branch, res.Remote)
	}
	if out := trimRemoteOutput(res.Output); out != "" {
		msg += "\n" + out
	}
	return stateOutcome{reply: oneItem(Item{ID: d.action, Status: StatusDone, Message: msg}, "")}
}

func (s *Server) reviewState(g Grant, d stateCallArgs) Item {
	id := strings.TrimPrefix(d.str("id"), "#")
	if g.RunID == "" || g.Review == nil || s.review == nil {
		return Item{ID: id, Status: StatusInvalid, Message: "review.reply works only in a review round: no comments were sent to you."}
	}
	if !slices.Contains(g.Review.CommentIDs, id) {
		return Item{ID: id, Status: StatusInvalid, Message: fmt.Sprintf("comment %s was not sent to you.", id), Fix: exampleCall("review.reply")}
	}
	reply := strings.TrimSpace(d.raw("reply"))
	if reply == "" {
		return Item{ID: id, Status: StatusInvalid, Message: "reply must not be empty.", Fix: exampleCall("review.reply")}
	}
	if len(reply) > MaxReviewReplyBytes {
		return Item{ID: id, Status: StatusInvalid, Message: fmt.Sprintf("reply is too long: at most %d bytes.", MaxReviewReplyBytes), Fix: exampleCall("review.reply")}
	}
	if err := s.review.Reply(g.RunID, id, reply, d.boolean("resolved")); err != nil {
		return Item{ID: id, Status: StatusInvalid, Message: err.Error(), Fix: exampleCall("review.reply")}
	}
	return Item{ID: id, Status: StatusDone, Message: "Saved."}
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
	if args.Status == finishStatusSkipped && strings.TrimSpace(args.Reason) == "" {
		return fail("reason is required when status is skipped.")
	}
	if s.space == nil {
		return fail("step.finish is not available for this session.")
	}
	call := SpaceCall{TaskID: g.TaskID, RunID: g.RunID, StepID: g.StepID, SessionID: g.SessionID, Role: g.Role}
	record := func(outcome string, run bool) (string, error) {
		return s.space.FinishStep(ctx, call, FinishStepArgs{Name: name, Outcome: outcome, Reason: strings.TrimSpace(args.Reason), Run: run})
	}
	if g.RunID == "" {
		outcome := map[string]string{finishStatusDone: "done", "failed": "failed", finishStatusSkipped: "skipped"}[args.Status]
		if outcome == "" || (args.Status == "failed" && g.Role != RoleOrchestrator) {
			return fail(`In a session status is "done" or "skipped"; an orchestrator may also use "failed". To ask the user something, say it in your reply.`)
		}
		note, err := record(outcome, false)
		if err != nil {
			return stateOutcome{reply: oneItem(stateFail("step.finish", "step", err), "")}
		}
		return stateOutcome{reply: oneItem(Item{ID: "step", Status: StatusDone, Message: note}, "")}
	}
	if args.Status == finishStatusSkipped && !slices.Contains(statusIDs(g.Results), args.Status) {
		block, err := record("skipped", true)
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
	case isOKStatus(g.Results, args.Status):
		outcome = "done"
	case args.Status == finishStatusSkipped:
		outcome = "skipped"
	}
	if block, err := record(outcome, true); err != nil {
		slog.Warn("agentmcp: record step finish", "scope", "ade", "err", err)
	} else if block != "" {
		ack += "\n" + block
	}
	return stateOutcome{reply: oneItem(Item{ID: "step", Status: StatusDone, Message: ack}, ""), extra: s.artifactBlocks(ctx, req, g)}
}

func (s *Server) addStateTool(srv *mcp.Server, ts toolSet) {
	srv.AddTool(s.stateTool(ts), s.stateCall)
}
