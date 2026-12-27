package adeflow_test

import (
	"context"
	"os"
	"path/filepath"
	"strconv"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeclock"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/terminal"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// kira requests and supervision. Contract ade-kira-requests: tests/ui/ade-v2-kira-requests.spec.ts
// reads these.
const krScenario = "ade-kira-requests"

var krMask = flowharness.Mask("id", "taskId", "branchId", "sessionId", "at", "deliveredAt", "addedAt", "createdAt",
	"updatedAt", "startedAt", "finishedAt", "runId", "codeRepoId", "parentId", "branchIds", "fromTaskId")

// crashAgent is a TUI orchestrator that waits for hold, then exits non-zero.
func crashAgent(hold string) fakeagent.Action {
	one := 1
	return fakeagent.Action{WaitFile: hold, Exit: &one}
}

// supFixture is a task with an orchestrator TUI launched by StartAdHoc; restarts open in a window
// the test stands in for.
type supFixture struct {
	*tlFixture
	repoID string
	branch adewire.Branch
	mu     sync.Mutex
	opened []string
}

func newSupFixture(t *testing.T, actions []fakeagent.Action, opts ...flowharness.Opt) *supFixture {
	t.Helper()
	app := flowharness.New(t, append([]flowharness.Opt{flowharness.WithTrackerGrace(300 * time.Millisecond)}, opts...)...)
	claude(app, map[string][]fakeagent.Action{"*": actions})
	f := &supFixture{tlFixture: &tlFixture{app: app}}
	repo, _ := cloneWithMain(f.app, filepath.Join(f.app.Work, "api"))
	rec := importRepo(t, f.app, repo.Dir)
	f.repoID = rec.ID
	task := createTask(t, f.app, "Supervised", rec.ID)
	f.task = task
	f.orch = agentmcp.SpaceCall{TaskID: task.ID, Role: agentmcp.RoleOrchestrator}
	row := branchOf(t, board(t, f.app), task.ID, rec.ID)
	br, err := f.app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: row.ID, Name: "feat/api-sup"})
	if err != nil {
		t.Fatal(err)
	}
	f.branch = br
	f.app.W.AdeBoard.SetLaunchOpener(func(_ context.Context, l adewire.Launch, _, _ string) error {
		f.app.OpenAgent(t, terminal.OpenArgs{
			TerminalID: l.TerminalID, Cwd: l.Cwd, Cols: 100, Rows: 30, WindowKey: sessionWindow,
			Command: l.Command, LaunchKind: terminal.LaunchKindAgent,
		})
		f.mu.Lock()
		f.opened = append(f.opened, l.TerminalID)
		f.mu.Unlock()
		return nil
	})
	return f
}

func (f *supFixture) start(t *testing.T) adewire.Launch {
	t.Helper()
	l, err := f.app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: f.branch.ID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, f.app, l)
	waitSession(t, f.app, l.SessionID, "running")
	return l
}

func (f *supFixture) restarts(t *testing.T) []adewire.TimelineEvent {
	var out []adewire.TimelineEvent
	for _, e := range f.timeline(t).Events {
		if e.Kind == adewire.EventRestart {
			out = append(out, e)
		}
	}
	return out
}

func (f *supFixture) openedCount() int {
	f.mu.Lock()
	defer f.mu.Unlock()
	return len(f.opened)
}

