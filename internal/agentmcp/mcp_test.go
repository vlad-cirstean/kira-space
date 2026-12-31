package agentmcp

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"os"
	"path/filepath"
	"reflect"
	"slices"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/internal/harness/claude"
	"github.com/kirathecat/kira-studio/internal/testx"
)

type bearerTransport struct{ token string }

func (b bearerTransport) RoundTrip(r *http.Request) (*http.Response, error) {
	r = r.Clone(r.Context())
	r.Header.Set("Authorization", "Bearer "+b.token)
	return http.DefaultTransport.RoundTrip(r)
}

func connect(t *testing.T, cfgPath, tokenOverride string) (*mcp.ClientSession, error) {
	t.Helper()
	return connectWith(t, cfgPath, tokenOverride, nil)
}

func connectWith(t *testing.T, cfgPath, tokenOverride string, opts *mcp.ClientOptions) (*mcp.ClientSession, error) {
	t.Helper()
	raw, err := os.ReadFile(cfgPath)
	if err != nil {
		t.Fatal(err)
	}
	var cfg struct {
		MCPServers map[string]struct {
			URL     string            `json:"url"`
			Headers map[string]string `json:"headers"`
		} `json:"mcpServers"`
	}
	if err := json.Unmarshal(raw, &cfg); err != nil {
		t.Fatal(err)
	}
	entry := cfg.MCPServers[ServerName]
	token := entry.Headers["Authorization"][len("Bearer "):]
	if tokenOverride != "" {
		token = tokenOverride
	}
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	t.Cleanup(cancel)
	client := mcp.NewClient(&mcp.Implementation{Name: "test", Version: "1"}, opts)
	return client.Connect(ctx, &mcp.StreamableClientTransport{
		Endpoint: entry.URL, HTTPClient: &http.Client{Transport: bearerTransport{token}}, DisableStandaloneSSE: true, MaxRetries: -1,
	}, nil)
}

func TestFinishStepServer(t *testing.T) {
	var mu sync.Mutex
	var got []string
	srv := NewServer(Options{Dir: t.TempDir(), OnFinish: func(runID string, f Finish) {
		mu.Lock()
		got = append(got, runID+"|"+f.Status)
		mu.Unlock()
	}})
	t.Cleanup(func() { _ = srv.Close() })
	cfgA, releaseA, err := srv.Register(Grant{Agent: claude.New(), RunID: "run-a"})
	if err != nil {
		t.Fatal(err)
	}
	cfgB, releaseB, err := srv.Register(Grant{Agent: claude.New(), RunID: "run-b"})
	if err != nil {
		t.Fatal(err)
	}
	defer releaseB()

	if info, err := os.Stat(cfgA); err != nil || info.Mode().Perm() != 0o600 {
		t.Fatalf("config file mode = %v, %v; want 0600", info, err)
	}
	if raw, err := os.ReadFile(cfgA); err != nil || !strings.Contains(string(raw), `"timeout":2100000`) {
		t.Fatalf("grant config = %s (%v), want the 35 minute server timeout", raw, err)
	}
	if _, err := connect(t, cfgA, "not-a-valid-token"); err == nil {
		t.Fatal("a wrong bearer token connected")
	}

	sess, err := connect(t, cfgA, "")
	if err != nil {
		t.Fatalf("connect: %v", err)
	}
	call := func(s *mcp.ClientSession, status string) *mcp.CallToolResult {
		res, err := s.CallTool(context.Background(), &mcp.CallToolParams{Name: "finish_step", Arguments: map[string]any{"status": status, "reason": "r"}})
		if err != nil { // the schema enum refuses an unknown status before the handler runs
			return &mcp.CallToolResult{IsError: true}
		}
		return res
	}
	if res := call(sess, "bogus"); !res.IsError {
		t.Fatal("invalid status accepted")
	}
	if res := call(sess, "done"); res.IsError {
		t.Fatalf("done refused: %v", res.Content)
	}
	sessB, err := connect(t, cfgB, "")
	if err != nil {
		t.Fatal(err)
	}
	call(sessB, "failed")
	mu.Lock()
	want := []string{"run-a|done", "run-b|failed"}
	if len(got) != 2 || got[0] != want[0] || got[1] != want[1] {
		t.Fatalf("finish calls = %v, want %v", got, want)
	}
	mu.Unlock()

	releaseA()
	if _, err := os.Stat(cfgA); !os.IsNotExist(err) {
		t.Fatal("config file survives release")
	}
	if _, err := connect(t, cfgB, "run-a-token-forgotten"); err == nil {
		t.Fatal("forgotten token connected")
	}
}

