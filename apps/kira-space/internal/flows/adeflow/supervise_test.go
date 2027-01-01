package adeflow_test

import (
	"errors"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/harness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// kira requests and supervision. Contract ade-kira-requests: tests/ui/ade-v2-kira-requests.spec.ts
// reads these.
const krScenario = "ade-kira-requests"

var krMask = flowtest.Mask("id", "taskId", "branchId", "sessionId", "at", "deliveredAt", "sentAt", "addedAt", "createdAt",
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
	answer func(adewire.Launch) error // the window's answer; waitingOpener swaps it
}

func newSupFixture(t *testing.T, actions []fakeagent.Action, opts ...wireapp.Opt) *supFixture {
	t.Helper()
	app := wireapp.New(t, append([]wireapp.Opt{wireapp.WithTrackerGrace(300 * time.Millisecond)}, opts...)...)
	claude(app, map[string][]fakeagent.Action{"*": actions})
	f := &supFixture{tlFixture: &tlFixture{app: app}}
	repo, _ := f.app.CloneWithMain(filepath.Join(f.app.Work, "api"))
	rec := f.app.ImportRepo(t, repo.Dir)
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
	f.answer = func(l adewire.Launch) error {
		f.app.OpenAgent(t, terminal.OpenArgs{
			TerminalID: l.TerminalID, Cwd: l.Cwd, Cols: 100, Rows: 30, WindowKey: sessionWindow,
			Command: l.Command, LaunchKind: terminal.LaunchKindAgent,
		})
		f.mu.Lock()
		f.opened = append(f.opened, l.TerminalID)
		f.mu.Unlock()
		return nil
	}
	answerLaunches(t, f.app, func(l adewire.Launch) error {
		f.mu.Lock()
		answer := f.answer
		f.mu.Unlock()
		return answer(l)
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

// gaveUps are Kira's own messages to the user, one per orchestrator it gave up on.
func (f *supFixture) gaveUps(t *testing.T) []adewire.TimelineEvent {
	var out []adewire.TimelineEvent
	for _, e := range f.timeline(t).Events {
		if e.Kind == adewire.EventMessage && e.To == "user" && e.Actor.Role == "kira" {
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

// Four crashes in a row: three restarts, each logged, then Kira tells the user.
func TestOrchestratorRestartsThenGivesUp(t *testing.T) {
	hold := filepath.Join(t.TempDir(), "hold")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	f := newSupFixture(t, []fakeagent.Action{crashAgent(hold), crashAgent(hold), crashAgent(hold), crashAgent(hold)})
	f.start(t)
	if err := os.WriteFile(hold, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, 60*time.Second, func() bool { return len(f.gaveUps(t)) == 1 })
	evs := f.restarts(t)
	if len(evs) != 3 || evs[0].Attempt != 1 || evs[2].Attempt != 3 {
		t.Fatalf("restart events = %+v, want attempts 1..3", evs)
	}
	if n := f.openedCount(); n != 3 {
		t.Fatalf("window opened %d restarts, want 3", n)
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
	f := newSupFixture(t, actions)
	f.start(t)
	for i, hold := range holds {
		f.app.Clock(testseam.ClockTasks).Advance(31 * time.Minute)
		if err := os.WriteFile(hold, nil, 0o644); err != nil {
			t.Fatal(err)
		}
		if i < crashes-1 {
			testx.WaitUntil(t, 60*time.Second, func() bool { return len(f.restarts(t)) == i+1 && f.openedCount() == i+1 })
		}
	}
	testx.WaitUntil(t, 60*time.Second, func() bool { return len(f.gaveUps(t)) == 1 })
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
	testx.WaitUntil(t, 60*time.Second, func() bool { return len(f.gaveUps(t)) == 1 })
	back, err := f.app.W.AdeTask.TakeOver(ctx, adewire.TakeOverArgs{SessionID: first.SessionID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, f.app, back)
	// Every agent crashes, so the fresh budget runs out too; returning earlier would tear the app
	// down under a restart still opening.
	testx.WaitUntil(t, 60*time.Second, func() bool {
		return len(f.gaveUps(t)) == 2 && f.openedCount() == 6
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
	agentEvent(t, f.app, testseam.AgentEventArgs{TerminalID: term, Event: harness.EventPrompt})
	agentEvent(t, f.app, testseam.AgentEventArgs{TerminalID: term, Event: harness.EventTurnEnd})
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
	testx.WaitUntil(t, waitFor, func() bool { return pendingTask(t, f.app, term) == "" && len(f.restarts(t)) == 1 })
	if _, err := f.app.W.AdeTask.TakeOver(ctx, adewire.TakeOverArgs{SessionID: first.SessionID}); err == nil {
		t.Fatal("Take over of the crashed orchestrator was accepted beside its restart")
	}
}

// pauseQuit starts a quit and holds it after the DB MCP server stopped and before any terminal
// closed or the board was cancelled: teardown releases keep-awake there. resume finishes the quit.
func (f *supFixture) pauseQuit(t *testing.T) (resume func()) {
	t.Helper()
	paused, release, done := make(chan struct{}), make(chan struct{}), make(chan struct{})
	f.app.W.KeepAwake.SetManual(bridge.KeepAwakeSetManualArgs{Enabled: true})
	f.app.KeepAwake.OnRelease = func() {
		close(paused)
		<-release
	}
	go func() {
		defer close(done)
		f.app.Quit(t)
	}()
	receive(t, paused, "quit did not reach keep-awake")
	return func() {
		f.app.KeepAwake.OnRelease = nil
		close(release)
		receive(t, done, "quit did not finish")
	}
}

func receive[T any](t *testing.T, c <-chan T, failure string) T {
	t.Helper()
	select {
	case v := <-c:
		return v
	case <-time.After(waitFor):
		t.Fatal(failure)
		panic("unreachable")
	}
}

// offeredAfterQuit boots the app again and asserts the quit saved no message and the crashed
// orchestrator is offered for restore, alone.
func (f *supFixture) offeredAfterQuit(t *testing.T, sessionID string) {
	t.Helper()
	f.app.Restart()
	for _, e := range f.timeline(t).Events {
		if e.Kind == adewire.EventMessage && e.To == "user" {
			t.Fatalf("message after quit = %q, want none", e.Text)
		}
	}
	st, err := f.app.W.SessionRestore.State(ctx)
	if err != nil {
		t.Fatalf("State: %v", err)
	}
	if !st.Open || len(st.Agents) != 1 || st.Agents[0].SessionID != sessionID || !st.Agents[0].ContinueDefault {
		t.Fatalf("restore offer after quit = %+v, want the crashed orchestrator %s alone, continuing", st, sessionID)
	}
}

// pendingTask is the task a launch's terminal still waits to start on.
func pendingTask(t *testing.T, app *wireapp.App, terminalID string) string {
	t.Helper()
	st, err := app.Test.TrackerState(ctx, testseam.TrackerStateArgs{TerminalID: terminalID})
	if err != nil {
		t.Fatalf("TrackerState: %v", err)
	}
	return st.PendingTaskID
}

// waitingOpener is a window that never acks: it fails the open only with the error the test sends.
func (f *supFixture) waitingOpener(t *testing.T) (waiting chan struct{}, fail chan error) {
	waiting, fail = make(chan struct{}), make(chan error)
	over := make(chan struct{})
	t.Cleanup(func() { close(over) })
	f.mu.Lock()
	defer f.mu.Unlock()
	f.answer = func(adewire.Launch) error {
		close(waiting)
		select {
		case err := <-fail:
			return err
		case <-over:
			return errNoAnswer // the backend may already have quit
		}
	}
	return waiting, fail
}

// A quit while a restart waits for its window ends the wait and posts no message: the orchestrator
// was not given up on, and the next start offers it.
func TestQuitEndsPendingRestart(t *testing.T) {
	hold := filepath.Join(t.TempDir(), "hold")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	f := newSupFixture(t, []fakeagent.Action{crashAgent(hold)})
	first := f.start(t)
	waiting, _ := f.waitingOpener(t)
	if err := os.WriteFile(hold, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	receive(t, waiting, "no restart reached the window")
	// The product gives up on a window after 20 s by itself, and a quit waits for that.
	asked := time.Now()
	f.app.Quit(t)
	if d := time.Since(asked); d > 10*time.Second {
		t.Fatalf("quit took %s, want it to end the wait for the window", d)
	}
	f.offeredAfterQuit(t, first.SessionID)
}

// A crash during a quit cannot prepare its restart: the services it needs are already down.
func TestQuitDuringRestartPrepareKeepsQuiet(t *testing.T) {
	hold := filepath.Join(t.TempDir(), "hold")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	f := newSupFixture(t, []fakeagent.Action{crashAgent(hold)})
	first := f.start(t)
	resume := f.pauseQuit(t)
	if err := os.WriteFile(hold, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { return len(f.restarts(t)) == 1 })
	time.Sleep(500 * time.Millisecond) // the prepare fails after the restart is logged
	resume()
	f.offeredAfterQuit(t, first.SessionID)
}

// A window that fails the open once the quit began is not a failed restart.
func TestQuitFailedRestartOpenKeepsQuiet(t *testing.T) {
	hold := filepath.Join(t.TempDir(), "hold")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	f := newSupFixture(t, []fakeagent.Action{crashAgent(hold)})
	first := f.start(t)
	waiting, fail := f.waitingOpener(t)
	if err := os.WriteFile(hold, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	receive(t, waiting, "no restart reached the window")
	resume := f.pauseQuit(t)
	select {
	case fail <- errors.New("the terminal window is closing"):
	case <-time.After(time.Second): // the quit already ended the wait
	}
	time.Sleep(500 * time.Millisecond) // the give-up is posted off the opener's goroutine
	resume()
	f.offeredAfterQuit(t, first.SessionID)
}

// agent.spawn waits for the window too; a quit ends that wait.
func TestQuitEndsPendingAgentSpawn(t *testing.T) {
	never := filepath.Join(t.TempDir(), "never")
	t.Cleanup(func() { _ = os.WriteFile(never, nil, 0o644) })
	f := newSupFixture(t, []fakeagent.Action{{WaitFile: never}})
	f.start(t)
	waiting, _ := f.waitingOpener(t)
	b := tools(t, f.app)
	b.session(f.orch)
	spawned := make(chan error, 1)
	go func() {
		_, err := b.LaunchAgent(ctx, f.orch, agentmcp.LaunchAgentArgs{Name: "walker", Repo: "api", Prompt: "go"})
		spawned <- err
	}()
	select {
	case <-waiting:
	case err := <-spawned:
		t.Fatalf("agent.spawn returned before the window: %v", err)
	case <-time.After(waitFor):
		t.Fatal("agent.spawn did not reach the window")
	}
	f.app.Quit(t)
	// Only a wait the quit ended gets a reply from Kira: one left open is cut at the transport.
	err := receive(t, spawned, "agent.spawn did not return")
	if err == nil {
		t.Fatal("agent.spawn succeeded without a window")
	}
	if msg := err.Error(); !strings.Contains(msg, "its run or session is gone") &&
		!strings.Contains(msg, "did not open the agent: context canceled") {
		t.Fatalf("agent.spawn = %q, want the quit to end the wait for the window", msg)
	}
}
