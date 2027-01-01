package adeflow_test

import (
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/harness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scriptruns"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/sessionrestore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Contract session-restore: tests/ui/session-restore.spec.ts reads these.

var restoreMask = flowtest.Mask("hash", "token", "endedAt", "terminalId", "command", "engineId", "context")

type restoreFix struct {
	app    *wireapp.App
	repoID string
	script scripts.CustomScript
	busy   adewire.Launch
	task   string
	idle   adewire.Launch
}

// newRestoreFix opens a busy and an idle TUI session and a terminal script; later fake claude calls
// are restored agents.
func newRestoreFix(t *testing.T, opts ...wireapp.Opt) *restoreFix {
	t.Helper()
	app := wireapp.New(t, append([]wireapp.Opt{wireapp.WithTrackerGrace(time.Second)}, opts...)...)
	claude(app, map[string][]fakeagent.Action{"*": {{Name: "sleep"}, {Name: "sleep"}, {Name: "sleep"}, {Name: "sleep"}}})
	repo, _ := app.CloneWithMain(filepath.Join(app.Work, "api"))
	rec := app.ImportRepo(t, repo.Dir)
	app.SeedWindows(sessionWindow)
	f := &restoreFix{app: app, repoID: rec.ID}

	f.busy, f.task = f.adHoc(t, "Busy work", "feat/api-busy")
	f.idle, _ = f.adHoc(t, "Idle work", "feat/api-idle")
	agentEvent(t, app, testseam.AgentEventArgs{TerminalID: f.busy.TerminalID, Event: harness.EventPrompt})
	agentEvent(t, app, testseam.AgentEventArgs{TerminalID: f.idle.TerminalID, Event: harness.EventPrompt})
	agentEvent(t, app, testseam.AgentEventArgs{TerminalID: f.idle.TerminalID, Event: harness.EventTurnEnd})

	script, err := app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{Name: "plain", Command: "sleep 60", Color: "blue"}})
	if err != nil {
		t.Fatal(err)
	}
	f.script = script
	if _, err := app.W.Terminal.Open(terminal.OpenArgs{
		TerminalID: "t-plain", WindowKey: sessionWindow, Cols: 80, Rows: 24, LaunchKind: terminal.LaunchKindScript, ScriptID: f.script.ID,
	}); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		runs, _ := app.W.ScriptRuns.List(scriptruns.ListArgs{})
		return slices.ContainsFunc(runs, func(r scriptruns.Run) bool { return r.TerminalID == "t-plain" && r.State == "running" })
	})
	return f
}

// adHoc opens an ad hoc TUI session on a new task's branch, waiting until it runs.
func (f *restoreFix) adHoc(t *testing.T, title, branch string) (adewire.Launch, string) {
	t.Helper()
	task := createTask(t, f.app, title, f.repoID)
	row := branchOf(t, board(t, f.app), task.ID, f.repoID)
	br, err := f.app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: row.ID, Name: branch})
	if err != nil {
		t.Fatal(err)
	}
	l, err := f.app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, f.app, l)
	waitSession(t, f.app, l.SessionID, "running")
	return l, task.ID
}

func (f *restoreFix) state(t *testing.T) sessionrestore.State {
	t.Helper()
	st, err := f.app.W.SessionRestore.State(ctx)
	if err != nil {
		t.Fatalf("State: %v", err)
	}
	return st
}

// agentOf finds a session row's offered agent.
func agentOf(t *testing.T, st sessionrestore.State, sessionID string) ade.AgentItem {
	t.Helper()
	for _, a := range st.Agents {
		if a.SessionID == sessionID {
			return a
		}
	}
	t.Fatalf("no agent for session %q in %+v", sessionID, st.Agents)
	return ade.AgentItem{}
}

func (f *restoreFix) restart() {
	f.app.Restart()
}

// continueLineArgs counts the fake claude calls whose argv carries the continue line.
func continueLineArgs(t *testing.T, app *wireapp.App) int {
	t.Helper()
	files, _ := filepath.Glob(filepath.Join(app.FakeDir, "*.args"))
	n := 0
	for _, p := range files {
		raw, err := os.ReadFile(p)
		if err == nil && strings.Contains(string(raw), "Kira restarted: continue where you left off.") {
			n++
		}
	}
	return n
}