// Four crashes in a row: three restarts, each logged, then the task needs the user.
func TestOrchestratorRestartsThenGivesUp(t *testing.T) {
	hold := filepath.Join(t.TempDir(), "hold")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	f := newSupFixture(t, []fakeagent.Action{crashAgent(hold), crashAgent(hold), crashAgent(hold), crashAgent(hold)})
	f.start(t)
	if err := os.WriteFile(hold, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, 60*time.Second, func() bool { return taskByID(t, f.app, f.task.ID).NeedsYou })
	evs := f.restarts(t)
	if len(evs) != 3 || evs[0].Attempt != 1 || evs[2].Attempt != 3 {
		t.Fatalf("restart events = %+v, want attempts 1..3", evs)
	}
	if n := f.openedCount(); n != 3 {
		t.Fatalf("window opened %d restarts, want 3", n)
	}
	var last adewire.TimelineEvent
	for _, e := range f.timeline(t).Events {
		if e.Kind == adewire.EventMessage {
			last = e
		}
	}
	if last.To != "user" || last.Actor.Role != "kira" {
		t.Fatalf("last message = %+v, want Kira to the user", last)
	}
	f.app.Contract(t, krScenario, "Timeline#restarts", f.timeline(t), krMask)
	f.app.Contract(t, krScenario, "Board#gaveUp", taskByID(t, f.app, f.task.ID), krMask)
}

// Crashes spaced past the restart window never trip the 3-in-a-window cap, so the since-start cap
// of 6 ends them.
func TestOrchestratorRestartCapSinceStart(t *testing.T) {
	const maxRestarts = 6
	const crashes = maxRestarts + 1
	dir := t.TempDir()
	holds := make([]string, crashes)
	actions := make([]fakeagent.Action, crashes)
	for i := range holds {
		holds[i] = filepath.Join(dir, "hold"+strconv.Itoa(i))
		actions[i] = crashAgent(holds[i])
	}
	clk := fakeclock.New(time.Now())
	f := newSupFixture(t, actions, flowharness.WithTaskClock(clk.Now))
	f.start(t)
	for i, hold := range holds {
		clk.Advance(31 * time.Minute)
		if err := os.WriteFile(hold, nil, 0o644); err != nil {
			t.Fatal(err)
		}
		if i < crashes-1 {
			testx.WaitUntil(t, 60*time.Second, func() bool { return len(f.restarts(t)) == i+1 && f.openedCount() == i+1 })
		}
	}
	testx.WaitUntil(t, 60*time.Second, func() bool { return taskByID(t, f.app, f.task.ID).NeedsYou })
	evs := f.restarts(t)
	if len(evs) != maxRestarts {
		t.Fatalf("restart events = %d, want %d", len(evs), maxRestarts)
	}
	for i, e := range evs {
		if e.Attempt != 1 {
			t.Fatalf("restart %d attempt = %d, want 1", i, e.Attempt)
		}
	}
	if n := f.openedCount(); n != maxRestarts {
		t.Fatalf("window opened %d restarts, want %d", n, maxRestarts)
	}
	var last adewire.TimelineEvent
	for _, e := range f.timeline(t).Events {
		if e.Kind == adewire.EventMessage {
			last = e
		}
	}
	if last.To != "user" || last.Actor.Role != "kira" {
		t.Fatalf("last message = %+v, want Kira to the user", last)
	}
}

