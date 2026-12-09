package adeflow_test

import (
	"os"
	"path/filepath"
	"slices"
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
	"github.com/kirathecat/kira-studio/internal/scripts"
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
	saveWorkflow(t, app, "flow", flowYAML("flow", agentStep("one", "")))
	if prepare != "" {
		setPrepare(t, app, rec.ID, prepare)
	}
	store := &hosts.Store{DB: app.DB(), Dialect: app.W.Repos.HostGitOps.Dialect}
	h, err := store.Create(hosts.Host{Name: "flow-host", Kind: hosts.KindDocker, Image: hosts.ImageSpec{Kind: hosts.ImageKiraDev}})
	if err != nil {
		t.Fatal(err)
	}
	task, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Fix login", CodeRepoIDs: []string{rec.ID}, WorkflowID: "flow", HostID: h.ID})
	if err != nil {
		t.Fatal(err)
	}
	return &hostFixture{app: app, repoID: rec.ID, hostID: h.ID, taskID: task.ID}
}

func (f *hostFixture) branch(t *testing.T) adewire.Branch {
	t.Helper()
	return branchOf(t, board(t, f.app), f.taskID, f.repoID)
}

func (f *hostFixture) start(t *testing.T, name string) {
	t.Helper()
	if _, err := f.app.W.AdeTask.StartRun(ctx, adewire.StartRunArgs{TaskID: f.taskID, BranchNames: map[string]string{f.branch(t).ID: name}}); err != nil {
		t.Fatalf("StartRun: %v", err)
	}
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

// A host task is seeded into the host, prepared there, and its agent runs there with the host's
// folder and the host ops prompt; the desktop keeps no copy of any of it, and the features a host
// task lacks answer with the named refusal.
func TestHostTask(t *testing.T) {
	gate := filepath.Join(t.TempDir(), "gate")
	t.Cleanup(func() { _ = os.WriteFile(gate, nil, 0o644) })
	f := newHostFixture(t, []fakeagent.Action{{
		TaskFiles: map[string]string{"notes/from-host.md": "Written in the host."},
		WaitFile:  gate, Name: "done",
	}}, "pwd > host-prepare.txt")
	app := f.app

	f.start(t, "feat/host-work")
	waitRun(t, app, f.taskID, "one", "running")
	wt := f.worktree("feat/host-work")

	t.Run("seed and prepare", func(t *testing.T) {
		sb := f.branch(t)
		log := logText(t, app, "setup", sb.ID)
		if !strings.Contains(log, "host: main at ") {
			t.Fatalf("setup log lacks the seed steps:\n%s", log)
		}
		raw, err := os.ReadFile(filepath.Join(wt, "host-prepare.txt"))
		if err != nil || strings.TrimSpace(string(raw)) != wt {
			t.Fatalf("prepare marker = %q, %v, want the host worktree %s", raw, err, wt)
		}
		if _, err := os.Stat(filepath.Join(app.Work, "api", "host-prepare.txt")); err == nil {
			t.Fatal("the prepare script ran in the desktop's clone")
		}
	})

	t.Run("agent in the host", func(t *testing.T) {
		if cwd := agentCall(t, app, "cwd"); cwd != wt {
			t.Fatalf("agent cwd = %q, want the host worktree %q", cwd, wt)
		}
		// The run's files are copies in the host.
		args := strings.Split(agentCall(t, app, "args"), "\n")
		i := slices.Index(args, "--mcp-config")
		if i < 0 || !strings.HasPrefix(args[i+1], app.HostWork()) {
			t.Fatalf("agent MCP config is not a host copy: %q", args)
		}
		prompt := agentCall(t, app, "prompt")
		if !strings.Contains(prompt, `You run inside the Docker host "flow-host"`) || !strings.Contains(prompt, "kira-git push") {
			t.Fatalf("agent prompt lacks the host ops text:\n%s", prompt)
		}
		if !strings.Contains(prompt, filepath.Join(app.HostWork(), "tasks", f.taskID)) {
			t.Fatalf("agent prompt names no task folder in the host:\n%s", prompt)
		}
	})

	t.Run("task folder in the host", func(t *testing.T) {
		folder := filepath.Join(app.HostWork(), "tasks", f.taskID)
		testx.WaitUntil(t, waitFor, func() bool { _, err := os.Stat(filepath.Join(folder, "state.yaml")); return err == nil })
		if _, err := os.Stat(filepath.Join(app.SpaceHome, "tasks", f.taskID)); err == nil {
			t.Fatal("the desktop made a task folder for a host task")
		}
		// The agent's note, written while its run is held, reaches the chain through the follow.
		testx.WaitUntil(t, waitFor, func() bool {
			return slices.Contains(dfHandoverBodies(t, app, f.taskID), "note: Written in the host.")
		})
		_, err := app.W.AdeTask.DetailsFolder(ctx, adewire.DiskChangesArgs{TaskID: f.taskID})
		wantErr(t, err, notOnHostText("Opening the task folder"))
	})

	t.Run("refusals", func(t *testing.T) {
		sb := f.branch(t)
		_, err := app.W.AdeTask.RebasePreview(ctx, adewire.OntoArgs{BranchID: sb.ID})
		wantErr(t, err, notOnHostText("Rebase"))
		_, err = app.W.AdeBoard.ClaimWorktree(ctx, sb.ID, "script")
		wantErr(t, err, notOnHostText("Script runs"))
		_, err = app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Kind: "orchestrator", Title: "Plan", CodeRepoIDs: []string{f.repoID}, HostID: f.hostID})
		wantErr(t, err, notOnHostText("Orchestrator tasks"))
		_, err = app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Lost", CodeRepoIDs: []string{f.repoID}, HostID: "nope"})
		wantErr(t, err, "nope")
	})

	if err := os.WriteFile(gate, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	done := waitRun(t, app, f.taskID, "one", "done")
	if done.Outcome == nil || done.Outcome.Source != "agent" {
		t.Fatalf("run = %+v, want done by the agent's own finish_step through the host's proxy", done)
	}
}