type fakeSpace struct {
	mu    sync.Mutex
	calls []string
}

func (f *fakeSpace) rec(s string) {
	f.mu.Lock()
	f.calls = append(f.calls, s)
	f.mu.Unlock()
}

func (f *fakeSpace) LaunchAgent(_ context.Context, call SpaceCall, args LaunchAgentArgs) (LaunchAgentResult, error) {
	f.rec("spawn|" + call.TaskID + "|" + args.Name + "|" + args.Model + "|" + args.Effort)
	return LaunchAgentResult{Name: args.Name, Provider: "claude", Model: args.Model, Effort: args.Effort, Worktree: "/wt/1"}, nil
}

func (f *fakeSpace) CancelOperation(ctx context.Context, task, opID string) (CancelOperationResult, error) {
	f.rec("cancelop|" + task + "|" + opID)
	switch opID {
	case "progress":
		ReportProgress(ctx, "preparing one")
		ReportProgress(ctx, "preparing two")
	case "block":
		<-ctx.Done()
		return CancelOperationResult{}, ctx.Err()
	}
	return CancelOperationResult{OpID: opID, Cancelled: true}, nil
}

func (f *fakeSpace) PrepareWorktrees(_ context.Context, call SpaceCall, repo string) (PrepareResult, error) {
	f.rec("prepare|" + call.TaskID + "|" + repo)
	return PrepareResult{Items: []Item{{ID: "api", Status: StatusDone, Message: "ready at /wt/1"}}, Next: "Run code only where state.yaml repos[].prepare is ready."}, nil
}

func (f *fakeSpace) FinishStep(_ context.Context, call SpaceCall, a FinishStepArgs) (string, error) {
	f.rec("finishstep|" + call.TaskID + "|" + a.Name + "|" + a.Outcome + "|" + a.Reason)
	return "[x] 1 Plan", nil
}

func (f *fakeSpace) SetSteps(_ context.Context, call SpaceCall, steps []StepEntry) (string, error) {
	f.rec("setsteps|" + call.TaskID + "|" + strconv.Itoa(len(steps)))
	return "[ ] 1 Plan", nil
}

func (f *fakeSpace) EnterStep(_ context.Context, call SpaceCall, name string) (string, error) {
	f.rec("enterstep|" + call.TaskID + "|" + name)
	return "[>] 1 " + name, nil
}

func (f *fakeSpace) GotoStep(_ context.Context, call SpaceCall, to, reason string) (string, error) {
	f.rec("gotostep|" + call.TaskID + "|" + to + "|" + reason)
	return "[>] 1 " + to, nil
}

func (f *fakeSpace) DecideStep(_ context.Context, call SpaceCall, name, decision, reason string) (string, error) {
	f.rec("decidestep|" + call.TaskID + "|" + name + "|" + decision + "|" + reason)
	return "[x] 1 " + name, nil
}

func (f *fakeSpace) PickWorkflow(_ context.Context, call SpaceCall, workflow, reason string) error {
	f.rec("pickworkflow|" + call.TaskID + "|" + workflow + "|" + reason)
	return nil
}

func (f *fakeSpace) SetStatus(_ context.Context, call SpaceCall, text, reason string) error {
	f.rec("setstatus|" + call.TaskID + "|" + text + "|" + reason)
	return nil
}

