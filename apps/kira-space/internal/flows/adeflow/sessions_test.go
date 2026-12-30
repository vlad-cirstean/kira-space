package adeflow_test

import (
	"os"
	"path/filepath"
	"sort"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/terminal"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const sessionWindow = "w-main"

// openLaunch opens the agent terminal a Launch describes, as the renderer does.
func openLaunch(t *testing.T, app *flowharness.App, l adewire.Launch) {
	t.Helper()
	app.OpenAgent(t, terminal.OpenArgs{
		TerminalID: l.TerminalID, Cwd: l.Cwd, Cols: 100, Rows: 30, WindowKey: sessionWindow,
		Command: l.Command, LaunchKind: terminal.LaunchKindAgent,
	})
}

func sessionByID(t *testing.T, app *flowharness.App, id string) adewire.Session {
	t.Helper()
	res, err := app.W.AdeTask.Sessions(ctx)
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

// A stopped state waits out the tracker's grace window, shortened by the test.
func waitSession(t *testing.T, app *flowharness.App, id, state string) adewire.Session {
	t.Helper()
	var got adewire.Session
	wait := waitFor
	if state == "stopped" {
		wait = 10 * time.Second
	}
	testx.WaitUntil(t, wait, func() bool {
		res, _ := app.W.AdeTask.Sessions(ctx)
		for _, s := range res.Sessions {
			if s.ID == id {
				got = s
				return s.State == state
			}
		}
		return false
	})
	return got
}

func TestInteractiveSessions(t *testing.T) {
	dir := t.TempDir()
	flag := func(n string) string { return filepath.Join(dir, n) }
	f := newTaskFixture(t, []fakeagent.Action{{WaitFile: flag("first")}, {WaitFile: flag("second")}, {Name: "sleep"}})
	app, task := f.app, f.taskID
	app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})

	first := f.start(t, "feat/api-work")
	br := branchOf(t, board(t, app), task, f.repoID)
	tui := waitSession(t, app, first.SessionID, "running")
	if tui.Mode != "tui" || tui.TaskID != task || tui.TerminalID != first.TerminalID || tui.Name != "" {
		t.Fatalf("session = %+v", tui)
	}
	if _, err := app.W.AdeTask.TakeOver(ctx, adewire.TakeOverArgs{SessionID: tui.ID}); err == nil {
		t.Fatal("TakeOver of an open conversation succeeded")
	}
	if err := app.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: tui.ID, Message: "hello from the board"}); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		raw, _ := os.ReadFile(filepath.Join(app.FakeDir, "api-1.prompt"))
		return strings.Contains(string(raw), "hello from the board")
	})
	mark := app.Events.Mark()
	focused, err := app.W.AdeTask.FocusSession(ctx, adewire.FocusSessionArgs{SessionID: tui.ID})
	if err != nil || !focused {
		t.Fatalf("FocusSession = %v, %v, want the window brought forward", focused, err)
	}
	if got := app.WindowMgr.Focused; len(got) == 0 || got[len(got)-1] != sessionWindow {
		t.Fatalf("window manager focused %v, want %s", got, sessionWindow)
	}
	ev := app.Events.WaitAfter(t, mark, adewire.ChannelOpenSession, nil, waitFor)
	var open adewire.OpenSessionEvent
	ev.Decode(t, &open)
	if ev.Window != sessionWindow || open.SessionID != tui.ID || open.TaskID != task {
		t.Fatalf("open-session event = %+v to %q", open, ev.Window)
	}
	if err := os.WriteFile(flag("first"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, tui.ID, "stopped")
	if focused, err := app.W.AdeTask.FocusSession(ctx, adewire.FocusSessionArgs{SessionID: tui.ID}); err != nil || focused {
		t.Fatalf("FocusSession on a stopped session = %v, %v, want false", focused, err)
	}

	launch, err := app.W.AdeTask.TakeOver(ctx, adewire.TakeOverArgs{SessionID: tui.ID})
	if err != nil {
		t.Fatal(err)
	}
	if launch.Cwd != br.Worktree || !strings.Contains(launch.Command, "--resume") {
		t.Fatalf("take over launch = %+v, want a resume in %s", launch, br.Worktree)
	}
	openLaunch(t, app, launch)
	waitSession(t, app, launch.SessionID, "running")
	if err := os.WriteFile(flag("second"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, launch.SessionID, "stopped")

	started, err := app.W.AdeTask.StartBranch(ctx, adewire.StartBranchArgs{BranchID: br.ID})
	if err != nil {
		t.Fatal(err)
	}
	if started.Cwd != br.Worktree {
		t.Fatalf("branch launch cwd = %q, want %q", started.Cwd, br.Worktree)
	}
	openLaunch(t, app, started)
	waitSession(t, app, started.SessionID, "running")
	if _, err := app.W.AdeTask.StartBranch(ctx, adewire.StartBranchArgs{BranchID: br.ID}); err == nil {
		t.Fatal("second StartBranch while one session runs succeeded")
	}
}

func TestRestartSession(t *testing.T) {
	flag := holdDir(t)
	// A minute-long grace proves Stop bypasses Reconcile's wait.
	app := flowharness.New(t, flowharness.WithTrackerGrace(time.Minute))
	// Call 1 is the session, call 2 its restart.
	claude(app, map[string][]fakeagent.Action{"*": {{WaitFile: flag("first")}, {WaitFile: flag("second")}}})
	releaseHolds(t, flag, "first", "second")
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})

	_, first := app.StartAgent(t, "Fix login", rec.ID, "feat/api-work")
	old := waitSession(t, app, first.SessionID, "running")

	restarted, err := app.W.AdeTask.RestartSession(ctx, adewire.RestartSessionArgs{SessionID: old.ID})
	if err != nil {
		t.Fatal(err)
	}
	if restarted.SessionID != old.ID || restarted.TerminalID == old.TerminalID || restarted.Cwd != old.Cwd ||
		!strings.Contains(restarted.Command, "--resume") {
		t.Fatalf("restart launch = %+v, want the same session resumed in a new terminal (old %+v)", restarted, old)
	}
	if got := sessionByID(t, app, old.ID).State; got != "stopped" {
		t.Fatalf("session state before the reopen = %q, want stopped at once", got)
	}
	if _, err := app.W.AdeTask.RestartSession(ctx, adewire.RestartSessionArgs{SessionID: old.ID}); err == nil {
		t.Fatal("RestartSession of a stopped session succeeded")
	}
	openLaunch(t, app, restarted)
	if got := waitSession(t, app, old.ID, "running"); got.TerminalID != restarted.TerminalID {
		t.Fatalf("reopened session terminal = %q, want %q", got.TerminalID, restarted.TerminalID)
	}
	app.Contract(t, "ade-session-restart", "AdeTaskService.RestartSession", restarted,
		flowharness.Mask("terminalId", "sessionId", "command"))

	if _, err := app.W.AdeTask.RestartSession(ctx, adewire.RestartSessionArgs{SessionID: "missing"}); err == nil {
		t.Fatal("RestartSession of an unknown session succeeded")
	}
}

