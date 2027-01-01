package adeflow_test

import (
	"fmt"
	"os/exec"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentsandbox"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// fakeSandbox reads and drives the backend's fake enforcer.
type fakeSandbox struct {
	t   *testing.T
	app *wireapp.App
}

func (f fakeSandbox) state() testseam.SandboxResult {
	f.t.Helper()
	res, err := f.app.Test.Sandbox(ctx)
	if err != nil {
		f.t.Fatalf("Sandbox: %v", err)
	}
	return res
}

func (f fakeSandbox) Policies() []agentsandbox.Policy { return f.state().Policies }

func (f fakeSandbox) WatchedRun() string { return f.state().WatchedRun }

// Inject reports a denial on a watched run; false when the run is not watched.
func (f fakeSandbox) Inject(runID, op, target string) bool {
	f.t.Helper()
	res, err := f.app.Test.InjectDenial(ctx, testseam.InjectDenialArgs{RunID: runID, Op: op, Target: target})
	if err != nil {
		f.t.Fatalf("InjectDenial: %v", err)
	}
	return res.Watched
}

// spawnUnderSandbox starts a helper agent in the task's worktree and returns its session and the
// policy the fake enforcer prepared for it.
func spawnUnderSandbox(t *testing.T, f *supFixture, fake fakeSandbox, name string) (adewire.Session, agentsandbox.Policy) {
	t.Helper()
	wt := branchOf(t, board(t, f.app), f.task.ID, f.repoID).Worktree
	before := f.openedCount()
	if _, err := tools(t, f.app).LaunchAgent(ctx, f.orch, agentmcp.LaunchAgentArgs{Name: name, Worktree: wt, Prompt: "work"}); err != nil {
		t.Fatalf("agent.spawn %s: %v", name, err)
	}
	f.mu.Lock()
	term := f.opened[len(f.opened)-1]
	f.mu.Unlock()
	if f.openedCount() != before+1 {
		t.Fatalf("spawn opened %d windows, want 1", f.openedCount()-before)
	}
	res, err := f.app.W.AdeTask.Sessions(ctx)
	if err != nil {
		t.Fatal(err)
	}
	for _, s := range res.Sessions {
		if s.TerminalID == term {
			for _, p := range fake.Policies() {
				if p.RunID == s.ID {
					return s, p
				}
			}
			t.Fatalf("no policy prepared for session %s", s.ID)
		}
	}
	t.Fatalf("no session on terminal %s", term)
	return adewire.Session{}, agentsandbox.Policy{}
}

// A sandboxed agent works freely inside the places the owner's choice implies: the task folder and
// the task's worktree root, with git writes into the repo; Kira's derived files stay read-only.
func TestSandboxedWorktreeCommit(t *testing.T) {
	f := newSupFixture(t, []fakeagent.Action{{WaitFile: filepath.Join(t.TempDir(), "never")}}, enforcedSandbox())
	fake := fakeSandbox{t, f.app}
	f.start(t)
	sd := adewire.LaunchSandbox{Access: adewire.SandboxWrite}
	if _, err := f.app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: f.task.ID, Patch: adewire.TaskPatch{Sandbox: &sd}}); err != nil {
		t.Fatalf("UpdateTask sandbox: %v", err)
	}
	web := addSecondRepo(t, f)
	root := filepath.Join(board(t, f.app).WorktreeBasePath, f.task.ID)
	claude(f.app, map[string][]fakeagent.Action{"*": {{Sh: fmt.Sprintf(
		"git worktree add -q %[1]s/w -b feat/w && git -C %[1]s/w -c user.name=t -c user.email=t@t commit -q --allow-empty -m w", root)}}})

	sess, pol := spawnUnderSandbox(t, f, fake, "writer")
	waitSession(t, f.app, sess.ID, "stopped")

	realRoot, err := filepath.EvalSymlinks(root)
	if err != nil {
		t.Fatal(err)
	}
	if !slices.Contains(pol.Allow, realRoot) {
		t.Fatalf("allow = %v, want the task worktree root %s", pol.Allow, realRoot)
	}
	repoDir, err := filepath.EvalSymlinks(filepath.Join(f.app.Work, "api"))
	if err != nil {
		t.Fatal(err)
	}
	if !slices.Contains(pol.GitCommon, filepath.Join(repoDir, ".git")) {
		t.Fatalf("git common = %v, want the repo's git dir", pol.GitCommon)
	}
	webDir, err := filepath.EvalSymlinks(web)
	if err != nil {
		t.Fatal(err)
	}
	if !slices.Contains(pol.GitCommon, filepath.Join(webDir, ".git")) {
		t.Fatalf("git common = %v, want the second repo's git dir too", pol.GitCommon)
	}
	for _, name := range []string{"README.md", "state.yaml"} {
		if !slices.ContainsFunc(pol.DenyWrite, func(p string) bool { return filepath.Base(p) == name }) {
			t.Fatalf("deny write = %v, want %s", pol.DenyWrite, name)
		}
	}
	if len(pol.Allow) != 2 {
		t.Fatalf("allow = %v, want the task folder and the worktree root", pol.Allow)
	}
	out, err := exec.Command("git", "-C", repoDir, "log", "-1", "--format=%s", "feat/w").CombinedOutput()
	if err != nil || strings.TrimSpace(string(out)) != "w" {
		t.Fatalf("commit on feat/w = %q, %v, want w", out, err)
	}
}