func (f *fakeSpace) RecordNote(_ context.Context, call SpaceCall, text string) error {
	f.rec("recordnote|" + call.TaskID + "|" + text)
	return nil
}

func (f *fakeSpace) SendMessage(_ context.Context, call SpaceCall, to, text, _ string) (MessageResult, error) {
	f.rec("sendmessage|" + call.TaskID + "|" + to + "|" + text)
	return MessageResult{Delivered: []string{to}}, nil
}

func (f *fakeSpace) ReplyComment(_ context.Context, _ SpaceCall, id, _ string, resolve bool) (CommentReplyResult, error) {
	f.rec("comment.reply " + id)
	return CommentReplyResult{Resolved: resolve, Open: !resolve}, nil
}

func (f *fakeSpace) ReadAgent(_ context.Context, call SpaceCall, name string, limit int) (string, error) {
	f.rec(fmt.Sprintf("readagent|%s|%s|%d", call.TaskID, name, limit))
	return name + ": idle.", nil
}

func (f *fakeSpace) ListArtifacts(_ context.Context, task string) (TaskArtifacts, error) {
	f.rec("artifacts|" + task)
	return TaskArtifacts{Artifacts: []Artifact{{Kind: ArtifactDoc, Title: "d", Ref: "d.md", Source: "agent"}}}, nil
}

type fakeOrchestrator struct{}

func (fakeOrchestrator) SpawnTask(context.Context, SpaceCall, CreateTaskArgs) (CreateTaskResult, error) {
	return CreateTaskResult{}, nil
}

func toolNames(t *testing.T, s *mcp.ClientSession) map[string]bool {
	t.Helper()
	res, err := s.ListTools(context.Background(), nil)
	if err != nil {
		t.Fatal(err)
	}
	out := map[string]bool{}
	for _, tool := range res.Tools {
		out[tool.Name] = true
	}
	return out
}

func stateCall(t *testing.T, s *mcp.ClientSession, action string, args map[string]any, token ...string) (*mcp.CallToolResult, map[string]any) {
	t.Helper()
	params := &mcp.CallToolParams{Name: "state", Arguments: map[string]any{"action": action, "args": args}}
	if len(token) > 0 {
		params.SetProgressToken(token[0])
	}
	res, err := s.CallTool(context.Background(), params)
	if err != nil {
		t.Fatalf("state %s: %v", action, err)
	}
	reply, _ := res.StructuredContent.(map[string]any)
	return res, reply
}

func firstItem(t *testing.T, reply map[string]any) map[string]any {
	t.Helper()
	items, _ := reply["items"].([]any)
	if len(items) == 0 {
		t.Fatalf("reply has no items: %v", reply)
	}
	return items[0].(map[string]any)
}

