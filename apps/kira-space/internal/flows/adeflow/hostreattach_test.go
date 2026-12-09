package adeflow_test

import (
	"database/sql"
	"os"
	"path/filepath"
	"syscall"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/livework"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// hostHeld is the fleet's held item of the host's headless run, once the new process follows it.
func hostHeld(t *testing.T, f *hostFixture, runID string) livework.Item {
	t.Helper()
	var item livework.Item
	testx.WaitUntil(t, waitFor, func() bool {
		for _, it := range f.app.W.AgentFleet.Held() {
			if it.Host == f.hostID && it.Kind == proto.TagRun && it.Owner == runID {
				item = it
			}
		}
		return item.Owner != ""
	})
	return item
}

// A headless run in a Docker host outlives a quit: the host agent keeps running, the next start
// rejoins the host, follows the run and ends it done by the agent's own finish_step through the
// host's proxy; a quit that keeps work and Stop all see the run on its host.
func TestHostRunSurvivesRestart(t *testing.T) {
	gate := filepath.Join(t.TempDir(), "gate")
	t.Cleanup(func() { _ = os.WriteFile(gate, nil, 0o644) })
	f := newHostFixture(t, []fakeagent.Action{{WaitFile: gate, Name: "done"}}, "")
	app := f.app
	f.start(t, "feat/host-restart")
	first := waitRun(t, app, f.taskID, "one", "running")
	pid := atoi(t, agentCall(t, app, "pid"))

	app.RestartAfter(func(db *sql.DB) {
		var state string
		if err := db.QueryRow(`SELECT state FROM ade_runs WHERE id = ?`, first.ID).Scan(&state); err != nil || state != "running" {
			t.Fatalf("after quit the run is %q (%v), want running", state, err)
		}
		if syscall.Kill(pid, 0) != nil {
			t.Fatal("the host agent died with the quit")
		}
	})
	run := waitRun(t, app, f.taskID, "one", "running")
	if run.ID != first.ID || run.Resumable {
		t.Fatalf("run after restart = %+v, want the same run followed, not stuck", run)
	}
	item := hostHeld(t, f, run.ID)
	if !app.W.AgentFleet.Keeps(item) {
		t.Fatal("a quit that keeps work would end the host's run")
	}
	sum, err := app.W.WorkSvc.Live(ctx, bridge.WorkHostArgs{Host: f.hostID})
	if err != nil || sum.Runs != 1 {
		t.Fatalf("live in the host = %+v, %v, want its one run", sum, err)
	}

	if err := os.WriteFile(gate, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	done := waitRun(t, app, f.taskID, "one", "done")
	if done.Outcome == nil || done.Outcome.Source != "agent" {
		t.Fatalf("run = %+v, want done by the agent's own finish_step", done)
	}
	testx.WaitUntil(t, waitFor, func() bool { return runnerRows(t, app) == 0 && grantRows(t, app) == 0 })
}

// After a restart Stop all of the host ends the run it adopted, as a stop by the user.
func TestHostRunStopAllAfterRestart(t *testing.T) {
	gate := filepath.Join(t.TempDir(), "gate")
	t.Cleanup(func() { _ = os.WriteFile(gate, nil, 0o644) })
	f := newHostFixture(t, []fakeagent.Action{{WaitFile: gate, Name: "done"}}, "")
	app := f.app
	f.start(t, "feat/host-restart-stop")
	first := waitRun(t, app, f.taskID, "one", "running")
	pid := atoi(t, agentCall(t, app, "pid"))

	app.Restart()
	waitRun(t, app, f.taskID, "one", "running")
	hostHeld(t, f, first.ID)
	if err := app.W.WorkSvc.StopAll(ctx, bridge.WorkHostArgs{Host: f.hostID}); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { return syscall.Kill(pid, 0) != nil })
	ended := waitRun(t, app, f.taskID, "one", "stuck")
	if ended.Note != "stopped by you" {
		t.Fatalf("run after the host's Stop all = %+v, want a stop by the user", ended)
	}
}

// An interactive agent in a Docker host outlives a quit and reattaches through its host.
func TestHostAgentSurvivesRestart(t *testing.T) {
	gate := filepath.Join(t.TempDir(), "gate")
	t.Cleanup(func() { _ = os.WriteFile(gate, nil, 0o644) })
	f := newHostFixture(t, []fakeagent.Action{{WaitFile: gate, Name: "done"}}, "")
	app := f.app
	app.W.Windows.Add(sessionWindow, 0, nil, func() {})
	br, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: f.branch(t).ID, Name: "feat/host-agent-restart"})
	if err != nil {
		t.Fatal(err)
	}
	launch, err := app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, app, launch)
	waitSession(t, app, launch.SessionID, "running")
	pid := atoi(t, agentCall(t, app, "pid"))

	app.Restart()
	if s := sessionByID(t, app, launch.SessionID); s.State != "running" || s.TerminalID != launch.TerminalID {
		t.Fatalf("after restart session = %+v, want running on its terminal", s)
	}
	if syscall.Kill(pid, 0) != nil {
		t.Fatal("the host agent died with the quit")
	}
	var item livework.Item
	testx.WaitUntil(t, waitFor, func() bool {
		for _, it := range app.W.AgentFleet.Held() {
			if it.Host == f.hostID && it.Kind == proto.TagAgent {
				item = it
			}
		}
		return item.Owner != ""
	})
	if !app.W.AgentFleet.Keeps(item) {
		t.Fatal("a quit that keeps work would end the reattached host agent")
	}
	if err := os.WriteFile(gate, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, launch.SessionID, "stopped")
}

// A host run that ended leaves nothing shipped in the host: the hook tokens go with the run.
func TestHostRunUnshipsWhenDone(t *testing.T) {
	f := newHostFixture(t, []fakeagent.Action{{Name: "done"}}, "")
	f.start(t, "feat/host-unship")
	waitRun(t, f.app, f.taskID, "one", "done")
	testx.WaitUntil(t, waitFor, func() bool { return runnerRows(t, f.app) == 0 })
	entries, err := os.ReadDir(filepath.Join(f.app.HostWork(), ".kira"))
	if err != nil && !os.IsNotExist(err) {
		t.Fatal(err)
	}
	if len(entries) != 0 {
		t.Fatalf("host .kira after the run = %v, want nothing shipped left", entries)
	}
}
