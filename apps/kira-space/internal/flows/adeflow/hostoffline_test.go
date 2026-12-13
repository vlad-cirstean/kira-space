package adeflow_test

import (
	"io/fs"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

func hostState(t *testing.T, app *flowharness.App, id string) bridge.HostView {
	t.Helper()
	list, err := app.W.HostsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	for _, h := range list {
		if h.ID == id {
			return h
		}
	}
	t.Fatalf("host %s not listed", id)
	return bridge.HostView{}
}

// A host task whose link drops: the host reads offline, the task folder is read-only, a launch and
// a Stop all refuse at once instead of waiting, and the work the runner kept ends normally after
// the reconnect. UI half: tests/ui/host-offline.spec.ts (scenario host-offline).
func TestHostOffline(t *testing.T) {
	gate := filepath.Join(t.TempDir(), "gate")
	t.Cleanup(func() { _ = os.WriteFile(gate, nil, 0o644) })
	f := newHostFixture(t, []fakeagent.Action{{WaitFile: gate, Name: "done"}}, "")
	app := f.app
	l := f.startAgent(t, "feat/host-offline")
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: f.taskID, Body: "Written while connected."}); err != nil {
		t.Fatal(err)
	}
	// A cut before the desktop follows the agent leaves it unheld.
	testx.WaitUntil(t, waitFor, func() bool {
		sum, err := app.W.WorkSvc.Live(ctx, bridge.WorkHostArgs{Host: f.hostID})
		return err == nil && sum.Agents == 1
	})
	sb := f.branch(t)
	// A push that waited in the host's queue while the desktop was away and then failed.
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

	// A note is the user's own data: it saves offline and reaches the host folder after the
	// link is back.
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: f.taskID, Body: "Written offline."}); err != nil {
		t.Fatalf("AddNote while the host is offline: %v", err)
	}

	t.Run("launch and stop refuse at once", func(t *testing.T) {
		start := time.Now()
		sum, err := app.W.WorkSvc.Live(ctx, bridge.WorkHostArgs{Host: f.hostID})
		if err != nil || sum.Agents != 1 {
			t.Fatalf("live while offline = %+v, %v, want the agent the desktop holds", sum, err)
		}
		wantErr(t, app.W.WorkSvc.StopAll(ctx, bridge.WorkHostArgs{Host: f.hostID}), "host is offline")
		if d := time.Since(start); d > 5*time.Second {
			t.Fatalf("an offline host held Live and Stop all for %v", d)
		}
		other, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Second", CodeRepoIDs: []string{f.repoID}, HostID: f.hostID})
		if err != nil {
			t.Fatal(err)
		}
		br, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: branchOf(t, board(t, app), other.ID, f.repoID).ID, Name: "feat/second"})
		if err == nil {
			_, err = app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID})
		}
		wantErr(t, err, "host is offline")
	})

	mark = app.Events.Mark()
	app.HealHostLink()
	app.Events.WaitAfter(t, mark, bridge.ChannelHostsChanged, func(e flowharness.Event) bool {
		var got []bridge.HostView
		e.Decode(t, &got)
		return len(got) == 1 && got[0].State == "connected"
	}, 30*time.Second)
	if h := hostState(t, app, f.hostID); h.State != "connected" {
		t.Fatalf("host after the heal = %+v", h)
	}
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: f.taskID, Body: "Written after the reconnect."}); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		return strings.Contains(folderText(f.app.HostWork(), f.taskID), "Written offline.")
	})
	if err := os.WriteFile(gate, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, l.SessionID, "stopped")
}

// folderText is every file of a host task folder, joined.
func folderText(work, taskID string) string {
	var b strings.Builder
	_ = filepath.WalkDir(filepath.Join(work, "tasks", taskID), func(p string, d fs.DirEntry, err error) error {
		if err == nil && !d.IsDir() {
			raw, _ := os.ReadFile(p)
			b.Write(raw)
		}
		return nil
	})
	return b.String()
}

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