// A grant exposes only its own tools and acts on its own task; a released token is dead.
func TestGrantScopes(t *testing.T) {
	space := &fakeSpace{}
	var finished []string
	srv := NewServer(Options{Dir: t.TempDir(), OnFinish: func(runID string, f Finish) { finished = append(finished, runID+"|"+f.Status) }, Space: space})
	t.Cleanup(func() { _ = srv.Close() })

	cfgRun, relRun, err := srv.Register(Grant{Agent: claude.New(), RunID: "run-1", TaskID: "task-1"})
	if err != nil {
		t.Fatal(err)
	}
	defer relRun()
	cfgSpace, relSpace, err := srv.Register(Grant{Agent: claude.New(), TaskID: "task-1", Space: true})
	if err != nil {
		t.Fatal(err)
	}
	cfgBoth, relBoth, err := srv.Register(Grant{Agent: claude.New(), RunID: "run-2", TaskID: "task-2", Space: true})
	if err != nil {
		t.Fatal(err)
	}
	defer relBoth()

	run, err := connect(t, cfgRun, "")
	if err != nil {
		t.Fatal(err)
	}
	if names := toolNames(t, run); len(names) != 1 || !names["finish_step"] {
		t.Fatalf("run-only grant tools = %v", names)
	}
	if res, err := run.CallTool(context.Background(), &mcp.CallToolParams{Name: "state", Arguments: map[string]any{"action": "operation.cancel"}}); err == nil && !res.IsError {
		t.Fatal("run-only grant called the state tool")
	}

	sp, err := connect(t, cfgSpace, "")
	if err != nil {
		t.Fatal(err)
	}
	if names := toolNames(t, sp); len(names) != 1 || !names["state"] {
		t.Fatalf("space-only grant tools = %v", names)
	}
	if res, err := sp.CallTool(context.Background(), &mcp.CallToolParams{Name: "finish_step", Arguments: map[string]any{"status": "done"}}); err == nil && !res.IsError {
		t.Fatal("space-only grant called finish_step")
	}
	if len(finished) != 0 {
		t.Fatalf("finish_step ran for a space grant: %v", finished)
	}

	both, err := connect(t, cfgBoth, "")
	if err != nil {
		t.Fatal(err)
	}
	if names := toolNames(t, both); len(names) != 1 || !names["state"] {
		t.Fatalf("a Space run lists %v, want state only: step.finish replaces finish_step", names)
	}
	if res, reply := stateCall(t, both, "branch.switch", map[string]any{"branch": "feat/x"}); res.IsError || firstItem(t, reply)["status"] != "invalid" || !strings.Contains(fmt.Sprint(firstItem(t, reply)["fix"]), "Bash") {
		t.Fatalf("a removed action must be an invalid item whose fix names Bash: %v", reply)
	}
	if res, reply := stateCall(t, both, "waiting.set", map[string]any{"waitingOn": "CI"}); res.IsError || firstItem(t, reply)["status"] != "invalid" || !strings.Contains(fmt.Sprint(firstItem(t, reply)["fix"]), "status.set {text}") {
		t.Fatalf("the removed waiting.set must be an invalid item whose fix names status.set: %v", reply)
	}
	if res, reply := stateCall(t, sp, "operation.cancel", map[string]any{"opId": "op-1"}); res.IsError || firstItem(t, reply)["status"] != "done" {
		t.Fatalf("operation.cancel: %v", reply)
	}
	for _, name := range []string{"worktree.add", "worktree.remove"} {
		if res, reply := stateCall(t, sp, name, map[string]any{"branch": "feat/x"}); res.IsError || firstItem(t, reply)["status"] != "invalid" || !strings.Contains(fmt.Sprint(firstItem(t, reply)["fix"]), "Bash") {
			t.Fatalf("%s: a removed action must be an invalid item whose fix names Bash: %v", name, reply)
		}
	}
	space.mu.Lock()
	got := space.calls
	space.mu.Unlock()
	want := []string{"cancelop|task-1|op-1"}
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("calls = %v, want %v", got, want)
	}

	raw, err := os.ReadFile(cfgSpace)
	if err != nil {
		t.Fatal(err)
	}
	kept := filepath.Join(t.TempDir(), "kept.json")
	if err := os.WriteFile(kept, raw, 0o600); err != nil {
		t.Fatal(err)
	}
	relSpace()
	if _, err := connect(t, kept, ""); err == nil {
		t.Fatal("a released grant connected")
	}
}

