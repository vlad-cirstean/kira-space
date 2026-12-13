package adeflow_test

import (
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
)

// A push that waited in the host's queue and failed stays listed, blocked, once the link drops. UI
// half: tests/ui/host-offline.spec.ts (scenario host-offline).
func TestHostOps(t *testing.T) {
	f := newHostFixture(t, nil, "")
	app := f.app
	sb := f.branch(t)
	if err := app.W.Repos.HostGitOps.Put(repos.HostGitOp{
		HostID: f.hostID, OpID: 1, Op: "push", RepoID: f.repoID, Branch: sb.Name, State: "blocked", Replayed: true,
		Reason: "push origin " + sb.Name + ": rejected (non-fast-forward)", CreatedMs: 1_700_000_000_000, DoneMs: 1_700_000_001_000,
	}); err != nil {
		t.Fatal(err)
	}
	mark := app.Events.Mark()
	app.CutHostLink()
	app.Events.WaitAfter(t, mark, bridge.ChannelHostsChanged, func(e flowharness.Event) bool {
		var got []bridge.HostView
		e.Decode(t, &got)
		return len(got) == 1 && got[0].State == "offline"
	}, waitFor)
	list, _ := app.W.HostsSvc.List()
	app.Contract(t, "host-offline", "HostsService.List#offline", list)
	ops, err := app.W.HostsSvc.Ops(bridge.HostIDArgs{ID: f.hostID})
	if err != nil || len(ops) != 1 || ops[0].State != "blocked" || !ops[0].Replayed {
		t.Fatalf("Ops = %+v, %v, want the one blocked replayed push", ops, err)
	}
	app.Contract(t, "host-offline", "HostsService.Ops#blocked", ops)
}
