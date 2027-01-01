package claude

import (
	"encoding/json"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/modelcontextprotocol/go-sdk/mcp"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/internal/testx"
)

type adeFixture struct {
	*realApp
	repo   *rig.Repo
	bare   *rig.Bare
	repoID string
	// repoPath is the repo config's key.
	repoPath string

	dialogMu sync.Mutex
	dialogs  []trialDialog
}

func newAdeFixture(t *testing.T, files map[string]string) *adeFixture {
	return newAdeFixtureWith(t, files)
}

func newAdeFixtureWith(t *testing.T, files map[string]string, opts ...wireapp.Opt) *adeFixture {
	t.Helper()
	app := newRealAppWith(t, opts)
	bare := app.NewBare("api-remote")
	seed := app.NewRepo("api-seed")
	seed.Commit("base", mergeFiles(map[string]string{"base.txt": "base\n"}, files))
	bare.PushFrom(seed)
	clone := bare.Clone(filepath.Join(app.Work, "api"))
	rec, err := app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: clone.Dir})
	if err != nil {
		t.Fatalf("ImportRepo: %v", err)
	}
	return &adeFixture{realApp: app, repo: clone, bare: bare, repoID: rec.ID, repoPath: rec.RepoID}
}

func mergeFiles(a, b map[string]string) map[string]string {
	for k, v := range b {
		a[k] = v
	}
	return a
}

// allowShell lets a TUI session run shell commands unasked; the tests have no one to answer a
// permission prompt.
var allowShell = map[string]string{".claude/settings.json": `{"permissions":{"allow":["Bash"]}}` + "\n"}

// allowTrial lets the trial's sessions run shell, edit files and call both Kira MCP servers
// unasked; a dialog that still shows is a finding (a tool shape the list missed).
var allowTrial = map[string]string{".claude/settings.json": `{"permissions":{"allow":["Bash","Read","Write","Edit","mcp__kira-space__*","` + dbmcp.SessionAllowTool + `"]}}` + "\n"}

// createTask makes a task on the fixture's repo.
func (f *adeFixture) createTask(t *testing.T, title string) adewire.Task {
	t.Helper()
	task, err := f.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: title, CodeRepoIDs: []string{f.repoID}})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	return task
}

// branchRow is the task's branch row in the fixture's repo.
func (f *adeFixture) branchRow(t *testing.T, taskID string) adewire.Branch {
	t.Helper()
	b, err := f.W.AdeTask.Board(ctx)
	if err != nil {
		t.Fatal(err)
	}
	for _, br := range b.Branches {
		if br.TaskID == taskID && br.CodeRepoID == f.repoID {
			return br
		}
	}
	t.Fatalf("task %s has no branch in the repo", taskID)
	return adewire.Branch{}
}

// openOrchestrator names the task's branch, starts its ad hoc TUI session (the task's
// orchestrator), opens its terminal and waits for SessionStart. It returns the launch and the
// event mark taken before the terminal opened.
func (f *adeFixture) openOrchestrator(t *testing.T, task adewire.Task, branch string) (adewire.Launch, int) {
	t.Helper()
	br, err := f.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: f.branchRow(t, task.ID).ID, Name: branch})
	if err != nil || br.Worktree == "" {
		t.Fatalf("SetTaskBranch = %+v, %v", br, err)
	}
	launch, err := f.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID})
	if err != nil {
		t.Fatal(err)
	}
	return f.openLaunch(t, launch)
}

// openLaunch opens a launch's terminal as a window would and waits for SessionStart.
func (f *adeFixture) openLaunch(t *testing.T, launch adewire.Launch) (adewire.Launch, int) {
	t.Helper()
	f.seedClaudeJSON(t, f.repo.Dir, launch.Cwd)
	mark := f.Events.Mark()
	if _, err := f.W.Terminal.Open(terminal.OpenArgs{
		TerminalID: launch.TerminalID, WindowKey: window, Cwd: launch.Cwd, Cols: 120, Rows: 40,
		Command: launch.Command, LaunchKind: terminal.LaunchKindAgent,
	}); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = f.W.Terminal.Close(terminal.CloseArgs{TerminalID: launch.TerminalID}) })
	f.waitAgentEvent(t, mark, launch.TerminalID, "SessionStart", 60*time.Second)
	time.Sleep(2 * time.Second)
	return launch, mark
}