func TestStateInvalidCalls(t *testing.T) {
	srv := NewServer(Options{Dir: t.TempDir(), Space: &fakeSpace{}})
	t.Cleanup(func() { _ = srv.Close() })
	cfg, rel, err := srv.Register(Grant{Agent: claude.New(), TaskID: "task-1", Space: true})
	if err != nil {
		t.Fatal(err)
	}
	defer rel()
	sess, err := connect(t, cfg, "")
	if err != nil {
		t.Fatal(err)
	}
	for name, raw := range map[string]map[string]any{
		"flat":          {"action": "operation.cancel", "opId": "op-1"},
		"stray field":   {"action": "operation.cancel", "args": map[string]any{"opId": "op-1", "color": "red"}},
		"missing field": {"action": "operation.cancel", "args": map[string]any{}},
		"args string":   {"action": "operation.cancel", "args": `{"opId": "op-1"}`},
		"wrong type":    {"action": "operation.cancel", "args": map[string]any{"opId": 7}},
	} {
		res, err := sess.CallTool(context.Background(), &mcp.CallToolParams{Name: "state", Arguments: raw})
		if err != nil || res.IsError {
			t.Fatalf("%s: %v %v, want an invalid item", name, err, res)
		}
		reply, _ := res.StructuredContent.(map[string]any)
		it := firstItem(t, reply)
		if it["status"] != "invalid" || it["fix"] == "" || it["fix"] == nil {
			t.Fatalf("%s: item = %v, want invalid with a fix", name, it)
		}
	}
}

// Every grant's tools/list stays inside its token budget (bytes/4 of the tools/list JSON): the
// schema is paid on each turn of every run.
func TestToolSchemaBudget(t *testing.T) {
	srv := NewServer(Options{Dir: t.TempDir(), Space: &fakeSpace{}, Orchestrator: fakeOrchestrator{}})
	t.Cleanup(func() { _ = srv.Close() })
	for _, c := range []struct {
		name   string
		grant  Grant
		budget int
	}{
		{"run", Grant{RunID: "r", TaskID: "t", Space: true}, 322},
		{"session", Grant{TaskID: "t", SessionID: "s", Space: true}, 322},
		{"session-spawn", Grant{TaskID: "t", SessionID: "s", Space: true, SpawnAgents: true}, 375},
		{"orchestrator", Grant{RunID: "r", TaskID: "t", Space: true, Role: RoleOrchestrator, Spawn: true}, 916},
		{"orchestrator-child", Grant{TaskID: "t", Space: true, Role: RoleOrchestrator}, 559},
	} {
		g := c.grant
		g.Agent = claude.New()
		cfg, rel, err := srv.Register(g)
		if err != nil {
			t.Fatalf("%s: %v", c.name, err)
		}
		sess, err := connect(t, cfg, "")
		if err != nil {
			t.Fatalf("%s: %v", c.name, err)
		}
		res, err := sess.ListTools(context.Background(), nil)
		if err != nil {
			t.Fatalf("%s: %v", c.name, err)
		}
		raw, _ := json.Marshal(res.Tools)
		tokens := len(raw) / 4
		t.Logf("%s: %d tokens (budget %d)", c.name, tokens, c.budget)
		if tokens > c.budget {
			t.Errorf("%s: tools/list is %d tokens, budget %d", c.name, tokens, c.budget)
		}
		rel()
	}
}

// create_task says it waits for the user only while the setting asks them.
func TestCreateTaskText(t *testing.T) {
	srv := NewServer(Options{Dir: t.TempDir(), Space: &fakeSpace{}, Orchestrator: fakeOrchestrator{}})
	t.Cleanup(func() { _ = srv.Close() })
	for _, confirm := range []bool{false, true} {
		cfg, rel, err := srv.Register(Grant{Agent: claude.New(), TaskID: "t", Space: true, Role: RoleOrchestrator, Spawn: true, ConfirmCreate: confirm})
		if err != nil {
			t.Fatal(err)
		}
		sess, err := connect(t, cfg, "")
		if err != nil {
			t.Fatal(err)
		}
		res, err := sess.ListTools(context.Background(), nil)
		if err != nil {
			t.Fatal(err)
		}
		var text string
		for _, tool := range res.Tools {
			if tool.Name == "create_task" {
				text = tool.Description
			}
		}
		if waits := strings.Contains(text, "Ask the user to approve"); waits != confirm {
			t.Errorf("confirm=%v: create_task = %q", confirm, text)
		}
		if atOnce := strings.Contains(text, "It is created at once"); atOnce == confirm {
			t.Errorf("confirm=%v: create_task = %q", confirm, text)
		}
		rel()
	}
}

