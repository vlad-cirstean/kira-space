package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"syscall"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/livework"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// notOnHostText is the named refusal of a feature a host task lacks, with the feature filled in.
func notOnHostText(feature string) string {
	return feature + " does not run in a Docker host yet."
}

// hostFixture is a task that runs in the stand-in Docker host, a second local runner whose work
// volume is a temp folder.
type hostFixture struct {
	app    *flowharness.App
	repoID string
	hostID string
	taskID string
}

func newHostFixture(t *testing.T, actions []fakeagent.Action, prepare string) *hostFixture {
	t.Helper()
	app := flowharness.New(t, flowharness.WithHosts(), flowharness.WithTrackerGrace(time.Second))
	claude(app, map[string][]fakeagent.Action{"*": actions})
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	if prepare != "" {
		setPrepare(t, app, rec.ID, prepare)
	}
	store := &hosts.Store{DB: app.DB(), Dialect: app.W.Repos.HostGitOps.Dialect}
	h, err := store.Create(hosts.Host{Name: "flow-host", Kind: hosts.KindDocker, Image: hosts.ImageSpec{Kind: hosts.ImageKiraDev}})
	if err != nil {
		t.Fatal(err)
	}
	task, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Fix login", CodeRepoIDs: []string{rec.ID}, HostID: h.ID})
	if err != nil {
		t.Fatal(err)
	}
	return &hostFixture{app: app, repoID: rec.ID, hostID: h.ID, taskID: task.ID}
}

func (f *hostFixture) branch(t *testing.T) adewire.Branch {
	t.Helper()
	return branchOf(t, board(t, f.app), f.taskID, f.repoID)
}

// worktree is the host path of the task's worktree for branch name.
func (f *hostFixture) worktree(name string) string {
	return filepath.Join(f.app.HostWork(), "wt", f.repoID, name)
}

// agentCall reads what the fake agent recorded for its first call, wherever its cwd put the name.
func agentCall(t *testing.T, app *flowharness.App, ext string) string {
	t.Helper()
	var raw []byte
	testx.WaitUntil(t, waitFor, func() bool {
		files, _ := filepath.Glob(filepath.Join(app.FakeDir, "*-1."+ext))
		if len(files) == 0 {
			return false
		}
		var err error
		raw, err = os.ReadFile(files[0])
		return err == nil && len(raw) > 0
	})
	return string(raw)
}

func wantErr(t *testing.T, err error, want string) {
	t.Helper()
	if err == nil || !strings.Contains(err.Error(), want) {
		t.Fatalf("error = %v, want one saying %q", err, want)
	}
}

// An interactive agent of a host task starts in the host and counts as the host's agent; Stop all
// of the host ends it, and a quit that keeps work would leave it running.
func TestHostAgent(t *testing.T) {
	gate := filepath.Join(t.TempDir(), "gate")
	t.Cleanup(func() { _ = os.WriteFile(gate, nil, 0o644) })
	f := newHostFixture(t, []fakeagent.Action{{WaitFile: gate, Name: "done"}}, "")
	app := f.app
	app.W.Windows.Add(sessionWindow, 0, nil, func() {})
	br, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: f.branch(t).ID, Name: "feat/host-agent"})
	if err != nil {
		t.Fatal(err)
	}
	launch, err := app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, app, launch)
	waitSession(t, app, launch.SessionID, "running")
	if cwd := agentCall(t, app, "cwd"); cwd != f.worktree("feat/host-agent") {
		t.Fatalf("agent cwd = %q, want the host worktree", cwd)
	}
	pid := atoi(t, agentCall(t, app, "pid"))

	fleet := app.W.AgentFleet
	var item livework.Item
	testx.WaitUntil(t, waitFor, func() bool {
		for _, it := range fleet.Held() {
			if it.Host == f.hostID && it.Kind == proto.TagAgent {
				item = it
			}
		}
		return item.Owner != ""
	})
	if !fleet.Keeps(item) {
		t.Fatal("a quit that keeps work would end the host's agent")
	}
	sum, err := app.W.WorkSvc.Live(ctx, bridge.WorkHostArgs{Host: f.hostID})
	if err != nil || sum.Agents != 1 || sum.Total() != 1 {
		t.Fatalf("live in the host = %+v, %v, want its one agent", sum, err)
	}
	if err := app.W.WorkSvc.StopAll(ctx, bridge.WorkHostArgs{Host: f.hostID}); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { return syscall.Kill(pid, 0) != nil })
	waitSession(t, app, launch.SessionID, "stopped")

	fleet.SetStopping()
	if fleet.Keeps(item) {
		t.Fatal("a quit that stops all work still keeps the host's agent")
	}
}

// A host task with no branch starts in the host's task folder: its repo is not in the host before
// a branch is seeded.
func TestHostStartTaskNoBranch(t *testing.T) {
	gate := filepath.Join(t.TempDir(), "gate")
	t.Cleanup(func() { _ = os.WriteFile(gate, nil, 0o644) })
	f := newHostFixture(t, []fakeagent.Action{{WaitFile: gate, Name: "done"}}, "")
	app := f.app
	app.W.Windows.Add(sessionWindow, 0, nil, func() {})
	launch, err := app.W.AdeTask.StartTask(ctx, adewire.StartTaskArgs{TaskID: f.taskID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, app, launch)
	waitSession(t, app, launch.SessionID, "running")
	want := filepath.Join(app.HostWork(), "tasks", f.taskID)
	if cwd := agentCall(t, app, "cwd"); cwd != want {
		t.Fatalf("agent cwd = %q, want the host task folder %q", cwd, want)
	}
	if info, err := os.Stat(want); err != nil || !info.IsDir() {
		t.Fatalf("host task folder %s: %v", want, err)
	}
}

// Take over of a stopped branchless host orchestrator resumes in the host's task folder, which the
// desktop disk does not hold.
func TestHostStartTaskTakeOver(t *testing.T) {
	gate := filepath.Join(t.TempDir(), "gate")
	t.Cleanup(func() { _ = os.WriteFile(gate, nil, 0o644) })
	f := newHostFixture(t, []fakeagent.Action{{WaitFile: gate, Name: "done"}, {Name: "sleep"}}, "")
	app := f.app
	app.W.Windows.Add(sessionWindow, 0, nil, func() {})
	launch, err := app.W.AdeTask.StartTask(ctx, adewire.StartTaskArgs{TaskID: f.taskID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, app, launch)
	waitSession(t, app, launch.SessionID, "running")
	if err := os.WriteFile(gate, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, launch.SessionID, "stopped")
	// The folder is absent from the desktop disk, as it is for a container path.
	if err := os.RemoveAll(launch.Cwd); err != nil {
		t.Fatal(err)
	}
	back, err := app.W.AdeTask.TakeOver(ctx, adewire.TakeOverArgs{SessionID: launch.SessionID})
	if err != nil || back.Cwd != launch.Cwd || !strings.Contains(back.Command, "--resume") {
		t.Fatalf("TakeOver = %+v, %v, want a resume in %s", back, err, launch.Cwd)
	}
}
