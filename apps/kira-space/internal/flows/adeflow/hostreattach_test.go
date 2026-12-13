package adeflow_test

import (
	"os"
	"path/filepath"
	"syscall"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/livework"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/testx"
)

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