// Stop all of a host counts and ends the host runner's work and leaves the desktop's own runner
// alone; the fleet reports the host's held work and follows a quit's stop mode.
func TestHostStopAll(t *testing.T) {
	gate := filepath.Join(t.TempDir(), "gate")
	t.Cleanup(func() { _ = os.WriteFile(gate, nil, 0o644) })
	f := newHostFixture(t, []fakeagent.Action{{WaitFile: gate, Name: "done"}}, "")
	app := f.app
	f.start(t, "feat/host-stop")
	run := waitRun(t, app, f.taskID, "one", "running")
	testx.WaitUntil(t, waitFor, func() bool { return agentCall(t, app, "pid") != "" })
	pid := atoi(t, agentCall(t, app, "pid"))

	fleet := app.W.AgentFleet
	var held []bool
	testx.WaitUntil(t, waitFor, func() bool {
		held = held[:0]
		for _, it := range fleet.Held() {
			if it.Host == f.hostID && it.Kind == proto.TagRun && it.Owner == run.ID {
				held = append(held, fleet.Keeps(it))
			}
		}
		return len(held) == 1
	})
	if !held[0] {
		t.Fatal("a quit that keeps work would end the host's headless run")
	}
	linked := false
	for _, l := range fleet.Links(ctx) {
		linked = linked || l.Host == f.hostID
	}
	if !linked {
		t.Fatal("the fleet lists no link to the running host")
	}

	sum, err := app.W.WorkSvc.Live(ctx, bridge.WorkHostArgs{Host: f.hostID})
	if err != nil || sum.Runs != 1 || sum.Total() != 1 || len(sum.Hosts) != 1 || sum.Hosts[0].Host != f.hostID {
		t.Fatalf("live in the host = %+v, %v, want its one run", sum, err)
	}
	if all, err := app.W.WorkSvc.Live(ctx, bridge.WorkHostArgs{}); err != nil || all.Runs != 1 {
		t.Fatalf("live everywhere = %+v, %v, want the host's run counted once", all, err)
	}

	if err := app.W.WorkSvc.StopAll(ctx, bridge.WorkHostArgs{Host: f.hostID}); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { return syscall.Kill(pid, 0) != nil })
	// The host's stop goes through the board's user stop, as local work's does.
	ended := waitRun(t, app, f.taskID, "one", "stuck")
	if ended.Note != "stopped by you" {
		t.Fatalf("run after the host's Stop all = %+v, want a stop by the user", ended)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		s, err := app.W.WorkSvc.Live(ctx, bridge.WorkHostArgs{Host: f.hostID})
		return err == nil && s.Total() == 0
	})

	fleet.SetStopping()
	h, err := fleet.For(ctx, f.hostID)
	if err != nil {
		t.Fatal(err)
	}
	if !h.Stopping() {
		t.Fatal("SetStopping left the host detaching its sessions")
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

// A host task's run the host runner cannot take is refused with a named error, never started on
// this machine with the host's paths.
func TestHostTaskNeverRunsLocally(t *testing.T) {
	t.Run("smart step", func(t *testing.T) {
		f := newHostFixture(t, []fakeagent.Action{{Name: "done"}}, "")
		_, err := f.app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{
			Name: "smart", Kind: scripts.KindSmart, Command: "Look around.", Color: "blue",
			Smart: &scripts.Smart{Model: "opus", MaxBudgetUSD: 0.5, Timeout: "5m", Tools: []string{"Read"}}, UseAdeDir: true,
		}})
		if err != nil {
			t.Fatal(err)
		}
		saveWorkflow(t, f.app, "flow", flowYAML("flow", smartStepYAML("smart", "")))
		f.start(t, "feat/host-smart")
		run := waitRun(t, f.app, f.taskID, "s1", "failed", "stuck", "done")
		if run.State != "failed" || !strings.Contains(run.Note, notOnHostText("A smart step")) {
			t.Fatalf("run = %+v, want failed with the named refusal", run)
		}
		if files, _ := filepath.Glob(filepath.Join(f.app.FakeDir, "*-1.cwd")); len(files) > 0 {
			t.Fatal("the agent started")
		}
	})

	t.Run("oversized prompt", func(t *testing.T) {
		f := newHostFixture(t, []fakeagent.Action{{Name: "done"}}, "")
		big := strings.Repeat("x", 600<<10)
		saveWorkflow(t, f.app, "flow", flowYAML("flow", strings.Replace(agentStep("one", ""), "work on {branch} in {repo}", big, 1)))
		f.start(t, "feat/host-big")
		run := waitRun(t, f.app, f.taskID, "one", "failed", "stuck", "done")
		if run.State != "failed" || !strings.Contains(run.Note, notOnHostText("A step prompt over 512 KiB")) {
			t.Fatalf("run = %+v, want failed with the named refusal", run)
		}
	})
}