// addSecondRepo puts a second repo on the supervised task and returns its root.
func addSecondRepo(t *testing.T, f *supFixture) string {
	t.Helper()
	repo, _ := cloneWithMain(f.app, filepath.Join(f.app.Work, "web"))
	rec := importRepo(t, f.app, repo.Dir)
	if _, err := f.app.W.AdeTask.AddTaskRepo(ctx, adewire.AddTaskRepoArgs{TaskID: f.task.ID, CodeRepoID: rec.ID}); err != nil {
		t.Fatalf("AddTaskRepo: %v", err)
	}
	return repo.Dir
}

// Read access opens no git dir for writing: the task worktree folder is only readable.
func TestSandboxReadOnlyGitClosed(t *testing.T) {
	f := newSupFixture(t, []fakeagent.Action{{WaitFile: filepath.Join(t.TempDir(), "never")}}, enforcedSandbox())
	fake := fakeSandbox{t, f.app}
	f.start(t)
	sd := adewire.LaunchSandbox{Access: adewire.SandboxRead}
	if _, err := f.app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: f.task.ID, Patch: adewire.TaskPatch{Sandbox: &sd}}); err != nil {
		t.Fatalf("UpdateTask sandbox: %v", err)
	}
	addSecondRepo(t, f)
	_, pol := spawnUnderSandbox(t, f, fake, "reader")
	if len(pol.GitCommon) != 0 || len(pol.Write) != 0 {
		t.Fatalf("read access policy writes: git common %v, write %v", pol.GitCommon, pol.Write)
	}
	if len(pol.Allow) != 1 {
		t.Fatalf("allow = %v, want only the task folder", pol.Allow)
	}
}

// The owner's network allowlist reaches the policy; a refusal becomes a timeline event and a wait
// until the owner acknowledges it.
func TestSandboxNetworkAllowlist(t *testing.T) {
	f := newSupFixture(t, []fakeagent.Action{{WaitFile: filepath.Join(t.TempDir(), "never")}}, enforcedSandbox())
	fake := fakeSandbox{t, f.app}
	f.start(t)
	sd := adewire.LaunchSandbox{
		Access: adewire.SandboxWrite, Network: adewire.SandboxNetworkAllowlist, Hosts: []string{"example.com", "*.pkg.dev"},
	}
	args := adewire.UpdateTaskArgs{TaskID: f.task.ID, Patch: adewire.TaskPatch{Sandbox: &sd}}
	task, err := f.app.W.AdeTask.UpdateTask(ctx, args)
	if err != nil {
		t.Fatalf("UpdateTask sandbox: %v", err)
	}
	f.app.Contract(t, "ade-sandbox-network", "args:AdeTaskService.UpdateTask", args)
	f.app.Contract(t, "ade-sandbox-network", "Task#allowlist", task, krMask)
	f.app.Contract(t, "ade-sandbox-network", "Board#coverage", board(t, f.app).SandboxCoverage)

	_, pol := spawnUnderSandbox(t, f, fake, "helper")
	if pol.Network != agentsandbox.NetworkAllowlist || !slices.Equal(pol.Hosts, []string{"example.com", "*.pkg.dev"}) {
		t.Fatalf("policy network = %q %v, want the owner's allowlist", pol.Network, pol.Hosts)
	}

	var run string
	testx.WaitUntil(t, waitFor, func() bool { run = fake.WatchedRun(); return run != "" })
	if !fake.Inject(run, "network", "evil.test:443") {
		t.Fatal("denial not injected")
	}
	taskNow := func() adewire.Task {
		for _, tk := range board(t, f.app).Tasks {
			if tk.ID == f.task.ID {
				return tk
			}
		}
		return adewire.Task{}
	}
	denied := func() *adewire.SandboxDenial { return taskNow().SandboxDenial }
	testx.WaitUntil(t, waitFor, func() bool { return denied() != nil })
	f.app.Contract(t, "ade-sandbox-network", "Task#denied", taskNow(), krMask)
	if d := denied(); d.Op != "network" || d.Target != "evil.test:443" || d.SessionID != run {
		t.Fatalf("standing denial = %+v, want the network refusal of %s", d, run)
	}
	var ev adewire.TimelineEvent
	for _, e := range f.timeline(t).Events {
		if e.Kind == adewire.EventSandboxDenied {
			ev = e
		}
	}
	if ev.Actor.Role != "kira" || ev.Target != "evil.test:443" || ev.Actor.SessionID != run {
		t.Fatalf("denial event = %+v, want a kira event for the session", ev)
	}
	f.app.Contract(t, "ade-sandbox-network", "Timeline#denied", f.timeline(t), krMask)

	ack := adewire.AckSandboxDenialArgs{TaskID: f.task.ID}
	if err := f.app.W.AdeTask.AckSandboxDenial(ctx, ack); err != nil {
		t.Fatalf("AckSandboxDenial: %v", err)
	}
	if d := denied(); d != nil {
		t.Fatalf("denial after ack = %+v, want none", d)
	}
	f.app.Contract(t, "ade-sandbox-network", "args:AdeTaskService.AckSandboxDenial", ack)
	f.app.Contract(t, "ade-sandbox-network", "Task#acked", taskNow(), krMask)
}

// enforcedSandbox is a fake sandbox that reports itself as enforcing.
func enforcedSandbox() wireapp.Opt {
	return wireapp.WithSandbox(testopts.Sandbox{Mode: testopts.SandboxFake, Enforced: true})
}