func TestRegisterRefusesUselessGrants(t *testing.T) {
	srv := NewServer(Options{Dir: t.TempDir(), OnFinish: func(string, Finish) {}, Space: &fakeSpace{}})
	t.Cleanup(func() { _ = srv.Close() })
	for _, g := range []Grant{{Agent: claude.New()}, {Agent: claude.New(), Space: true}, {Agent: claude.New(), RunID: "r", Space: true}, {RunID: "r"}} {
		if _, _, err := srv.Register(g); err == nil {
			t.Errorf("Register(%+v) accepted", g)
		}
	}
	noTools := NewServer(Options{Dir: t.TempDir(), OnFinish: func(string, Finish) {}})
	t.Cleanup(func() { _ = noTools.Close() })
	if _, _, err := noTools.Register(Grant{Agent: claude.New(), TaskID: "t", Space: true}); err == nil {
		t.Error("a Space grant without tools accepted")
	}
}

// A run grant's finish_step status enum is its step's result ids plus needs_input; any other id is
// refused.
func TestFinishStepStatusEnum(t *testing.T) {
	var got []string
	srv := NewServer(Options{Dir: t.TempDir(), OnFinish: func(_ string, f Finish) { got = append(got, f.Status) }})
	t.Cleanup(func() { _ = srv.Close() })
	enum := func(cfg string) []any {
		s, err := connect(t, cfg, "")
		if err != nil {
			t.Fatal(err)
		}
		res, err := s.ListTools(context.Background(), nil)
		if err != nil || len(res.Tools) != 1 {
			t.Fatalf("tools: %v %v", res, err)
		}
		sch, _ := json.Marshal(res.Tools[0].InputSchema)
		var parsed struct {
			Properties struct {
				Status struct {
					Enum []any `json:"enum"`
				} `json:"status"`
			} `json:"properties"`
		}
		if err := json.Unmarshal(sch, &parsed); err != nil {
			t.Fatal(err)
		}
		return parsed.Properties.Status.Enum
	}
	implicit, relI, err := srv.Register(Grant{Agent: claude.New(), RunID: "run-i"})
	if err != nil {
		t.Fatal(err)
	}
	defer relI()
	if e := enum(implicit); !reflect.DeepEqual(e, []any{"done", "failed", "needs_input"}) {
		t.Fatalf("implicit enum = %v", e)
	}
}

func TestReleaseCancelsBlockedCall(t *testing.T) {
	space := &fakeSpace{}
	srv := NewServer(Options{Dir: t.TempDir(), OnFinish: func(string, Finish) {}, Space: space})
	t.Cleanup(func() { _ = srv.Close() })
	cfg, release, err := srv.Register(Grant{Agent: claude.New(), TaskID: "task-1", Space: true})
	if err != nil {
		t.Fatal(err)
	}
	sess, err := connect(t, cfg, "")
	if err != nil {
		t.Fatal(err)
	}
	done := make(chan *mcp.CallToolResult, 1)
	go func() {
		res, _ := sess.CallTool(context.Background(), &mcp.CallToolParams{Name: "state", Arguments: map[string]any{"action": "operation.cancel", "args": map[string]any{"opId": "block"}}})
		done <- res
	}()
	testx.WaitUntil(t, 10*time.Second, func() bool { // the call reached the blocking space op
		space.mu.Lock()
		defer space.mu.Unlock()
		return slices.Contains(space.calls, "cancelop|task-1|block")
	})
	release()
	select {
	case res := <-done:
		if res != nil && !res.IsError {
			t.Fatalf("released call succeeded: %+v", res)
		}
	case <-time.After(5 * time.Second):
		t.Fatal("blocked call outlived its release")
	}
}