// Take over after the give-up starts a fresh restart budget: the next crash restarts again.
func TestOrchestratorTakeOverResetsRestartBudget(t *testing.T) {
	hold := filepath.Join(t.TempDir(), "hold")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	f := newSupFixture(t, []fakeagent.Action{crashAgent(hold), crashAgent(hold), crashAgent(hold), crashAgent(hold), crashAgent(hold), crashAgent(hold)})
	first := f.start(t)
	if err := os.WriteFile(hold, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, 60*time.Second, func() bool { return taskByID(t, f.app, f.task.ID).NeedsYou })
	back, err := f.app.W.AdeTask.TakeOver(ctx, adewire.TakeOverArgs{SessionID: first.SessionID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, f.app, back)
	// Every agent crashes, so the fresh budget runs out too; returning earlier would tear the app
	// down under a restart still opening.
	testx.WaitUntil(t, 60*time.Second, func() bool {
		gaveUp := 0
		for _, e := range f.timeline(t).Events {
			if e.Kind == adewire.EventMessage && e.To == "user" {
				gaveUp++
			}
		}
		return gaveUp == 2 && f.openedCount() == 6
	})
	if evs := f.restarts(t); evs[3].Attempt != 1 {
		t.Fatalf("restart after Take over = %+v, want attempt 1", evs[3])
	}
}

// A clean turn end after a restart keeps the count: the next crash is attempt 2, not a fresh 1.
func TestOrchestratorCleanTurnKeepsRestarts(t *testing.T) {
	dir := t.TempDir()
	hold, hold2 := filepath.Join(dir, "hold"), filepath.Join(dir, "hold2")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644); _ = os.WriteFile(hold2, nil, 0o644) })
	f := newSupFixture(t, []fakeagent.Action{crashAgent(hold), crashAgent(hold2), {WaitFile: filepath.Join(dir, "never")}})
	f.start(t)
	if err := os.WriteFile(hold, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, 30*time.Second, func() bool { return f.openedCount() == 1 })
	f.mu.Lock()
	term := f.opened[0]
	f.mu.Unlock()
	f.app.W.Tracker.HandleEvent(harness.AgentEvent{TerminalID: term, Event: harness.EventPrompt})
	f.app.W.Tracker.HandleEvent(harness.AgentEvent{TerminalID: term, Event: harness.EventTurnEnd})
	time.Sleep(500 * time.Millisecond) // the turn end is delivered off the hook goroutine
	if err := os.WriteFile(hold2, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	// The restart is logged before its window opens: wait for both.
	testx.WaitUntil(t, 30*time.Second, func() bool { return len(f.restarts(t)) == 2 && f.openedCount() == 2 })
	if evs := f.restarts(t); evs[1].Attempt != 2 {
		t.Fatalf("restart after a turn end = %+v, want attempt 2", evs[1])
	}
}

// After a supervised restart the crashed record stays takeable in the list but cannot open beside
// its successor.
func TestOrchestratorTakeOverRefusedBesideRestart(t *testing.T) {
	hold := filepath.Join(t.TempDir(), "hold")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	f := newSupFixture(t, []fakeagent.Action{crashAgent(hold), {WaitFile: filepath.Join(t.TempDir(), "never")}})
	first := f.start(t)
	if err := os.WriteFile(hold, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, 30*time.Second, func() bool { return f.openedCount() == 1 })
	f.mu.Lock()
	term := f.opened[0]
	f.mu.Unlock()
	testx.WaitUntil(t, waitFor, func() bool { return f.app.W.Tracker.PendingTaskOf(term) == "" && len(f.restarts(t)) == 1 })
	if _, err := f.app.W.AdeTask.TakeOver(ctx, adewire.TakeOverArgs{SessionID: first.SessionID}); err == nil {
		t.Fatal("Take over of the crashed orchestrator was accepted beside its restart")
	}
}

// A quit while a restart waits for its window ends the wait and tells the user nothing: the
// orchestrator was not given up on.
func TestQuitEndsPendingRestart(t *testing.T) {
	hold := filepath.Join(t.TempDir(), "hold")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	f := newSupFixture(t, []fakeagent.Action{crashAgent(hold)})
	f.start(t)
	waiting := make(chan struct{})
	ended := make(chan error, 1)
	f.app.W.AdeBoard.SetLaunchOpener(func(ctx context.Context, _ adewire.Launch, _, _ string) error {
		close(waiting)
		select {
		case <-ctx.Done():
			ended <- ctx.Err()
		case <-time.After(waitFor):
			ended <- nil
		}
		return ctx.Err()
	})
	if err := os.WriteFile(hold, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	select {
	case <-waiting:
	case <-time.After(waitFor):
		t.Fatal("no restart reached the window")
	}
	f.app.Quit(t)
	if err := <-ended; err == nil {
		t.Fatal("quit did not end the wait for the window")
	}
	f.app.Restart()
	for _, e := range f.timeline(t).Events {
		if e.Kind == adewire.EventMessage && e.To == "user" {
			t.Fatalf("message after quit = %q, want none", e.Text)
		}
	}
}
