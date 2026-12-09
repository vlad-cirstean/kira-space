package adeflow_test

import (
	"database/sql"
	"os"
	"path/filepath"
	"strings"
	"syscall"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const runnerLine = `{"type":"assistant","message":{"content":[{"type":"text","text":"working on the login"}]}}` + "\n"

// runnerRunFixture is a headless step run on the runner whose agent holds until flag("agent").
func runnerRunFixture(t *testing.T) (*runFixture, func(string) string) {
	t.Helper()
	flag := holdDir(t)
	emit := flag("emit")
	if err := os.WriteFile(emit, []byte(runnerLine), 0o644); err != nil {
		t.Fatal(err)
	}
	f := newRunFixtureWith(t, []fakeagent.Action{{Name: "done", Emit: emit, WaitFile: flag("agent")}}, agentStep("one", ""), flowharness.WithRunner())
	releaseHolds(t, flag, "agent")
	return f, flag
}

func agentPID(t *testing.T, f *runFixture) int {
	t.Helper()
	testx.WaitUntil(t, waitFor, func() bool { _, err := os.Stat(filepath.Join(f.app.FakeDir, "api-1.args")); return err == nil })
	return atoi(t, fakeFile(t, f.app, "api-1.pid"))
}

func runnerRows(t *testing.T, app *flowharness.App) int {
	t.Helper()
	var n int
	if err := app.DB().QueryRow(`SELECT COUNT(*) FROM runner_sessions WHERE kind = 'pipe'`).Scan(&n); err != nil {
		t.Fatal(err)
	}
	return n
}

// A headless run on the runner outlives a quit: its row stays running, the next start follows it
// without replaying the output it already read, its finish_step reaches the new process through
// the proxy and the run ends done once.
func TestHeadlessRunSurvivesRestart(t *testing.T) {
	f, flag := runnerRunFixture(t)
	f.start(t, "feat/api-run")
	waitRun(t, f.app, f.taskID, "one", "running")
	pid := agentPID(t, f)
	testx.WaitUntil(t, waitFor, func() bool { return strings.Contains(logText(t, f.app, "run", runID(t, f)), "working on the login") })
	if n := runnerRows(t, f.app); n != 1 {
		t.Fatalf("pipe sessions = %d, want the run's one", n)
	}

	// The board is closed inside the callback, so read the id before the quit.
	id := runID(t, f)
	f.app.RestartAfter(func(db *sql.DB) {
		var state string
		if err := db.QueryRow(`SELECT state FROM ade_runs WHERE id = ?`, id).Scan(&state); err != nil || state != "running" {
			t.Fatalf("after quit the run is %q (%v), want running", state, err)
		}
		if syscall.Kill(pid, 0) != nil {
			t.Fatal("the agent died with the quit")
		}
	})
	run := waitRun(t, f.app, f.taskID, "one", "running")
	st, err := f.app.W.SessionRestore.State(ctx)
	if err != nil {
		t.Fatal(err)
	}
	if run.Resumable || len(st.Agents) != 0 {
		t.Fatalf("run after restart = %+v, restore offer %+v, want a followed run and no offer", run, st.Agents)
	}

	if err := os.WriteFile(flag("agent"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
	done := waitRun(t, f.app, f.taskID, "one", "done")
	if done.Attempt != 1 || done.Outcome == nil || done.Outcome.Source != "agent" {
		t.Fatalf("run = %+v, want attempt 1 done by the agent's own finish_step", done)
	}
	log := logText(t, f.app, "run", done.ID)
	if n := strings.Count(log, "working on the login"); n != 1 {
		t.Fatalf("log shows the pre-quit line %d times, want once:\n%s", n, log)
	}
	if !strings.Contains(log, "git status") {
		t.Fatalf("log lacks the output written after the restart:\n%s", log)
	}
	testx.WaitUntil(t, waitFor, func() bool { return runnerRows(t, f.app) == 0 && grantRows(t, f.app) == 0 })
}

// A finish_step made while the desktop is down is refused (503); the run that ends without a
// report goes stuck with resume offered.
func TestHeadlessRunFinishWhileDown(t *testing.T) {
	f, flag := runnerRunFixture(t)
	f.start(t, "feat/api-offline")
	waitRun(t, f.app, f.taskID, "one", "running")
	agentPID(t, f)

	f.app.RestartAfter(func(*sql.DB) {
		if err := os.WriteFile(flag("agent"), nil, 0o644); err != nil {
			t.Fatal(err)
		}
		testx.WaitUntil(t, waitFor, func() bool { return syscall.Kill(atoi(t, fakeFile(t, f.app, "api-1.pid")), 0) != nil })
	})
	stuck := waitRun(t, f.app, f.taskID, "one", "stuck")
	if !stuck.Resumable || stuck.Outcome == nil || stuck.Outcome.Source != "restart" {
		t.Fatalf("run = %+v, want stuck with resume offered", stuck)
	}
	if err := f.app.W.AdeTask.ResumeRun(ctx, adewire.RunArgs{RunID: stuck.ID}); err != nil {
		t.Fatalf("ResumeRun: %v", err)
	}
}

func runID(t *testing.T, f *runFixture) string {
	t.Helper()
	r, ok := latestRun(t, f.app, f.taskID, "one")
	if !ok {
		t.Fatal("no run yet")
	}
	return r.ID
}

// Stopping a run on the runner hangs its agent up, unlike a quit, and clears its session row.
func TestHeadlessRunStop(t *testing.T) {
	f, _ := runnerRunFixture(t)
	f.start(t, "feat/api-stop")
	run := waitRun(t, f.app, f.taskID, "one", "running")
	pid := agentPID(t, f)
	if err := f.app.W.AdeTask.StopRun(ctx, adewire.RunArgs{RunID: run.ID}); err != nil {
		t.Fatal(err)
	}
	stopped := waitRun(t, f.app, f.taskID, "one", "stuck")
	if stopped.Outcome == nil || stopped.Outcome.Source != "user" {
		t.Fatalf("stopped run = %+v, want a user stop", stopped)
	}
	testx.WaitUntil(t, waitFor, func() bool { return syscall.Kill(pid, 0) != nil && runnerRows(t, f.app) == 0 })
}
