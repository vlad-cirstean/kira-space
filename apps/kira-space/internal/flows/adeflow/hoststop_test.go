package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"syscall"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// startAgent opens an interactive agent on a named branch of the host task.
func (f *hostFixture) startAgent(t *testing.T, branch string) adewire.Launch {
	t.Helper()
	f.app.W.Windows.Add(sessionWindow, 0, nil, func() {})
	l := f.app.LaunchAgentOn(t, f.taskID, f.repoID, branch)
	f.app.OpenLaunch(t, l)
	waitSession(t, f.app, l.SessionID, "running")
	return l
}

// Stopping a host in Settings ends its agents: the session never keeps reading running, and its
// grants go.
func TestHostStopSettlesAgents(t *testing.T) {
	gate := filepath.Join(t.TempDir(), "gate")
	t.Cleanup(func() { _ = os.WriteFile(gate, nil, 0o644) })
	f := newHostFixture(t, []fakeagent.Action{{WaitFile: gate, Name: "done"}}, "")
	app := f.app
	l := f.startAgent(t, "feat/host-settings-stop")
	pid := atoi(t, agentCall(t, app, "pid"))

	if _, err := app.W.HostsSvc.Stop(ctx, bridge.HostIDArgs{ID: f.hostID}); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, l.SessionID, "stopped")
	testx.WaitUntil(t, waitFor, func() bool { return syscall.Kill(pid, 0) != nil && grantRows(t, app) == 0 })
	if h := hostState(t, app, f.hostID); h.State != "stopped" {
		t.Fatalf("host after Stop = %+v", h)
	}
}

// A host stopped behind the board's back (the manager, with no work stop first) still settles its
// agents: the session stops reading running.
func TestHostStopWithoutWorkStopSettlesAgents(t *testing.T) {
	gate := filepath.Join(t.TempDir(), "gate")
	t.Cleanup(func() { _ = os.WriteFile(gate, nil, 0o644) })
	f := newHostFixture(t, []fakeagent.Action{{WaitFile: gate, Name: "done"}}, "")
	app := f.app
	l := f.startAgent(t, "feat/host-manager-stop")
	agentCall(t, app, "pid")
	if _, err := app.W.HostsMgr.Stop(ctx, f.hostID); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, l.SessionID, "stopped")
	testx.WaitUntil(t, waitFor, func() bool { return grantRows(t, app) == 0 })
}

// A host stopped behind the board's back ends the setup running in it: the closed link is a lost
// child, not a quit, so the row must not stay running until the next start.
func TestHostStopSettlesSetup(t *testing.T) {
	flag := holdDir(t)
	f := newHostFixture(t, []fakeagent.Action{{Name: "done"}}, "echo before; while [ ! -e "+flag("go")+" ]; do sleep 0.1; done")
	releaseHolds(t, flag, "go")
	f.app.W.Windows.Add(sessionWindow, 0, nil, func() {})
	br, err := f.app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: f.branch(t).ID, Name: "feat/host-setup-stop"})
	if err != nil {
		t.Fatal(err)
	}
	// The launch starts the setup and answers E_PREPARING until it ends.
	if _, err := f.app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID}); err == nil || !strings.Contains(err.Error(), "E_PREPARING") {
		t.Fatalf("StartAdHoc = %v, want E_PREPARING", err)
	}
	testx.WaitUntil(t, waitFor, func() bool { s := f.branch(t).Setup; return s != nil && s.State == "running" })
	if _, err := f.app.W.HostsMgr.Stop(ctx, f.hostID); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { s := f.branch(t).Setup; return s != nil && s.State == "failed" })
	if note := f.branch(t).Setup.Note; !strings.Contains(note, "host stopped") {
		t.Fatalf("setup note = %q, want the stopped host named", note)
	}
}