func TestCloseSession(t *testing.T) {
	flag := holdDir(t)
	// A minute-long grace proves the close bypasses Reconcile's wait.
	app := flowharness.New(t, flowharness.WithTrackerGrace(time.Minute))
	// Call 1 is the session, call 2 its resume; both held open.
	claude(app, map[string][]fakeagent.Action{"*": {{WaitFile: flag("tui")}, {WaitFile: flag("again")}}})
	releaseHolds(t, flag, "tui", "again")
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})

	_, launch := app.StartAgent(t, "Add search", rec.ID, "feat/api-search")
	waitSession(t, app, launch.SessionID, "running")
	if err := app.W.AdeTask.CloseSession(ctx, adewire.CloseSessionArgs{SessionID: launch.SessionID}); err != nil {
		t.Fatal(err)
	}
	if got := sessionByID(t, app, launch.SessionID).State; got != "stopped" {
		t.Fatalf("closed session state = %q, want stopped at once", got)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		r, ok := findOp(opsNow(t, app), oplog.CategorySession, "stop")
		return ok && r.Trigger == oplog.TriggerUser && r.Status == oplog.StatusOK
	})
	if err := app.W.AdeTask.CloseSession(ctx, adewire.CloseSessionArgs{SessionID: launch.SessionID}); err == nil {
		t.Fatal("CloseSession of a stopped session succeeded")
	}
	if err := app.W.AdeTask.CloseSession(ctx, adewire.CloseSessionArgs{SessionID: "missing"}); err == nil {
		t.Fatal("CloseSession of an unknown session succeeded")
	}
	again, err := app.W.AdeTask.TakeOver(ctx, adewire.TakeOverArgs{SessionID: launch.SessionID})
	if err != nil {
		t.Fatalf("TakeOver of a closed session: %v", err)
	}
	openLaunch(t, app, again)
	waitSession(t, app, launch.SessionID, "running")
}