// A branch only the remote has is seeded into the host with its commits, not from main.
func TestHostTaskRemoteOnlyBranch(t *testing.T) {
	f := newHostFixture(t, []fakeagent.Action{{Name: "done"}}, "")
	clone := filepath.Join(f.app.Work, "api")
	git := func(args ...string) string { return gitOut(t, clone, args...) }
	git("switch", "-q", "-c", "feat/remote-only")
	if err := os.WriteFile(filepath.Join(clone, "remote.txt"), []byte("remote\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	git("add", "remote.txt")
	git("commit", "-q", "-m", "remote work")
	want := git("rev-parse", "HEAD")
	git("push", "-q", "origin", "feat/remote-only")
	git("switch", "-q", "-")
	git("branch", "-q", "-D", "feat/remote-only")

	if _, err := f.app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: f.branch(t).ID, Name: "feat/remote-only", Existing: true}); err != nil {
		t.Fatalf("SetTaskBranch: %v", err)
	}
	if _, err := f.app.W.AdeTask.StartRun(ctx, adewire.StartRunArgs{TaskID: f.taskID}); err != nil {
		t.Fatalf("StartRun: %v", err)
	}
	waitRun(t, f.app, f.taskID, "one", "running", "done")
	if got := gitOut(t, f.worktree("feat/remote-only"), "rev-parse", "HEAD"); got != want {
		t.Fatalf("host branch at %s, want the remote branch tip %s", got, want)
	}
}
