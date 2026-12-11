package adeflow_test

import (
	"context"
	"os"
	"path/filepath"
	"syscall"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/livework"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/prompts"
	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
	"github.com/kirathecat/kira-studio/internal/scriptruns"
	"github.com/kirathecat/kira-studio/internal/scripts"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// runnerAgentApp starts an interactive agent on the runner, held until the test ends.
func runnerAgentApp(t *testing.T) (*flowharness.App, adewire.Launch) {
	t.Helper()
	flag := holdDir(t)
	app := flowharness.New(t, flowharness.WithRunner(), flowharness.WithTrackerGrace(time.Second))
	claude(app, map[string][]fakeagent.Action{"*": {{WaitFile: flag("agent")}, {Name: "done"}}})
	releaseHolds(t, flag, "agent")
	app.W.Windows.Add(sessionWindow, 0, nil, func() {})
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	saveWorkflow(t, app, "flow", flowYAML("flow", agentStep("one", "")))
	task := createTask(t, app, "Fix login", "flow", rec.ID)
	br, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: branchOf(t, board(t, app), task.ID, rec.ID).ID, Name: "feat/api-stop"})
	if err != nil {
		t.Fatal(err)
	}
	launch, err := app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, app, launch)
	waitSession(t, app, launch.SessionID, "running")
	testx.WaitUntil(t, waitFor, func() bool { return fakeFileOrEmpty(app, "api-1.pid") != "" })
	return app, launch
}

func promptOf(app *flowharness.App, kind prompts.Kind) []prompts.Routed {
	var out []prompts.Routed
	for _, p := range app.W.Prompts.List() {
		if p.Kind == kind {
			out = append(out, p)
		}
	}
	return out
}

func dead(pid int) bool { return syscall.Kill(pid, 0) != nil }

// settledAfterStop checks what a Stop all leaves on the next start: a stopped record, no runner
// session or grant row, nothing reattached, nothing live.
func settledAfterStop(t *testing.T, app *flowharness.App, launch adewire.Launch) {
	t.Helper()
	if s := sessionByID(t, app, launch.SessionID); s.State != "stopped" {
		t.Fatalf("record after Stop all = %q, want stopped", s.State)
	}
	for _, table := range []string{"runner_sessions", "runner_grants"} {
		var n int
		if err := app.DB().QueryRow(`SELECT COUNT(*) FROM ` + table).Scan(&n); err != nil {
			t.Fatal(err)
		}
		if n != 0 {
			t.Fatalf("%s rows after Stop all = %d, want none", table, n)
		}
	}
	if got := app.W.Tracker.Reattached(); len(got) != 0 {
		t.Fatalf("reattached after Stop all = %v, want none", got)
	}
	sum, err := app.W.WorkSvc.Live(ctx, bridge.WorkHostArgs{})
	if err != nil || sum.Total() != 0 {
		t.Fatalf("live after Stop all = %+v, %v, want nothing", sum, err)
	}
}

// Quit with Stop all ends the runner's agent and closes the daemon; Keep running is not offered a
// bogus answer, and a bad answer leaves the popup up.
func TestQuitStopAll(t *testing.T) {
	app, launch := runnerAgentApp(t)
	pid := atoi(t, fakeFile(t, app, "api-1.pid"))

	if app.W.Quitter.ShouldQuit() {
		t.Fatal("ShouldQuit allowed a quit with an agent on the runner")
	}
	testx.WaitUntil(t, waitFor, func() bool { return len(promptOf(app, prompts.KindQuit)) == 1 })
	st, err := app.W.Lifecycle.QuitStatus()
	if err != nil {
		t.Fatal(err)
	}
	if want := (shell.QuitStatus{Asking: true, Agents: 1, Keepable: 1}); st != want {
		t.Fatalf("QuitStatus = %+v, want %+v", st, want)
	}
	app.Contract(t, "quit-confirm", "LifecycleService.QuitStatus#runner", st)

	t.Run("bad answer", func(t *testing.T) {
		if err := app.W.Lifecycle.ConfirmQuit(bridge.LifecycleConfirmQuitArgs{Work: "bogus"}); err == nil {
			t.Fatal("ConfirmQuit accepted an unknown answer")
		}
		if !app.W.Quitter.Asking() || len(promptOf(app, prompts.KindQuit)) != 1 {
			t.Fatal("the popup went away on a bad answer")
		}
	})

	mark := app.Events.Mark()
	if err := app.W.Lifecycle.ConfirmQuit(bridge.LifecycleConfirmQuitArgs{Work: bridge.QuitWorkStop}); err != nil {
		t.Fatal(err)
	}
	app.Events.WaitAfter(t, mark, appevent.ChannelFlushBeforeClose, nil, waitFor)
	app.W.Lifecycle.Flushed(bridge.LifecycleFlushedArgs{WindowKey: sessionWindow})
	testx.WaitUntil(t, 20*time.Second, app.W.Quitter.ShouldQuit)

	testx.WaitUntil(t, waitFor, func() bool { return dead(pid) })
	testx.WaitUntil(t, waitFor, func() bool { return daemon.LockFree(app.RunnerDir()) })
	if _, err := os.Stat(filepath.Join(app.RunnerDir(), daemon.StateFile)); err == nil {
		t.Fatal("the daemon left its state file after Stop all")
	}
	app.Restart()
	settledAfterStop(t, app, launch)
}

