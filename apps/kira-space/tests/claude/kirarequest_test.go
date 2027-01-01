package claude

import (
	"encoding/base64"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"os/exec"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"syscall"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// opened collects the terminals the window seam opens for backend-started launches (agent.spawn,
// an orchestrator restart), as a window would.
type opened struct {
	mu  sync.Mutex
	ids []string
}

func (o *opened) get(i int) string {
	o.mu.Lock()
	defer o.mu.Unlock()
	if i < len(o.ids) {
		return o.ids[i]
	}
	return ""
}

func (o *opened) all() []string {
	o.mu.Lock()
	defer o.mu.Unlock()
	return slices.Clone(o.ids)
}

func (f *adeFixture) installOpener(t *testing.T, cwd string) *opened {
	t.Helper()
	o := &opened{}
	mark := f.Events.Mark()
	stop, done := make(chan struct{}), make(chan struct{})
	t.Cleanup(func() { close(stop); <-done })
	go func() {
		defer close(done)
		for seen := 0; ; {
			select {
			case <-stop:
				return
			case <-time.After(20 * time.Millisecond):
			}
			asked := f.Events.Since(mark, bridge.ChannelMobileOpenLaunch)
			for ; seen < len(asked); seen++ {
				var ev bridge.WindowOpenLaunchEvent
				asked[seen].Decode(t, &ev)
				f.openAsked(t, o, ev.Launch)
			}
		}
	}()
	return o
}

// openAsked opens one launch's terminal and answers the backend, which waits for the answer.
func (f *adeFixture) openAsked(t *testing.T, o *opened, l adewire.Launch) {
	t.Helper()
	f.seedClaudeJSON(t, f.repo.Dir, l.Cwd)
	_, err := f.W.Terminal.Open(terminal.OpenArgs{
		TerminalID: l.TerminalID, WindowKey: window, Cwd: l.Cwd, Cols: 120, Rows: 40,
		Command: l.Command, LaunchKind: terminal.LaunchKindAgent,
	})
	failure := ""
	if err != nil {
		failure = err.Error()
	} else {
		t.Cleanup(func() { _ = f.W.Terminal.Close(terminal.CloseArgs{TerminalID: l.TerminalID}) })
		o.mu.Lock()
		o.ids = append(o.ids, l.TerminalID)
		o.mu.Unlock()
	}
	if err := f.W.Mobile.LaunchOpened(bridge.MobileLaunchOpenedArgs{TerminalID: l.TerminalID, Error: failure}); err != nil {
		t.Errorf("LaunchOpened: %v", err)
	}
}

// approvePrompts presses Enter on every permission dialog the session raises (a Notification
// event), as the user would. The result reads how many it pressed.
func (f *adeFixture) approvePrompts(t *testing.T, mark int, terminalID string) (pressed func() int) {
	t.Helper()
	var count atomic.Int32
	stop := make(chan struct{})
	t.Cleanup(func() { close(stop) })
	go func() {
		seen := 0
		for {
			select {
			case <-stop:
				return
			case <-time.After(time.Second):
			}
			var notes []trialDialog
			lastTool := ""
			for _, e := range f.agentEvents(t, mark, terminalID) {
				switch e.Event {
				case "PreToolUse":
					lastTool = e.ToolName
				case "Notification":
					notes = append(notes, trialDialog{Type: e.NotificationType, Message: e.Message, Tool: lastTool})
				}
			}
			n := len(notes)
			for ; seen < n; seen++ {
				f.dialogMu.Lock()
				f.dialogs = append(f.dialogs, notes[seen])
				f.dialogMu.Unlock()
				time.Sleep(500 * time.Millisecond)
				_ = f.W.Terminal.Write(terminal.WriteArgs{TerminalID: terminalID, Data: base64.StdEncoding.EncodeToString([]byte("\r"))})
				count.Add(1)
			}
		}
	}()
	return func() int { return int(count.Load()) }
}

// TestAdeAgentSpawn has the orchestrator start a named agent on the test model with an effort;
// Kira opens it and logs the spawn, and the orchestrator reads its last message with agent.read.
func TestAdeAgentSpawn(t *testing.T) {
	f := newAdeFixture(t, nil)
	task := f.createTask(t, "Real spawn")
	launch, mark := f.openOrchestrator(t, task, "feat/real-spawn")
	o := f.installOpener(t, launch.Cwd)
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: launch.SessionID, Message: "Call the state tool once: action agent.spawn, " +
		"args {name: helper, prompt: \"Call the state tool once: action note.add, args {text: Ponging followed by the absolute path of the task files folder your session context states}. Then reply with the single word pong.\", model: " + claudeModel + ", effort: low}. Then reply done."}); err != nil {
		t.Fatalf("Send: %v", err)
	}
	f.waitTurns(t, mark, launch.TerminalID, 1)
	var spawn *adewire.Spawned
	for _, e := range f.timelineOf(t, task.ID).Events {
		if e.Kind == adewire.EventSpawn {
			spawn = e.Spawn
		}
	}
	if spawn == nil || spawn.Name != "helper" || spawn.Model != claudeModel || spawn.Effort != "low" {
		t.Fatalf("spawn event = %+v, want helper on %s at low effort", spawn, claudeModel)
	}
	term := o.get(0)
	if term == "" {
		t.Fatal("the window opened no agent for the spawn")
	}
	f.waitTurns(t, 0, term, 1)
	res, err := f.W.AdeTask.Sessions(ctx)
	if err != nil {
		t.Fatalf("Sessions: %v", err)
	}
	row := slices.IndexFunc(res.Sessions, func(s adewire.Session) bool { return s.TerminalID == term })
	if row < 0 {
		t.Fatalf("sessions %+v: no row of terminal %s", res.Sessions, term)
	}
	hs, err := f.W.AdeTask.Handovers(ctx, adewire.TaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatalf("Handovers: %v", err)
	}
	// The helper's prompt never held the path: it comes from the start brief.
	folder, err := f.W.AdeTask.DetailsFolder(ctx, adewire.TaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatal(err)
	}
	if !slices.ContainsFunc(hs.Handovers, func(h adewire.Handover) bool {
		return h.SessionID == res.Sessions[row].ID && strings.Contains(h.Body, "Ponging") && strings.Contains(h.Body, folder.Path)
	}) {
		t.Errorf("handovers %+v lack the helper's note", hs.Handovers)
	}

	read := f.Events.Mark()
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: launch.SessionID, Message: "Call the state tool once: action agent.read, " +
		"args {name: helper}. Then reply with exactly the last message it reports, nothing else."}); err != nil {
		t.Fatalf("Send: %v", err)
	}
	f.waitTurns(t, read, launch.TerminalID, 1)
	testx.WaitUntil(t, 15*time.Second, func() bool {
		return strings.Contains(strings.ToLower(f.session(t, launch.SessionID).LastMessage), "pong")
	})
	f.requireCostUnder(t)
}