func TestSessionRestoreAfterQuit(t *testing.T) {
	f := newRestoreFix(t)
	f.restart()

	st := f.state(t)
	if !st.Open || len(st.Scripts) != 1 || st.Docker.State != "none" || len(st.Agents) != 2 {
		t.Fatalf("State = %+v, want open with 1 script, no Docker and 2 agents", st)
	}
	busy, idle := agentOf(t, st, f.busy.SessionID), agentOf(t, st, f.idle.SessionID)
	if !busy.ContinueDefault || idle.ContinueDefault || !busy.Working || idle.Working {
		t.Fatalf("continue defaults: busy %+v idle %+v, want true, false", busy, idle)
	}
	if busy.Mode != ade.AgentModeTUI || busy.State != ade.AgentReady || busy.Continue != ade.AgentContinueOptional {
		t.Fatalf("agents = %+v", st.Agents)
	}
	f.app.Contract(t, "session-restore", "SessionRestoreService.State#afterQuit", st, restoreMask)

	args := sessionrestore.Args{
		Scripts: []scriptruns.RestoreChoice{{RunID: st.Scripts[0].RunID, Hash: st.Scripts[0].Hash}},
		Agents:  []ade.AgentChoice{{ID: busy.ID, Continue: true}, {ID: idle.ID}},
	}
	f.app.Contract(t, "session-restore", "args:SessionRestoreService.Restore#mixed", args, restoreMask)
	res, err := f.app.W.SessionRestore.Restore(ctx, args)
	if err != nil {
		t.Fatalf("Restore: %v", err)
	}
	f.app.Contract(t, "session-restore", "SessionRestoreService.Restore#mixed", res, restoreMask)
	if len(res.Scripts) != 1 || res.Scripts[0].Started == nil || res.Scripts[0].Started.Terminal == nil {
		t.Fatalf("script outcome = %+v, want a terminal launch", res.Scripts)
	}
	if len(res.Agents) != 2 {
		t.Fatalf("agent outcomes = %+v", res.Agents)
	}
	for _, a := range res.Agents {
		if a.Error != "" || a.Launch == nil {
			t.Fatalf("agent outcome %+v, want a TUI launch", a)
		}
		openLaunch(t, f.app, *a.Launch)
	}
	testx.WaitUntil(t, waitFor, func() bool { return continueLineArgs(t, f.app) == 1 })
	time.Sleep(500 * time.Millisecond)
	if n := continueLineArgs(t, f.app); n != 1 {
		t.Fatalf("%d sessions got the continue line, want only the busy one", n)
	}
	if left := f.state(t); len(left.Agents) != 0 {
		t.Fatalf("agents left in the offer = %+v, want none", left.Agents)
	}
}

func TestSessionRestoreAfterCrash(t *testing.T) {
	f := newRestoreFix(t)
	snap := f.app.Snapshot()
	f.app.CrashTo(snap)

	st := f.state(t)
	if len(st.Agents) != 2 {
		t.Fatalf("State = %+v, want 2 agents", st)
	}
	busy, idle := agentOf(t, st, f.busy.SessionID), agentOf(t, st, f.idle.SessionID)
	if busy.ContinueDefault || idle.ContinueDefault || busy.Working {
		t.Fatalf("after a crash: busy %+v idle %+v, want Continue off for both", busy, idle)
	}
	f.app.Contract(t, "session-restore", "SessionRestoreService.State#afterCrash", st, restoreMask)
}

func TestSessionRestorePartial(t *testing.T) {
	f := newRestoreFix(t)
	f.restart()
	st := f.state(t)
	if err := f.app.W.CustomScripts.Delete(scripts.DeleteArgs{ID: f.script.ID}); err != nil {
		t.Fatal(err)
	}
	busy := agentOf(t, st, f.busy.SessionID)
	args := sessionrestore.Args{
		Scripts: []scriptruns.RestoreChoice{{RunID: st.Scripts[0].RunID, Hash: st.Scripts[0].Hash}},
		Agents:  []ade.AgentChoice{{ID: busy.ID}, {ID: "session:missing"}},
	}
	res, err := f.app.W.SessionRestore.Restore(ctx, args)
	if err != nil {
		t.Fatalf("Restore: %v", err)
	}
	f.app.Contract(t, "session-restore", "SessionRestoreService.Restore#partial", res, restoreMask)
	if len(res.Scripts) != 1 || res.Scripts[0].Started != nil || res.Scripts[0].Error == "" {
		t.Fatalf("script outcome = %+v, want its own error", res.Scripts)
	}
	if len(res.Agents) != 2 || res.Agents[0].Launch == nil || res.Agents[0].Error != "" || res.Agents[1].Error == "" {
		t.Fatalf("agent outcomes = %+v, want the busy session restored and the unknown id refused", res.Agents)
	}
}