func TestOnToolCallReportsEveryCall(t *testing.T) {
	type seen struct {
		call  ToolCall
		isErr bool
	}
	var mu sync.Mutex
	var got []seen
	srv := NewServer(Options{Dir: t.TempDir(), OnFinish: func(string, Finish) {},
		OnToolCall: func(ctx context.Context, c ToolCall) (context.Context, func(bool, string, error)) {
			return ctx, func(isErr bool, _ string, _ error) {
				mu.Lock()
				got = append(got, seen{c, isErr})
				mu.Unlock()
			}
		}})
	t.Cleanup(func() { _ = srv.Close() })
	cfg, release, err := srv.Register(Grant{Agent: claude.New(), RunID: "run-1", TaskID: "task-1"})
	if err != nil {
		t.Fatal(err)
	}
	defer release()
	sess, err := connect(t, cfg, "")
	if err != nil {
		t.Fatal(err)
	}
	if _, err := sess.CallTool(context.Background(), &mcp.CallToolParams{Name: "finish_step", Arguments: map[string]any{"status": "done"}}); err != nil {
		t.Fatal(err)
	}
	mu.Lock()
	defer mu.Unlock()
	if len(got) != 1 || got[0].call.Tool != "finish_step" || got[0].call.RunID != "run-1" || got[0].call.TaskID != "task-1" || got[0].isErr {
		t.Fatalf("calls = %+v", got)
	}
}

// A state call reports progress to a client that sent a progress token, in order, before its
// result.
func TestStateReportsProgress(t *testing.T) {
	srv := NewServer(Options{Dir: t.TempDir(), Space: &fakeSpace{}})
	t.Cleanup(func() { _ = srv.Close() })
	cfg, rel, err := srv.Register(Grant{Agent: claude.New(), TaskID: "task-1", Space: true})
	if err != nil {
		t.Fatal(err)
	}
	defer rel()
	var mu sync.Mutex
	got := map[float64]string{}
	cs, err := connectWith(t, cfg, "", &mcp.ClientOptions{ProgressNotificationHandler: func(_ context.Context, req *mcp.ProgressNotificationClientRequest) {
		mu.Lock()
		got[req.Params.Progress] = req.Params.Message
		mu.Unlock()
	}})
	if err != nil {
		t.Fatal(err)
	}
	if res, _ := stateCall(t, cs, "operation.cancel", map[string]any{"opId": "progress"}, "tok"); res.IsError {
		t.Fatalf("state: %v", res)
	}
	// The client runs notification handlers on their own goroutines: wait, then compare by the
	// increasing progress value the server stamped.
	testx.WaitUntil(t, 5*time.Second, func() bool {
		mu.Lock()
		defer mu.Unlock()
		return len(got) == 2
	})
	mu.Lock()
	defer mu.Unlock()
	if got[1] != "preparing one" || got[2] != "preparing two" {
		t.Fatalf("progress = %v, want 1 then 2 with the two messages", got)
	}
}

func TestNoProofTool(t *testing.T) {
	srv := NewServer(Options{Dir: t.TempDir(), Space: &fakeSpace{}})
	t.Cleanup(func() { _ = srv.Close() })
	for _, g := range []Grant{
		{Agent: claude.New(), TaskID: "task-1", Space: true},
		{Agent: claude.New(), RunID: "run-1", TaskID: "task-1", Space: true},
	} {
		cfg, rel, err := srv.Register(g)
		if err != nil {
			t.Fatal(err)
		}
		defer rel()
		s, err := connect(t, cfg, "")
		if err != nil {
			t.Fatal(err)
		}
		for name := range toolNames(t, s) {
			if strings.Contains(name, "proof") || name == "create" {
				t.Errorf("grant %+v lists %q", g, name)
			}
		}
		_ = s.Close()
	}
}