// TestAdeKiraRequest asks the orchestrator, as the UI does, to rebase a branch that fell behind;
// the request reaches it at its turn end and it does the rebase itself.
func TestAdeKiraRequest(t *testing.T) {
	f := newAdeFixture(t, nil)
	task := f.createTask(t, "Real request")
	launch, mark := f.openOrchestrator(t, task, "feat/real-request")
	f.approvePrompts(t, mark, launch.TerminalID)
	f.repo.Checkout("main")
	f.repo.Commit("main moves", map[string]string{"moved.txt": "moved\n"})
	f.repo.Git("push", "-q", "origin", "main")
	var br adewire.Branch
	testx.WaitUntil(t, 60*time.Second, func() bool {
		b, err := f.W.AdeTask.Board(ctx)
		if err != nil {
			return false
		}
		for _, x := range b.Branches {
			if x.TaskID == task.ID && x.Behind == 1 {
				br = x
			}
		}
		return br.ID != ""
	})
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: launch.SessionID, Message: "Reply with the single word ready. " +
		"When a message from Kira asks you to rebase a branch, skip the fetch step (origin/main is current) and run `git rebase origin/main` in that worktree with Bash, then reply done."}); err != nil {
		t.Fatalf("Send: %v", err)
	}
	f.waitTurns(t, mark, launch.TerminalID, 1)
	if _, err := f.W.AdeTask.AskOrchestrator(ctx, adewire.AskArgs{BranchID: br.ID, Request: adewire.RequestRebase}); err != nil {
		t.Fatalf("AskOrchestrator: %v", err)
	}
	testx.WaitUntil(t, 3*time.Minute, func() bool {
		return exec.Command("git", "-C", launch.Cwd, "merge-base", "--is-ancestor", "origin/main", "HEAD").Run() == nil
	})
	testx.WaitUntil(t, 30*time.Second, func() bool {
		for _, e := range f.timelineOf(t, task.ID).Events {
			if e.Kind == adewire.EventMessage && e.Request == adewire.RequestRebase && e.DeliveredAt > 0 {
				return true
			}
		}
		return false
	})
	f.requireCostUnder(t)
}

// TestAdeOrchestratorRestart kills the orchestrator's CLI; Kira logs the restart and relaunches it
// with a brief, which the new session answers.
func TestAdeOrchestratorRestart(t *testing.T) {
	f := newAdeFixture(t, nil)
	task := f.createTask(t, "Real restart")
	launch, _ := f.openOrchestrator(t, task, "feat/real-restart")
	o := f.installOpener(t, launch.Cwd)
	m := regexp.MustCompile(`--session-id '([^']+)'`).FindStringSubmatch(launch.Command)
	if m == nil {
		t.Fatalf("launch command has no --session-id: %q", launch.Command)
	}
	out, err := exec.Command("pgrep", "-f", m[1]).Output()
	if err != nil {
		t.Fatalf("no CLI process for %s: %v", m[1], err)
	}
	for _, field := range strings.Fields(string(out)) {
		if pid, err := strconv.Atoi(field); err == nil {
			_ = syscall.Kill(pid, syscall.SIGKILL)
		}
	}
	testx.WaitUntil(t, 3*time.Minute, func() bool {
		for _, e := range f.timelineOf(t, task.ID).Events {
			if e.Kind == adewire.EventRestart && e.Attempt == 1 {
				return o.get(0) != ""
			}
		}
		return false
	})
	// The restart brief is the new session's first prompt.
	f.waitAgentEvent(t, 0, o.get(0), "SessionStart", 90*time.Second)
	f.waitAgentEvent(t, 0, o.get(0), "UserPromptSubmit", 90*time.Second)
	f.requireCostUnder(t)
}
