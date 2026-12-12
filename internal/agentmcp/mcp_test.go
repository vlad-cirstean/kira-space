package agentmcp

import (
	"context"
	"encoding/json"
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
	mu     sync.Mutex
	calls  []string
	finish SubmitFinish
}

func (f *fakeSpace) rec(s string) {
	f.mu.Lock()
	f.calls = append(f.calls, s)
	f.mu.Unlock()
}

func (f *fakeSpace) DeclareRepos(_ context.Context, task string, repos []string) (TaskInfo, error) {
	f.rec("declare|" + task + "|" + repos[0])
	return TaskInfo{Title: "t-" + task, Repos: []TaskRepo{}, Registered: []RegisteredRepo{}}, nil
}

func (f *fakeSpace) SetAgentBase(ctx context.Context, call SpaceCall, args SetBaseArgs) (SetBaseResult, error) {
	return SetBaseResult{Repo: args.Repo, Branch: args.Branch, Base: args.Base}, nil
}

func (f *fakeSpace) AddWorktree(_ context.Context, call SpaceCall, args AddWorktreeArgs) (GitStateResult, error) {
	f.rec("wtadd|" + call.TaskID + "|" + args.Repo + "|" + args.Branch + "|" + args.Base)
	return GitStateResult{Repo: "api", Branch: args.Branch, Worktree: "/wt/1"}, nil
}

func (f *fakeSpace) SwitchBranch(_ context.Context, call SpaceCall, args SwitchBranchArgs) (GitStateResult, error) {
	f.rec("switch|" + call.TaskID + "|" + args.Worktree + "|" + args.Branch + "|" + args.Base)
	return GitStateResult{Repo: "api", Branch: args.Branch, Worktree: "/wt/1"}, nil
}

func (f *fakeSpace) RenameBranch(_ context.Context, call SpaceCall, args RenameBranchArgs) (GitStateResult, error) {
	f.rec("rename|" + call.TaskID + "|" + args.Repo + "|" + args.Branch + "|" + args.Name)
	return GitStateResult{Repo: "api", Branch: args.Name}, nil
}

func (f *fakeSpace) LaunchAgent(_ context.Context, call SpaceCall, args LaunchAgentArgs) (LaunchAgentResult, error) {
	f.rec("spawn|" + call.TaskID + "|" + args.Name + "|" + args.Model + "|" + args.Effort)
	return LaunchAgentResult{Name: args.Name, Provider: "claude", Model: args.Model, Effort: args.Effort, Worktree: "/wt/1"}, nil
}

func (f *fakeSpace) RemoveWorktree(ctx context.Context, call SpaceCall, args RemoveWorktreeArgs) (RemoveWorktreeResult, error) {
	f.rec("remove|" + call.TaskID + "|" + args.Repo + "/" + args.Branch + "|" + args.Worktree)
	switch args.Repo {
	case "progress":
		ReportProgress(ctx, "preparing one")
		ReportProgress(ctx, "preparing two")
	case "gone":
		return RemoveWorktreeResult{}, ToolError("repo is no longer registered")
	case "block":
		<-ctx.Done()
		return RemoveWorktreeResult{}, ctx.Err()
	}
	return RemoveWorktreeResult{Repo: args.Repo, Branch: args.Branch, Outcome: BranchRemoved, Next: "Removed worktree."}, nil
}

func (f *fakeSpace) CancelOperation(_ context.Context, task, opID string) (CancelOperationResult, error) {
	f.rec("cancelop|" + task + "|" + opID)
	return CancelOperationResult{OpID: opID, Cancelled: true}, nil
}

func (f *fakeSpace) SubmitForFinish(context.Context, SpaceCall, string, bool) (SubmitFinish, error) {
	return f.finish, nil
}

