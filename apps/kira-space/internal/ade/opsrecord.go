package ade

import (
	"context"
	"encoding/json"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
)

// Session op kinds.
const (
	opStart       = "start"
	opAdHoc       = "adHoc"
	opTakeOver    = "takeOver"
	opRestart     = "restart"
	opManual      = "manual"
	opSpawn       = "spawn"
	opReviewAgent = "reviewAgent"
	opRun         = "run"
	opResume      = "resume"
	opRebase      = "rebase"
	opReview      = "review"
	opSetup       = "setup"
	opStop        = "stop"
	// opRefreshTail is the oplog kind of a failed Refresh tail (category git).
	opRefreshTail      = "refreshTail"
	opTerminalLost     = "The terminal never started the session."
	opLaunchSuperseded = "A newer launch or a stage move replaced this launch."
)

// sessionOps holds each live agent session's op until its outcome lands, keyed by session record
// id.
type sessionOps struct {
	mu sync.Mutex
	m  map[string]*oplog.Op
}

func (s *sessionOps) put(id string, op *oplog.Op) {
	if op == nil || id == "" {
		return
	}
	s.mu.Lock()
	if s.m == nil {
		s.m = map[string]*oplog.Op{}
	}
	s.m[id] = op
	s.mu.Unlock()
}

func (s *sessionOps) peek(id string) *oplog.Op {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.m[id]
}

func (s *sessionOps) take(id string) *oplog.Op {
	s.mu.Lock()
	defer s.mu.Unlock()
	op := s.m[id]
	delete(s.m, id)
	return op
}

func (b *TaskBoard) opSubject(taskID string) string {
	if taskID == "" {
		return ""
	}
	t, err := b.deps.Tasks.GetTask(taskID)
	if err != nil {
		return ""
	}
	switch {
	case t.Title != "":
		return t.Title
	case t.JiraKey != "":
		return t.JiraKey
	}
	return ""
}

// startSessionOp opens a session op for a task; origin (user from the UI, auto on the board
// context) comes from ctx.
func (b *TaskBoard) startSessionOp(ctx context.Context, kind, taskID, provider, command string) *oplog.Op {
	op := b.deps.Ops.Start(oplog.WithOrigin(ctx, originOf(ctx, taskID)), oplog.Meta{
		Category: oplog.CategorySession, Kind: kind, Source: provider, Subject: b.opSubject(taskID),
	})
	if command != "" {
		op.SetCommand(command)
	}
	return op
}

func originOf(ctx context.Context, taskID string) oplog.Origin {
	o, _ := oplog.OriginFrom(ctx)
	o.TaskID = taskID
	o.Background = false
	return o
}

func (b *TaskBoard) finishRunOp(sessionID string, out outcome) {
	op := b.sessionOps.take(sessionID)
	if op == nil {
		return
	}
	switch {
	case out.noAdvance:
		op.Finish(oplog.StatusCancelled, "")
	case out.state == model.AdeRunDone || out.state == model.AdeRunBack:
		op.Finish(oplog.StatusOK, "")
	default:
		op.Finish(oplog.StatusError, out.note)
	}
}

// cancelRunOp registers a Cancel on the op that stops the run; it only signals, as Log.Cancel holds
// the log lock.
func (b *TaskBoard) cancelRunOp(op *oplog.Op, runID string) {
	op.SetCancel(func() bool { return b.cancelLive(b.live, runID, errStopped) != nil })
}

// mcpRecorder is agentmcp.Options.OnToolCall: records each tools/call as an mcp op and hands the
// handler a ctx carrying it.
func (b *TaskBoard) mcpRecorder(ctx context.Context, c agentmcp.ToolCall) (context.Context, func(isError bool, text string, err error)) {
	o := oplog.Origin{Module: oplog.ModuleADE, Trigger: oplog.TriggerMCP, Label: "MCP " + c.Tool, TaskID: c.TaskID}
	ctx = oplog.WithOrigin(ctx, o)
	op := b.deps.Ops.Start(ctx, oplog.Meta{
		Category: oplog.CategoryMCP, Kind: mcpOpKind(c), Source: "MCP " + c.Tool, Subject: b.opSubject(c.TaskID),
	})
	op.SetCommand(c.Tool + " " + oplog.RedactJSON(c.Args, 2<<10))
	return oplog.WithOp(ctx, op), func(isError bool, text string, err error) {
		oplog.FinishCall(op, isError, text, err)
		b.markStateDirty(c.TaskID, true) // tool call is agent activity
	}
}

// mcpOpKind is a tool call's op kind: the tool, or for state its action.
func mcpOpKind(c agentmcp.ToolCall) string {
	if c.Tool != agentmcp.State.Tool {
		return c.Tool
	}
	var a struct {
		Action string `json:"action"`
	}
	if json.Unmarshal(c.Args, &a) != nil || a.Action == "" {
		return c.Tool
	}
	return a.Action
}

// recordSessionEnd logs one stop of an interactive session: user stop, terminal exit (auto) or a
// launch whose terminal never opened (error).
func (t *Tracker) recordSessionEnd(recordID, trigger, status, msg string) {
	if t.deps.Ops == nil {
		return
	}
	rec, err := t.deps.Store.Get(recordID)
	if err != nil || rec == nil {
		return
	}
	subject := ""
	if t.deps.OpSubject != nil {
		subject = t.deps.OpSubject(rec.TaskID)
	}
	ctx := oplog.WithOrigin(context.Background(), oplog.Origin{Module: oplog.ModuleADE, Trigger: trigger, TaskID: rec.TaskID})
	t.deps.Ops.Record(ctx, oplog.Meta{Category: oplog.CategorySession, Kind: opStop, Source: rec.Provider, Subject: subject}, status, msg)
}