// A step session lists agent.spawn only with the SpawnAgents grant; an orchestrator always does.
func TestAgentSpawnListing(t *testing.T) {
	srv := NewServer(Options{Dir: t.TempDir(), Space: &fakeSpace{}, Orchestrator: fakeOrchestrator{}})
	t.Cleanup(func() { _ = srv.Close() })
	for name, c := range map[string]struct {
		grant Grant
		want  bool
	}{
		"step off":     {Grant{TaskID: "t", SessionID: "s", Space: true}, false},
		"step on":      {Grant{TaskID: "t", SessionID: "s", Space: true, SpawnAgents: true}, true},
		"orchestrator": {Grant{TaskID: "t", SessionID: "s", Space: true, Role: RoleOrchestrator}, true},
	} {
		g := c.grant
		g.Agent = claude.New()
		cfg, rel, err := srv.Register(g)
		if err != nil {
			t.Fatalf("%s: %v", name, err)
		}
		sess, err := connect(t, cfg, "")
		if err != nil {
			t.Fatalf("%s: %v", name, err)
		}
		res, err := sess.ListTools(context.Background(), nil)
		if err != nil {
			t.Fatalf("%s: %v", name, err)
		}
		raw, _ := json.Marshal(res.Tools)
		if got := strings.Contains(string(raw), "agent.spawn"); got != c.want {
			t.Errorf("%s: agent.spawn listed = %v, want %v", name, got, c.want)
		}
		rel()
	}
}

// A step session finishes as failed with no reason; the status and the four timeline moves stay
// the orchestrator's.
func TestStepGrantOpenActions(t *testing.T) {
	space := &fakeSpace{}
	srv := NewServer(Options{Dir: t.TempDir(), Space: space})
	t.Cleanup(func() { _ = srv.Close() })
	cfg, rel, err := srv.Register(Grant{Agent: claude.New(), TaskID: "task-1", SessionID: "s", Space: true})
	if err != nil {
		t.Fatal(err)
	}
	defer rel()
	sess, err := connect(t, cfg, "")
	if err != nil {
		t.Fatal(err)
	}
	res, err := sess.ListTools(context.Background(), nil)
	if err != nil {
		t.Fatal(err)
	}
	raw, _ := json.Marshal(res.Tools)
	for _, a := range []string{"waiting.set", "status.set", "step.enter", "step.goto", "step.decide", "workflow.pick"} {
		if strings.Contains(string(raw), a+":") {
			t.Errorf("step grant lists %s", a)
		}
	}
	if _, reply := stateCall(t, sess, "step.finish", map[string]any{"status": "failed"}); firstItem(t, reply)["status"] == "invalid" {
		t.Errorf("failed without a reason refused: %v", reply)
	}
	if _, reply := stateCall(t, sess, "status.set", map[string]any{"text": "review"}); firstItem(t, reply)["status"] != "invalid" || !strings.Contains(fmt.Sprint(firstItem(t, reply)["message"]), "message.send") {
		t.Errorf("status.set from a step agent: %v", reply)
	}

	orch, relOrch, err := srv.Register(Grant{Agent: claude.New(), TaskID: "task-1", Space: true, Role: RoleOrchestrator})
	if err != nil {
		t.Fatal(err)
	}
	defer relOrch()
	lead, err := connect(t, orch, "")
	if err != nil {
		t.Fatal(err)
	}
	listed, err := lead.ListTools(context.Background(), nil)
	if err != nil {
		t.Fatal(err)
	}
	lines, _ := json.Marshal(listed.Tools)
	for _, want := range []string{"status.set:", fmt.Sprintf("Max %d characters", MaxStatusRunes)} {
		if !strings.Contains(string(lines), want) {
			t.Errorf("orchestrator list lacks %q", want)
		}
	}
	if _, reply := stateCall(t, sess, "step.finish", map[string]any{"status": "skipped"}); firstItem(t, reply)["status"] == "invalid" {
		t.Errorf("skipped without a reason refused: %v", reply)
	}
	if _, reply := stateCall(t, sess, "step.goto", map[string]any{"to": "Plan"}); firstItem(t, reply)["status"] != "invalid" {
		t.Errorf("step.goto accepted for a step agent: %v", reply)
	}
}
