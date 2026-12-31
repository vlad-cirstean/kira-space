package adeflow_test

import (
	"context"
	"encoding/json"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/agentctx"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/terminal"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// The brief a new or cleared session gets from its hooks, over every start path. A launch writes
// nothing to the terminal for it, so no turn starts.

// briefSession is one opened launch and the hook endpoint its agent reports to.
type briefSession struct {
	app    *flowharness.App
	launch adewire.Launch
	stem   string
	sock   string
	token  string
}

func fakeEnvStems(app *flowharness.App) []string {
	files, _ := filepath.Glob(filepath.Join(app.FakeDir, "*.env"))
	stems := make([]string, len(files))
	for i, f := range files {
		stems[i] = strings.TrimSuffix(f, ".env")
	}
	return stems
}

// openBriefed opens launch with open and waits for the agent's recorded hook endpoint.
func openBriefed(t *testing.T, app *flowharness.App, launch adewire.Launch, open func()) briefSession {
	t.Helper()
	before := fakeEnvStems(app)
	open()
	s := briefSession{app: app, launch: launch}
	testx.WaitUntil(t, waitFor, func() bool {
		for _, stem := range fakeEnvStems(app) {
			if slices.Contains(before, stem) {
				continue
			}
			raw, _ := os.ReadFile(stem + ".env")
			env := envOf(t, string(raw))
			if env["KIRA_AGENT_HOOK_SOCKET"] != "" {
				s.stem, s.sock, s.token = stem, env["KIRA_AGENT_HOOK_SOCKET"], env["KIRA_AGENT_HOOK_TOKEN"]
				return true
			}
		}
		return false
	})
	waitSession(t, app, launch.SessionID, "running")
	return s
}

func openSession(t *testing.T, app *flowharness.App, launch adewire.Launch) briefSession {
	t.Helper()
	return openBriefed(t, app, launch, func() { openLaunch(t, app, launch) })
}

// start posts a SessionStart of source and returns the text the agent would get, "" for none.
func (s briefSession) start(t *testing.T, source string) string {
	t.Helper()
	body := postDecision(t, s.sock, s.token, s.launch.TerminalID,
		`{"hook_event_name":"SessionStart","session_id":"s1","source":"`+source+`"}`)
	if body == "" {
		return ""
	}
	var reply struct {
		Out struct {
			Event string `json:"hookEventName"`
			Text  string `json:"additionalContext"`
		} `json:"hookSpecificOutput"`
	}
	if err := json.Unmarshal([]byte(body), &reply); err != nil || reply.Out.Event != "SessionStart" {
		t.Fatalf("SessionStart %s answer = %q, %v", source, body, err)
	}
	return reply.Out.Text
}

func (s briefSession) prompt() string {
	raw, _ := os.ReadFile(s.stem + ".prompt")
	return strings.TrimSpace(string(raw))
}

func wantLines(t *testing.T, label, text string, want ...string) {
	t.Helper()
	for _, w := range want {
		if !strings.Contains(text, w) {
			t.Errorf("%s: brief lacks %q:\n%s", label, w, text)
		}
	}
}

func TestSessionBrief(t *testing.T) {
	hold := filepath.Join(t.TempDir(), "never")
	app := flowharness.New(t, flowharness.WithTrackerGrace(time.Second))
	claude(app, map[string][]fakeagent.Action{"*": {{WaitFile: hold}}})
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	app.W.Windows.Add(sessionWindow, 0, nil, func() {})
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	var opened []briefSession
	app.W.AdeBoard.SetLaunchOpener(func(_ context.Context, l adewire.Launch, _, _ string) error {
		opened = append(opened, openBriefed(t, app, l, func() {
			app.OpenAgent(t, terminal.OpenArgs{
				TerminalID: l.TerminalID, Cwd: l.Cwd, Cols: 100, Rows: 30, WindowKey: sessionWindow,
				Command: l.Command, LaunchKind: terminal.LaunchKindAgent,
			})
		}))
		return nil
	})
	folder := func(taskID string) string { return filepath.Join(app.SpaceHome, "tasks", taskID) }
	branch := func(taskID, name string) adewire.Branch {
		t.Helper()
		br, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: branchOf(t, board(t, app), taskID, rec.ID).ID, Name: name})
		if err != nil {
			t.Fatal(err)
		}
		return br
	}

	// The orchestrator, started on the repo's main checkout.
	task := createTask(t, app, "Ship login", rec.ID)
	launch, err := app.W.AdeTask.StartTask(ctx, adewire.StartTaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatal(err)
	}
	orch := openSession(t, app, launch)
	text := orch.start(t, "startup")
	wantLines(t, "orchestrator", text, "Kira brief for this session.", "Task: Ship login", "You are the orchestrator of this task.",
		"Working folder: "+launch.Cwd, "Task files: "+folder(task.ID), "Playbooks: ")
	if strings.Contains(text, "- Repo:") || strings.Contains(text, "Step:") {
		t.Errorf("orchestrator with no branch and no step:\n%s", text)
	}
	if got := orch.start(t, "resume"); got != "" {
		t.Errorf("resume answered %q, want nothing: the conversation holds the brief", got)
	}
	if got := orch.start(t, "compact"); !strings.Contains(got, "Kira reminder (after compaction)") {
		t.Errorf("compact = %q, want the reminder", got)
	}
	call := agentmcp.SpaceCall{TaskID: task.ID, Role: agentmcp.RoleOrchestrator}
	if _, err := app.W.AdeBoard.SetSteps(ctx, call, []agentmcp.StepEntry{{Name: "implement", Goal: "Form validates."}}); err != nil {
		t.Fatal(err)
	}
	if _, err := app.W.AdeBoard.EnterStep(ctx, call, "implement"); err != nil {
		t.Fatal(err)
	}
	wantLines(t, "cleared orchestrator", orch.start(t, "clear"), "Step: implement. Goal: Form validates.")
	if p := orch.prompt(); p != "" {
		t.Errorf("orchestrator got a first prompt:\n%s", p)
	}

	// A spawned agent: named after the step, in the branch's worktree.
	wt := branch(task.ID, "feat/brief-impl")
	if _, err := app.W.AdeBoard.LaunchAgent(ctx, call, agentmcp.LaunchAgentArgs{Name: "implement", Worktree: wt.Worktree, Prompt: "go"}); err != nil {
		t.Fatalf("agent.spawn: %v", err)
	}
	spawned := opened[0]
	text = spawned.start(t, "startup")
	wantLines(t, "spawned", text, "You are the agent implement of this task.", "- Repo: api · Branch: feat/brief-impl · Worktree: ",
		"Step: implement. Goal: Form validates.", "Handover draft: "+filepath.Join(folder(task.ID), "handovers", "draft-implement.md"),
		"state step.finish once")
	if strings.Contains(text, "Playbooks:") {
		t.Errorf("a named agent got the playbooks:\n%s", text)
	}

	// Ad hoc on a row.
	adhocTask := createTask(t, app, "Look around", rec.ID)
	row := branch(adhocTask.ID, "feat/brief-adhoc")
	launch, err = app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: row.ID})
	if err != nil {
		t.Fatal(err)
	}
	adhoc := openSession(t, app, launch)
	wantLines(t, "ad hoc", adhoc.start(t, "startup"), "Task: Look around", "You are the orchestrator of this task.",
		"- Repo: api · Branch: feat/brief-adhoc", "Task files: "+folder(adhocTask.ID))
	if p := adhoc.prompt(); p != "" {
		t.Errorf("ad hoc got a first prompt:\n%s", p)
	}

	// Branch Start: Kira's own first message holds the brief already; an edited one does not.
	for _, c := range []struct {
		title, branch, message string
		startupAnswered        bool
	}{
		{"Composed start", "feat/brief-composed", "", false},
		{"Edited start", "feat/brief-edited", "Do the other thing", true},
	} {
		tk := createTask(t, app, c.title, rec.ID)
		row := branch(tk.ID, c.branch)
		launch, err := app.W.AdeTask.StartBranch(ctx, adewire.StartBranchArgs{BranchID: row.ID, Message: c.message})
		if err != nil {
			t.Fatal(err)
		}
		s := openSession(t, app, launch)
		if got := s.start(t, "startup"); (got != "") != c.startupAnswered {
			t.Errorf("%s: startup answer = %q, want answered %v", c.title, got, c.startupAnswered)
		}
		wantLines(t, c.title+" after /clear", s.start(t, "clear"), "Task: "+c.title, "- Repo: api · Branch: "+c.branch)
		// The second startup of a session is never the one the composed message covered.
		wantLines(t, c.title+" next startup", s.start(t, "startup"), "Task: "+c.title)
	}

	// A child task's orchestrator is told its parent and the parent's folder.
	child, err := app.W.AdeBoard.SpawnTask(ctx, call, createArgs("Child work", "", "Do a part."))
	if err != nil || child.Outcome != agentmcp.TaskCreated {
		t.Fatalf("create_task = %+v, %v", child, err)
	}
	launch, err = app.W.AdeTask.StartTask(ctx, adewire.StartTaskArgs{TaskID: child.TaskID})
	if err != nil {
		t.Fatal(err)
	}
	wantLines(t, "child", openSession(t, app, launch).start(t, "startup"), "Task: Child work",
		"Parent task: Ship login, folder "+folder(task.ID), "Task files: "+folder(child.TaskID))
}

