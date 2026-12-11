package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"syscall"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Stopping a host in Settings ends its headless runs as a stop by the user: the row never keeps
// reading running, and its grants and session row go.
func TestHostStopSettlesRuns(t *testing.T) {
	gate := filepath.Join(t.TempDir(), "gate")
	t.Cleanup(func() { _ = os.WriteFile(gate, nil, 0o644) })
	f := newHostFixture(t, []fakeagent.Action{{WaitFile: gate, Name: "done"}}, "")
	app := f.app
	f.start(t, "feat/host-settings-stop")
	waitRun(t, app, f.taskID, "one", "running")
	pid := atoi(t, agentCall(t, app, "pid"))

	if _, err := app.W.HostsSvc.Stop(ctx, bridge.HostIDArgs{ID: f.hostID}); err != nil {
		t.Fatal(err)
	}
	ended := waitRun(t, app, f.taskID, "one", "stuck")
	if ended.Note != "stopped by you" {
		t.Fatalf("run after the host's Stop = %+v, want a stop by the user", ended)
	}
	testx.WaitUntil(t, waitFor, func() bool { return syscall.Kill(pid, 0) != nil && grantRows(t, app) == 0 })
	if h := hostState(t, app, f.hostID); h.State != "stopped" {
		t.Fatalf("host after Stop = %+v", h)
	}
}

// A host stopped behind the board's back (the manager, with no work stop first) still settles its
// runs: the closed link reads as a lost run, not a detach, and the row stops reading running.
func TestHostStopWithoutWorkStopSettlesRuns(t *testing.T) {
	gate := filepath.Join(t.TempDir(), "gate")
	t.Cleanup(func() { _ = os.WriteFile(gate, nil, 0o644) })
	f := newHostFixture(t, []fakeagent.Action{{WaitFile: gate, Name: "done"}}, "")
	app := f.app
	f.start(t, "feat/host-manager-stop")
	waitRun(t, app, f.taskID, "one", "running")
	agentCall(t, app, "pid") // the agent runs in the host
	if _, err := app.W.HostsMgr.Stop(ctx, f.hostID); err != nil {
		t.Fatal(err)
	}
	ended := waitRun(t, app, f.taskID, "one", "failed")
	if ended.Outcome == nil || ended.Outcome.Source == "agent" {
		t.Fatalf("run = %+v, want a failure of the lost host", ended)
	}
	testx.WaitUntil(t, waitFor, func() bool { return grantRows(t, app) == 0 })
}

// A host stopped behind the board's back ends the setup running in it: the closed link is a lost
// child, not a quit, so the row must not stay running until the next start.
func TestHostStopSettlesSetup(t *testing.T) {
	flag := holdDir(t)
	f := newHostFixture(t, []fakeagent.Action{{Name: "done"}}, "echo before; while [ ! -e "+flag("go")+" ]; do sleep 0.1; done")
	releaseHolds(t, flag, "go")
	f.start(t, "feat/host-setup-stop")
	testx.WaitUntil(t, waitFor, func() bool { s := f.branch(t).Setup; return s != nil && s.State == "running" })
	if _, err := f.app.W.HostsMgr.Stop(ctx, f.hostID); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { s := f.branch(t).Setup; return s != nil && s.State == "failed" })
	if note := f.branch(t).Setup.Note; !strings.Contains(note, "host stopped") {
		t.Fatalf("setup note = %q, want the stopped host named", note)
	}
}