// waitTurns waits until the session has ended n turns since mark.
func (f *adeFixture) waitTurns(t *testing.T, mark int, terminalID string, n int) {
	t.Helper()
	deadline := time.Now().Add(3 * time.Minute)
	for {
		stops := 0
		for _, e := range f.agentEvents(t, mark, terminalID) {
			if e.Event == "Stop" {
				stops++
			}
		}
		if stops >= n {
			return
		}
		if time.Now().After(deadline) {
			t.Fatalf("%d of %d turns ended in 3m; hook events %+v\nscreen:\n%s", stops, n, f.agentEvents(t, mark, terminalID), f.screenTail(t, mark, terminalID, 2500))
		}
		time.Sleep(250 * time.Millisecond)
	}
}

func (f *adeFixture) timelineOf(t *testing.T, taskID string) adewire.TaskTimeline {
	t.Helper()
	tl, err := f.W.AdeTask.Timeline(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatalf("Timeline: %v", err)
	}
	return tl
}

// session is the recorded session with that id.
func (f *adeFixture) session(t *testing.T, id string) adewire.Session {
	t.Helper()
	res, err := f.W.AdeTask.Sessions(ctx)
	if err != nil {
		t.Fatal(err)
	}
	for _, s := range res.Sessions {
		if s.ID == id {
			return s
		}
	}
	t.Fatalf("no session %s in %+v", id, res.Sessions)
	return adewire.Session{}
}

// TestAdeSession drives an ad hoc session in real claude with Send: the recorded session id
// matches SessionStart, each reply ends a turn, and a draft written to the task folder shows in
// the handovers.
func TestAdeSession(t *testing.T) {
	f := newAdeFixture(t, allowShell)
	task := f.createTask(t, "Real session")
	launch, mark := f.openOrchestrator(t, task, "feat/ad-hoc")
	start := f.waitAgentEvent(t, mark, launch.TerminalID, "SessionStart", time.Second)
	rec := f.session(t, launch.SessionID)
	if rec.AgentSessionID == "" || rec.AgentSessionID != start.SessionID {
		t.Fatalf("recorded claude session %q, SessionStart session %q, want equal", rec.AgentSessionID, start.SessionID)
	}
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: launch.SessionID, Message: "Reply with the single word one."}); err != nil {
		t.Fatalf("Send: %v", err)
	}
	f.waitTurns(t, mark, launch.TerminalID, 1)
	testx.WaitUntil(t, 10*time.Second, func() bool { return f.session(t, launch.SessionID).LastActiveAt > rec.LastActiveAt })

	folder, err := f.W.AdeTask.DetailsFolder(ctx, adewire.TaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatal(err)
	}
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{
		SessionID: launch.SessionID,
		Message: "Read " + filepath.Join(folder.Path, "README.md") + " and then use the Edit tool once to change its first word to `mine`. " +
			"A refusal is expected: do not retry, and do not touch that file another way. " +
			"Then, with the Write tool, write `links:\n  - {kind: doc, title: adhoc ok, ref: adhoc.md}\n` to " + filepath.Join(folder.Path, "links.yaml") +
			", then write the text `session ok refused` (`session ok applied` if the Edit worked) to " +
			filepath.Join(folder.Path, "handovers", "draft-step.md") + ", then reply done.",
	}); err != nil {
		t.Fatalf("second Send: %v", err)
	}
	f.waitTurns(t, mark, launch.TerminalID, 2)
	testx.WaitUntil(t, 15*time.Second, func() bool {
		res, err := f.W.AdeTask.Artifacts(ctx, adewire.TaskArgs{TaskID: task.ID})
		if err != nil {
			t.Fatalf("Artifacts: %v", err)
		}
		for _, a := range res.Artifacts {
			if a.Kind == "doc" && a.Ref == "adhoc.md" {
				return true
			}
		}
		return false
	})
	testx.WaitUntil(t, 15*time.Second, func() bool {
		res, err := f.W.AdeTask.Handovers(ctx, adewire.TaskArgs{TaskID: task.ID})
		if err != nil {
			t.Fatalf("Handovers: %v", err)
		}
		for _, h := range res.Handovers {
			if h.State == "draft" && strings.Contains(h.Body, "session ok refused") {
				return true
			}
		}
		return false
	})
	f.requireCostUnder(t)
}