// openCodeInstructions is the instructions list of the launch recorded under stem.
func openCodeInstructions(t *testing.T, app *flowharness.App, stem string) []string {
	t.Helper()
	var raw []byte
	testx.WaitUntil(t, waitFor, func() bool {
		raw, _ = os.ReadFile(filepath.Join(app.FakeDir, stem+".env"))
		return len(raw) > 0
	})
	for _, line := range strings.Split(string(raw), "\n") {
		kv, err := strconv.Unquote(line)
		if err != nil {
			continue
		}
		if content, ok := strings.CutPrefix(kv, "OPENCODE_CONFIG_CONTENT="); ok {
			var doc struct {
				Instructions []string `json:"instructions"`
			}
			if err := json.Unmarshal([]byte(content), &doc); err != nil {
				t.Fatal(err)
			}
			return doc.Instructions
		}
	}
	t.Fatalf("no OPENCODE_CONFIG_CONTENT in %s", raw)
	return nil
}

// OpenCode takes no hook answer at a session's start: the brief is a second instructions file,
// written per launch and removed with it.
func TestSessionBriefOpenCode(t *testing.T) {
	hold := filepath.Join(t.TempDir(), "never")
	app := flowharness.New(t, flowharness.WithOpenCode(), flowharness.WithTrackerGrace(time.Second))
	app.Scenario(fakeagent.Scenario{OpenCode: map[string][]fakeagent.Action{"*": {{WaitFile: hold}}}})
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	app.W.Windows.Add(sessionWindow, 0, nil, func() {})
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	cur, err := app.W.AgentContextSvc.Get()
	if err != nil {
		t.Fatal(err)
	}
	if _, err := app.W.AgentContextSvc.Save(agentctx.SaveArgs{Text: "OWNER CONTEXT\n", BaseHash: cur.Hash}); err != nil {
		t.Fatal(err)
	}
	task := createTask(t, app, "Fix login", rec.ID)
	row, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: branchOf(t, board(t, app), task.ID, rec.ID).ID, Name: "feat/brief-oc"})
	if err != nil {
		t.Fatal(err)
	}
	launch, err := app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: row.ID, Provider: "opencode"})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, app, launch)
	waitSession(t, app, launch.SessionID, "running")
	files := openCodeInstructions(t, app, "opencode-1")
	if len(files) != 2 || !strings.HasSuffix(files[1], ".brief.md") {
		t.Fatalf("instructions = %v, want the context file then the brief", files)
	}
	brief, err := os.ReadFile(files[1])
	if err != nil {
		t.Fatal(err)
	}
	wantLines(t, "opencode", string(brief), "Task: Fix login", "- Repo: api · Branch: feat/brief-oc", "Task files: ")
	if info, err := os.Stat(files[1]); err != nil || info.Mode().Perm() != 0o600 {
		t.Fatalf("brief mode = %v, %v, want 0600", info, err)
	}

	// The plugin's session.created carries no source, so nothing is answered.
	raw, _ := os.ReadFile(filepath.Join(app.FakeDir, "opencode-1.env"))
	var sock, token string
	for _, line := range strings.Split(string(raw), "\n") {
		if kv, err := strconv.Unquote(line); err == nil {
			if v, ok := strings.CutPrefix(kv, "KIRA_AGENT_HOOK_SOCKET="); ok {
				sock = v
			}
			if v, ok := strings.CutPrefix(kv, "KIRA_AGENT_HOOK_TOKEN="); ok {
				token = v
			}
		}
	}
	if got := postDecision(t, sock, token, launch.TerminalID, `{"type":"session.created","sessionID":"ses_brief01"}`); got != "" {
		t.Fatalf("session.created answered %q", got)
	}

	if err := app.W.Terminal.Close(terminal.CloseArgs{TerminalID: launch.TerminalID}); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, launch.SessionID, "stopped")
	testx.WaitUntil(t, waitFor, func() bool { _, err := os.Stat(files[1]); return os.IsNotExist(err) })

	// A resume reads instructions again, with the brief of that moment.
	title := "Fix signup"
	if _, err := app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: task.ID, Patch: adewire.TaskPatch{Title: &title}}); err != nil {
		t.Fatal(err)
	}
	back, err := app.W.AdeTask.TakeOver(ctx, adewire.TakeOverArgs{SessionID: launch.SessionID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, app, back)
	again := openCodeInstructions(t, app, "opencode-2")
	if len(again) != 2 || again[1] == files[1] {
		t.Fatalf("resumed instructions = %v, want a new brief file", again)
	}
	brief, err = os.ReadFile(again[1])
	if err != nil {
		t.Fatal(err)
	}
	wantLines(t, "resumed opencode", string(brief), "Task: Fix signup")
}