func TestSessionRestoreClaimAndClose(t *testing.T) {
	f := newRestoreFix(t, wireapp.WithSessionRestoreWindow(4*time.Second))
	f.restart()
	if !f.state(t).Open {
		t.Fatal("State.open = false right after start")
	}
	first, err := f.app.W.SessionRestore.Claim(ctx)
	second, err2 := f.app.W.SessionRestore.Claim(ctx)
	if err != nil || err2 != nil || !first || second {
		t.Fatalf("Claim = %v, %v (errors %v, %v), want true then false", first, second, err, err2)
	}
	if f.state(t).Open {
		t.Fatal("State.open stays true after a claim")
	}
	if err := f.app.W.SessionRestore.Close(ctx); err != nil {
		t.Fatal(err)
	}
	st := f.state(t)
	if len(st.Agents) != 0 || len(st.Scripts) != 1 {
		t.Fatalf("after Close: %d agents, %d scripts, want the agent offer gone and the script offer kept", len(st.Agents), len(st.Scripts))
	}
	runs, err := f.app.W.ScriptRuns.RestoreState()
	if err != nil || len(runs.Items) != 1 {
		t.Fatalf("ScriptRuns.RestoreState = %+v, %v, want the banner's offer intact", runs, err)
	}

	// A start older than the window offers nothing, even unclaimed.
	f.app.Restart()
	time.Sleep(4200 * time.Millisecond)
	if open := f.state(t).Open; open {
		t.Fatal("State.open = true after the offer window")
	}
	if ok, _ := f.app.W.SessionRestore.Claim(ctx); ok {
		t.Fatal("Claim after the offer window = true")
	}
}

func TestSessionRestoreServicesGate(t *testing.T) {
	f := newRestoreFix(t)
	setRepoFile(t, f.app, f.repoID, func(rf *repoFile) {
		rf.Services = []scriptRef{{Script: "plain"}}
	})
	f.restart()
	taskID := f.task
	services, err := f.app.W.AdeTask.RequiredServices(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil || len(services.Items) != 1 || services.Items[0].State != adewire.ServiceStopped {
		t.Fatalf("RequiredServices before = %+v, %v, want the script stopped", services, err)
	}
	st := f.state(t)
	res, err := f.app.W.SessionRestore.Restore(ctx, sessionrestore.Args{
		Scripts: []scriptruns.RestoreChoice{{RunID: st.Scripts[0].RunID, Hash: st.Scripts[0].Hash}},
	})
	if err != nil || len(res.Scripts) != 1 || res.Scripts[0].Started == nil || res.Scripts[0].Started.Terminal == nil {
		t.Fatalf("Restore = %+v, %v", res, err)
	}
	if _, err := f.app.W.Terminal.Open(terminal.OpenArgs{
		TerminalID: "t-plain2", WindowKey: sessionWindow, Cols: 80, Rows: 24, LaunchKind: terminal.LaunchKindScript,
		ScriptID: f.script.ID, ScriptLaunchToken: res.Scripts[0].Started.Terminal.Token,
	}); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		got, err := f.app.W.AdeTask.RequiredServices(ctx, adewire.TaskArgs{TaskID: taskID})
		return err == nil && len(got.Items) == 1 && got.Items[0].State == adewire.ServiceRunning
	})
}

func TestSessionRestoreUserStopNotOffered(t *testing.T) {
	f := newRestoreFix(t)
	// The user closes the idle session before quitting.
	if err := f.app.W.AdeTask.CloseSession(ctx, adewire.CloseSessionArgs{SessionID: f.idle.SessionID}); err != nil {
		t.Fatal(err)
	}
	waitSession(t, f.app, f.idle.SessionID, "stopped")

	f.restart()
	st := f.state(t)
	if len(st.Agents) != 1 || st.Agents[0].SessionID != f.busy.SessionID {
		t.Fatalf("agents = %+v, want only the busy session still open at quit", st.Agents)
	}
}