// status bar agents; Contract ade-sessions-running: tests/ui/status-agents.spec.ts reads this
// list.
func TestRunningSessionsList(t *testing.T) {
	flag := holdDir(t)
	app := flowharness.New(t, flowharness.WithTrackerGrace(time.Second))
	// Call 1 finishes at once; calls 2 and 3 are held open.
	claude(app, map[string][]fakeagent.Action{"*": {{Name: "done"}, {WaitFile: flag("tui")}}})
	releaseHolds(t, flag, "tui")
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})

	_, finished := app.StartAgent(t, "Fix login", rec.ID, "feat/api-login")
	waitSession(t, app, finished.SessionID, "stopped")
	_, held := app.StartAgent(t, "Add search", rec.ID, "feat/api-search")
	waitSession(t, app, held.SessionID, "running")
	_, second := app.StartAgent(t, "Add cart", rec.ID, "feat/api-cart")
	waitSession(t, app, second.SessionID, "running")

	res, err := app.W.AdeTask.Sessions(ctx)
	if err != nil {
		t.Fatal(err)
	}
	var running, stopped []string
	for _, s := range res.Sessions {
		if s.State == "running" {
			running = append(running, s.Mode)
		} else {
			stopped = append(stopped, s.State)
		}
	}
	sort.Strings(running)
	if strings.Join(running, ",") != "tui,tui" || len(stopped) != 1 || stopped[0] != "stopped" {
		t.Fatalf("sessions running %v stopped %v, want two tui running and one stopped:\n%+v", running, stopped, res.Sessions)
	}
	app.Contract(t, "ade-sessions-running", "AdeTaskService.Sessions#mixed", res,
		flowharness.Mask("id", "agentSessionId", "terminalId", "taskId", "branchId", "resumes", "cwd", "startedAt", "lastActiveAt"))
}

// A session started on one row of a task belongs to that row only: the Main tab shows its glyph
// on that row. Contract ade-branch-sessions: tests/ui/ade-v2-branch-sessions.spec.ts and
// tests/mobile/task-detail.spec.ts read these.
var branchSessionsMask = flowharness.Mask("worktree", "addedAt", "tip", "base", "setup", "createdAt", "dirtyToken", "agentSessionId", "terminalId", "resumes", "cwd", "startedAt", "lastActiveAt")

func TestBranchSessions(t *testing.T) {
	dir := t.TempDir()
	f := newRemoveFixture(t, []fakeagent.Action{{WaitFile: filepath.Join(dir, "release")}})
	one := f.agentCreate(t, "api", "feat/one")
	two := f.agentCreate(t, "api", "feat/two")

	l, err := f.app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: two.ID})
	if err != nil {
		t.Fatalf("StartAdHoc: %v", err)
	}
	f.app.OpenLaunch(t, l)
	s := waitSession(t, f.app, l.SessionID, "running")
	if s.BranchID != two.ID || s.TaskID != f.task.ID {
		t.Fatalf("session = %+v, want branch %s of task %s", s, two.ID, f.task.ID)
	}

	res, err := f.app.W.AdeTask.Sessions(ctx)
	if err != nil {
		t.Fatal(err)
	}
	var onTwo, onOne int
	for _, x := range res.Sessions {
		switch x.BranchID {
		case two.ID:
			onTwo++
		case one.ID:
			onOne++
		}
	}
	if onTwo != 1 || onOne != 0 {
		t.Fatalf("sessions on feat/two = %d, on feat/one = %d, want 1 and 0", onTwo, onOne)
	}
	f.app.Contract(t, "ade-branch-sessions", "AdeTaskService.Board#branches", f.sortedRows(t), branchSessionsMask)
	f.app.Contract(t, "ade-branch-sessions", "AdeTaskService.Sessions", res, branchSessionsMask)
}