// Stop all from the menu or palette ends agent, script run and an orphan session the desktop does
// not know, leaves the daemon and the app running, and confirms through a routed popup.
func TestStopAllWork(t *testing.T) {
	app, launch := runnerAgentApp(t)
	pid := atoi(t, fakeFile(t, app, "api-1.pid"))

	script, err := app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{
		Name: "ask", Kind: scripts.KindSmart, Command: "Say hi", Color: "blue",
	}})
	if err != nil {
		t.Fatal(err)
	}
	args := scriptruns.RunArgs{ScriptID: script.ID}
	preview, err := app.W.ScriptRuns.Preview(args)
	if err != nil {
		t.Fatal(err)
	}
	run, err := app.W.ScriptRuns.Start(scriptruns.StartArgs{RunArgs: args, Hash: preview.Hash})
	if err != nil {
		t.Fatal(err)
	}

	// An orphan: a session on the daemon the desktop never started and cannot name.
	dctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	conn, err := client.Dial(dctx, transport.UnixSocket{Path: daemon.SockPath(app.RunnerDir())}, client.Options{KiraVersion: "test"})
	if err != nil {
		t.Fatal(err)
	}
	defer conn.Close()
	if _, err := conn.Start(dctx, proto.SpawnSpec{Session: "orphan", Mode: proto.ModePipe, Argv: []string{"sleep", "600"}}); err != nil {
		t.Fatal(err)
	}

	var sum livework.Summary
	testx.WaitUntil(t, waitFor, func() bool {
		sum, err = app.W.WorkSvc.Live(ctx, bridge.WorkHostArgs{})
		return err == nil && sum.Agents == 1 && sum.Scripts == 1 && sum.Other == 1
	})
	if sum.Runs != 0 || sum.Keepable != 3 {
		t.Fatalf("live = %+v, want 1 agent, 1 script, 1 other and 3 keepable (the smart script runs on the runner)", sum)
	}
	app.Contract(t, "stop-work", "WorkService.Live#running", sum)

	if err := app.W.WorkSvc.AskStopAll(bridge.WorkHostArgs{}); err != nil {
		t.Fatal(err)
	}
	ps := promptOf(app, prompts.KindStopWork)
	if len(ps) != 1 || ps[0].ID != "stop-work:all" || ps[0].Target != sessionWindow {
		t.Fatalf("stop-work prompts = %+v, want stop-work:all on the main window", ps)
	}
	if err := app.W.WorkSvc.StopAll(ctx, bridge.WorkHostArgs{}); err != nil {
		t.Fatal(err)
	}
	if len(promptOf(app, prompts.KindStopWork)) != 0 {
		t.Fatal("the stop-work prompt outlived Stop all")
	}

	testx.WaitUntil(t, waitFor, func() bool { return dead(pid) })
	waitSession(t, app, launch.SessionID, "stopped")
	if got, err := app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: run.RunID}); err != nil || got.State == "running" || got.Outcome == nil || got.Outcome.Source != "user" {
		t.Fatalf("script run after Stop all = %+v, %v, want ended by the user", got, err)
	}
	sessions, err := conn.List(dctx)
	if err != nil {
		t.Fatal(err)
	}
	for _, s := range sessions {
		if s.Running {
			t.Fatalf("session %s still runs after Stop all", s.Session)
		}
	}
	testx.WaitUntil(t, waitFor, func() bool {
		sum, err := app.W.WorkSvc.Live(ctx, bridge.WorkHostArgs{})
		return err == nil && sum.Total() == 0
	})
	if daemon.LockFree(app.RunnerDir()) {
		t.Fatal("Stop all closed the daemon; it stays while Kira is linked")
	}
	if _, err := app.W.Settings.GetAll(); err != nil {
		t.Fatalf("bound calls dead after Stop all: %v", err)
	}
}

// Quit with Stop all ends a headless run on the runner as the quit's own interruption: the next
// start offers to resume it, as it does a run that was local.
func TestQuitStopAllRun(t *testing.T) {
	f, _ := runnerRunFixture(t)
	f.app.W.Windows.Add(sessionWindow, 0, nil, func() {})
	f.start(t, "feat/api-quit-run")
	waitRun(t, f.app, f.taskID, "one", "running")
	pid := agentPID(t, f)

	if f.app.W.Quitter.ShouldQuit() {
		t.Fatal("ShouldQuit allowed a quit with a run on the runner")
	}
	testx.WaitUntil(t, waitFor, func() bool { return len(promptOf(f.app, prompts.KindQuit)) == 1 })
	if st, _ := f.app.W.Lifecycle.QuitStatus(); st.Runs != 1 || st.Keepable != 1 {
		t.Fatalf("QuitStatus = %+v, want one run, kept by Keep running", st)
	}
	mark := f.app.Events.Mark()
	if err := f.app.W.Lifecycle.ConfirmQuit(bridge.LifecycleConfirmQuitArgs{Work: bridge.QuitWorkStop}); err != nil {
		t.Fatal(err)
	}
	f.app.Events.WaitAfter(t, mark, appevent.ChannelFlushBeforeClose, nil, waitFor)
	f.app.W.Lifecycle.Flushed(bridge.LifecycleFlushedArgs{WindowKey: sessionWindow})
	testx.WaitUntil(t, 20*time.Second, f.app.W.Quitter.ShouldQuit)
	testx.WaitUntil(t, waitFor, func() bool { return dead(pid) && daemon.LockFree(f.app.RunnerDir()) })

	f.app.Restart()
	stuck := waitRun(t, f.app, f.taskID, "one", "stuck")
	if !stuck.Resumable || stuck.Outcome == nil || stuck.Outcome.Source != "restart" {
		t.Fatalf("run after Stop all = %+v, want stuck by the restart with resume offered", stuck)
	}
	testx.WaitUntil(t, waitFor, func() bool { return runnerRows(t, f.app) == 0 })
}