func (f *fakeSpace) FinishSession(_ context.Context, call SpaceCall) (string, error) {
	f.rec("finishsession|" + call.TaskID)
	return "Stage finished.", nil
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

func (f *fakeSpace) SetStatus(_ context.Context, call SpaceCall, status, reason string) (StatusResult, error) {
	f.rec("setstatus|" + call.TaskID + "|" + status + "|" + reason)
	return StatusResult{ID: status, Name: status}, nil
}

func (f *fakeSpace) RecordNote(_ context.Context, call SpaceCall, text string) error {
	f.rec("recordnote|" + call.TaskID + "|" + text)
	return nil
}

func (f *fakeSpace) SendMessage(_ context.Context, call SpaceCall, to, text, _ string) (MessageResult, error) {
	f.rec("sendmessage|" + call.TaskID + "|" + to + "|" + text)
	return MessageResult{Delivered: []string{to}}, nil
}

func (f *fakeSpace) ListArtifacts(_ context.Context, task string) (TaskArtifacts, error) {
	f.rec("artifacts|" + task)
	return TaskArtifacts{Artifacts: []Artifact{{Kind: ArtifactDoc, Title: "d", Ref: "d.md", Source: "agent"}}}, nil
}

type fakeOrchestrator struct{}

func (fakeOrchestrator) SpawnTask(context.Context, SpaceCall, CreateTaskArgs) (CreateTaskResult, error) {
	return CreateTaskResult{}, nil
}

type fakeReviewer struct{}

func (fakeReviewer) Reply(string, string, string, bool) error { return nil }

type fakeSandbox struct{}

func (fakeSandbox) FetchRemote(context.Context, string, string) (RemoteResult, error) {
	return RemoteResult{}, nil
}

func (fakeSandbox) PushBranch(context.Context, string, bool) (RemoteResult, error) {
	return RemoteResult{}, nil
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
	if res, err := run.CallTool(context.Background(), &mcp.CallToolParams{Name: "state", Arguments: map[string]any{"action": "repo.declare"}}); err == nil && !res.IsError {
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
	if res, reply := stateCall(t, both, "repo.declare", map[string]any{"repos": []any{"api"}}); res.IsError || firstItem(t, reply)["status"] != "done" {
		t.Fatalf("repo.declare: %v", reply)
	}
	if res, reply := stateCall(t, sp, "operation.cancel", map[string]any{"opId": "op-1"}); res.IsError || firstItem(t, reply)["status"] != "done" {
		t.Fatalf("operation.cancel: %v", reply)
	}
	if res, reply := stateCall(t, sp, "worktree.remove", map[string]any{"repo": "api", "branch": "feat/x"}); res.IsError || firstItem(t, reply)["status"] != "done" {
		t.Fatalf("worktree.remove: %v", reply)
	}
	if res, reply := stateCall(t, sp, "worktree.remove", map[string]any{"worktree": "/w/x"}); res.IsError || firstItem(t, reply)["status"] != "done" {
		t.Fatalf("worktree.remove by worktree: %v", reply)
	}
	if res, reply := stateCall(t, both, "worktree.remove", map[string]any{"repo": "gone", "branch": "feat/x"}); res.IsError || firstItem(t, reply)["status"] != "invalid" {
		t.Fatalf("an agent-fixable refusal must be an invalid item, not an error: %v", reply)
	}
	space.mu.Lock()
	got := space.calls
	space.mu.Unlock()
	want := []string{"declare|task-2|api", "cancelop|task-1|op-1", "remove|task-1|api/feat/x|", "remove|task-1|/|/w/x", "remove|task-2|gone/feat/x|"}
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
		"flat":           {"action": "operation.cancel", "opId": "op-1"},
		"stray field":    {"action": "operation.cancel", "args": map[string]any{"opId": "op-1", "color": "red"}},
		"missing field":  {"action": "operation.cancel", "args": map[string]any{}},
		"args string":    {"action": "operation.cancel", "args": `{"opId": "op-1"}`},
		"wrong type":     {"action": "operation.cancel", "args": map[string]any{"opId": 7}},
		"remove blank":   {"action": "worktree.remove", "args": map[string]any{"repo": "", "branch": "x"}},
		"remove nothing": {"action": "worktree.remove", "args": map[string]any{"repo": "", "branch": ""}},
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
	srv := NewServer(Options{Dir: t.TempDir(), Space: &fakeSpace{}, Orchestrator: fakeOrchestrator{}, Review: fakeReviewer{}, SandboxGit: fakeSandbox{}})
	t.Cleanup(func() { _ = srv.Close() })
	review := &ReviewGrant{}
	for _, c := range []struct {
		name   string
		grant  Grant
		budget int
	}{
		{"run", Grant{RunID: "r", TaskID: "t", Space: true}, 475},
		{"session", Grant{TaskID: "t", SessionID: "s", Space: true}, 475},
		{"orchestrator", Grant{RunID: "r", TaskID: "t", Space: true, Role: RoleOrchestrator, Spawn: true}, 1031},
		{"orchestrator-child", Grant{TaskID: "t", Space: true, Role: RoleOrchestrator}, 650},
		{"review", Grant{RunID: "r", TaskID: "t", Review: review}, 335},
		{"push", Grant{RunID: "r", TaskID: "t", Space: true, Sandbox: &SandboxGrant{Push: true}}, 509},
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
	cfg, rel, err := srv.Register(Grant{Agent: claude.New(), RunID: "run-r", Results: []ResultSpec{{ID: "approved", OK: true}, {ID: "changes"}}})
	if err != nil {
		t.Fatal(err)
	}
	defer rel()
	if e := enum(cfg); !reflect.DeepEqual(e, []any{"approved", "changes", "needs_input"}) {
		t.Fatalf("declared enum = %v", e)
	}
	s, err := connect(t, cfg, "")
	if err != nil {
		t.Fatal(err)
	}
	call := func(status string) bool {
		res, err := s.CallTool(context.Background(), &mcp.CallToolParams{Name: "finish_step", Arguments: map[string]any{"status": status, "reason": "r"}})
		return err == nil && !res.IsError
	}
	if call("done") || call("bogus") {
		t.Fatal("a status outside the run's results was accepted")
	}
	if !call("changes") || !reflect.DeepEqual(got, []string{"changes"}) {
		t.Fatalf("declared result refused or misrecorded: %v", got)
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
		res, _ := sess.CallTool(context.Background(), &mcp.CallToolParams{Name: "state", Arguments: map[string]any{"action": "worktree.remove", "args": map[string]any{"repo": "block", "branch": "feat/x"}}})
		done <- res
	}()
	testx.WaitUntil(t, 10*time.Second, func() bool { // the call reached the blocking space op
		space.mu.Lock()
		defer space.mu.Unlock()
		return slices.Contains(space.calls, "remove|task-1|block/feat/x|")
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
	if res, _ := stateCall(t, cs, "worktree.remove", map[string]any{"repo": "progress", "branch": "feat/x"}, "tok"); res.IsError {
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

// An ok step.finish the board refuses (no draft) records nothing and is an invalid item; an
// accepted one carries the submit reply.
func TestStepFinishImplicitSubmit(t *testing.T) {
	var mu sync.Mutex
	var got []string
	fs := &fakeSpace{finish: SubmitFinish{Refuse: "write handovers/draft-build.md, then call state step.finish"}}
	srv := NewServer(Options{Dir: t.TempDir(), Space: fs, OnFinish: func(runID string, f Finish) {
		mu.Lock()
		got = append(got, f.Status)
		mu.Unlock()
	}})
	t.Cleanup(func() { _ = srv.Close() })
	cfg, release, err := srv.Register(Grant{Agent: claude.New(), RunID: "run-1", TaskID: "task-1", Space: true})
	if err != nil {
		t.Fatal(err)
	}
	defer release()
	sess, err := connect(t, cfg, "")
	if err != nil {
		t.Fatal(err)
	}
	res, reply := stateCall(t, sess, "step.finish", map[string]any{"status": "done"})
	if it := firstItem(t, reply); res.IsError || it["status"] != "invalid" || !strings.Contains(it["message"].(string), "draft-build.md") {
		t.Fatalf("ok finish without a draft = %v; want the refusal", reply)
	}
	fs.finish = SubmitFinish{Reply: "accepted 1, pending user 0, invalid 0"}
	res, reply = stateCall(t, sess, "step.finish", map[string]any{"status": "done"})
	if it := firstItem(t, reply); res.IsError || it["status"] != "done" || !strings.Contains(it["message"].(string), "accepted 1, pending user 0, invalid 0") {
		t.Fatalf("ok finish with a draft = %v; want done with the reply", reply)
	}
	mu.Lock()
	defer mu.Unlock()
	if len(got) != 1 || got[0] != "done" {
		t.Fatalf("finishes = %v, want one done", got)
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

// On --resume the CLI replays the first-loaded state schema, so a review round resuming the
// implementer's conversation may not list a newer action.
func TestReviewRoundStateIsSubsetOfSpaceState(t *testing.T) {
	for _, c := range []struct {
		name          string
		sandbox, push bool
	}{{"none", false, false}, {"read only", true, false}, {"push", true, true}} {
		space := actionNames(stateActionsOf(toolSet{space: true, sandbox: c.sandbox, push: c.push}))
		for _, n := range actionNames(stateActionsOf(toolSet{review: true, sandbox: c.sandbox, push: c.push})) {
			if !slices.Contains(space, n) {
				t.Errorf("%s: round action %q missing from the Space state %v", c.name, n, space)
			}
		}
	}
}

// gatedSpace holds SubmitForFinish until released and counts its calls.
type gatedSpace struct {
	*fakeSpace
	entered chan struct{}
	proceed chan struct{}
	mu      sync.Mutex
	submits int
	fail    bool
}

func (g *gatedSpace) SubmitForFinish(context.Context, SpaceCall, string, bool) (SubmitFinish, error) {
	g.mu.Lock()
	g.submits++
	fail := g.fail
	g.mu.Unlock()
	g.entered <- struct{}{}
	<-g.proceed
	if fail {
		return SubmitFinish{Refuse: "fix the draft first"}, nil
	}
	return SubmitFinish{Reply: "submitted"}, nil
}

// Two parallel step.finish calls of a OneShot grant submit once: the second is refused before any
// side effect, and a refused submit frees the slot for the agent's retry.
func TestStepFinishParallelSubmitsOnce(t *testing.T) {
	space := &gatedSpace{fakeSpace: &fakeSpace{}, entered: make(chan struct{}, 4), proceed: make(chan struct{})}
	var mu sync.Mutex
	finishes := 0
	srv := NewServer(Options{Dir: t.TempDir(), OnFinish: func(string, Finish) { mu.Lock(); finishes++; mu.Unlock() }, Space: space})
	t.Cleanup(func() { _ = srv.Close() })
	cfg, release, err := srv.Register(Grant{Agent: claude.New(), RunID: "run-1", TaskID: "task-1", Space: true, OneShot: true})
	if err != nil {
		t.Fatal(err)
	}
	defer release()
	first, err := connect(t, cfg, "")
	if err != nil {
		t.Fatal(err)
	}
	second, err := connect(t, cfg, "")
	if err != nil {
		t.Fatal(err)
	}
	done := make(chan map[string]any, 1)
	go func() {
		_, reply := stateCall(t, first, "step.finish", map[string]any{"status": "done"})
		done <- reply
	}()
	<-space.entered
	_, reply := stateCall(t, second, "step.finish", map[string]any{"status": "done"})
	if it := firstItem(t, reply); it["status"] != "invalid" || !strings.Contains(it["message"].(string), "still being processed") {
		t.Fatalf("parallel call = %v; want a busy refusal", reply)
	}
	close(space.proceed)
	if it := firstItem(t, <-done); it["status"] != "done" {
		t.Fatalf("first call = %v; want done", it)
	}
	if res, reply := stateCall(t, second, "step.finish", map[string]any{"status": "done"}); !res.IsError && firstItem(t, reply)["status"] != "invalid" {
		t.Fatalf("call after the finish = %v; want refused", reply)
	}
	space.mu.Lock()
	defer space.mu.Unlock()
	mu.Lock()
	defer mu.Unlock()
	if space.submits != 1 || finishes != 1 {
		t.Fatalf("submits = %d, finishes = %d; want one each", space.submits, finishes)
	}
}

func TestStepFinishRefusedSubmitFreesSlot(t *testing.T) {
	space := &gatedSpace{fakeSpace: &fakeSpace{}, entered: make(chan struct{}, 4), proceed: make(chan struct{}), fail: true}
	close(space.proceed)
	finishes := 0
	srv := NewServer(Options{Dir: t.TempDir(), OnFinish: func(string, Finish) { finishes++ }, Space: space})
	t.Cleanup(func() { _ = srv.Close() })
	cfg, release, err := srv.Register(Grant{Agent: claude.New(), RunID: "run-1", TaskID: "task-1", Space: true, OneShot: true})
	if err != nil {
		t.Fatal(err)
	}
	defer release()
	sess, err := connect(t, cfg, "")
	if err != nil {
		t.Fatal(err)
	}
	_, reply := stateCall(t, sess, "step.finish", map[string]any{"status": "done"})
	if it := firstItem(t, reply); it["status"] != "invalid" {
		t.Fatalf("refused submit = %v; want invalid", reply)
	}
	space.mu.Lock()
	space.fail = false
	space.mu.Unlock()
	_, reply = stateCall(t, sess, "step.finish", map[string]any{"status": "done"})
	if it := firstItem(t, reply); it["status"] != "done" || finishes != 1 {
		t.Fatalf("retry = %v, finishes %d; want accepted once", reply, finishes)
	}
}