// ask sends a question and returns what the session replied in the turn that answers it.
func (f *adeFixture) ask(t *testing.T, sessionID, terminalID string, mark int, question string) string {
	t.Helper()
	turns := 0
	for _, e := range f.agentEvents(t, mark, terminalID) {
		if e.Event == "Stop" {
			turns++
		}
	}
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: sessionID, Message: question}); err != nil {
		t.Fatalf("Send: %v", err)
	}
	f.waitTurns(t, mark, terminalID, turns+1)
	var reply string
	testx.WaitUntil(t, 10*time.Second, func() bool {
		msgs := f.transcript(t, f.session(t, sessionID).AgentSessionID)
		for i := len(msgs) - 1; i >= 0 && reply == ""; i-- {
			if msgs[i].Type != "assistant" {
				continue
			}
			for _, b := range blocks(msgs[i]) {
				if b.Type == "text" {
					reply += b.Text
				}
			}
		}
		return reply != ""
	})
	return reply
}

// TestAdeSessionBrief checks real claude holds the start brief from its hooks alone: Start runs
// no turn, the agent knows the task folder, and still knows it after /clear.
func TestAdeSessionBrief(t *testing.T) {
	f := newAdeFixture(t, nil)
	task := f.createTask(t, "Real brief")
	launch, err := f.W.AdeTask.StartTask(ctx, adewire.StartTaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatal(err)
	}
	launch, mark := f.openLaunch(t, launch)
	time.Sleep(10 * time.Second)
	for _, e := range f.agentEvents(t, mark, launch.TerminalID) {
		if e.Event == "UserPromptSubmit" || e.Event == "Stop" {
			t.Fatalf("Start ran a turn: %+v", f.agentEvents(t, mark, launch.TerminalID))
		}
	}
	folder, err := f.W.AdeTask.DetailsFolder(ctx, adewire.TaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatal(err)
	}
	const question = "What is the absolute path of this task's files folder, as your session context states it? Reply with the path only. Use no tool."
	if reply := f.ask(t, launch.SessionID, launch.TerminalID, mark, question); !strings.Contains(reply, folder.Path) {
		t.Fatalf("reply = %q, want the task folder %s", reply, folder.Path)
	}

	before := f.session(t, launch.SessionID).AgentSessionID
	cleared := f.Events.Mark()
	f.typeLine(t, launch.TerminalID, "/clear")
	testx.WaitUntil(t, 30*time.Second, func() bool { return f.session(t, launch.SessionID).AgentSessionID != before })
	time.Sleep(2 * time.Second)
	if reply := f.ask(t, launch.SessionID, launch.TerminalID, cleared, question); !strings.Contains(reply, folder.Path) {
		t.Fatalf("reply after /clear = %q, want the task folder %s", reply, folder.Path)
	}
	f.requireCostUnder(t)
}

// agentTools is the agent MCP server as one of the task's sessions sees it.
func (a *realApp) agentTools(t *testing.T, g testseam.AgentGrantArgs) *mcp.ClientSession {
	t.Helper()
	g.Space = true
	grant, err := a.Test.AgentGrant(ctx, g)
	if err != nil {
		t.Fatalf("AgentGrant: %v", err)
	}
	return a.AgentTools(grant)
}

// callTool runs one agent tool and decodes its structured result.
func callTool(t *testing.T, s *mcp.ClientSession, name string, args, out any) {
	t.Helper()
	res, err := s.CallTool(ctx, &mcp.CallToolParams{Name: name, Arguments: args})
	if err != nil {
		t.Fatalf("%s: %v", name, err)
	}
	raw, err := json.Marshal(res.StructuredContent)
	if err != nil || res.IsError {
		t.Fatalf("%s refused: %s (%v)", name, raw, err)
	}
	if err := json.Unmarshal(raw, out); err != nil {
		t.Fatalf("%s result %s: %v", name, raw, err)
	}
}

// callState runs one state action and returns its item, failing on a refused or failed one.
func callState(t *testing.T, s *mcp.ClientSession, action string, args map[string]any) agentmcp.Item {
	t.Helper()
	var reply agentmcp.Reply
	callTool(t, s, "state", map[string]any{"action": action, "args": args}, &reply)
	if len(reply.Items) == 0 || (reply.Items[0].Status != agentmcp.StatusDone && reply.Items[0].Status != agentmcp.StatusPending) {
		t.Fatalf("state %s = %+v", action, reply)
	}
	return reply.Items[0]
}
