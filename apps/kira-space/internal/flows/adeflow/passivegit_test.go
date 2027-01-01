package adeflow

import (
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/internal/flowtest"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/harness"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Git moves task rows with no tool call from the agent: plain git in a worktree, as a Bash call
// runs it. Contract ade-passive-git: tests/ui/ade-v2-passive-git.spec.ts and
// tests/mobile/passive-git.spec.ts read it.

const passiveScenario = "ade-passive-git"

var passiveMask = flowtest.Mask("id", "taskId", "branchId", "codeRepoId", "worktree", "addedAt", "tip", "remoteTip", "setup", "createdAt", "expiresAt", "session", "at", "seenAt", "lastCommitAt", "mergedAt")

type passiveFixture struct {
	app  *wireapp.App
	repo *rig.Repo
	bare *rig.Bare
	rec  string
}

// newPassiveFixture is an imported clone "api" whose origin reads as a forge and pushes to a bare.
func newPassiveFixture(t *testing.T, forge *fakehost.Forge) *passiveFixture {
	t.Helper()
	app := newApp(t, wireapp.WithGitHost(forge), wireapp.WithoutGh(), wireapp.WithTrackerGrace(time.Second))
	repo, bare := cloneWithMain(app, filepath.Join(app.Work, "api"))
	gitOut(t, repo.Dir, "remote", "set-url", "origin", "https://forge.test/acme/api.git")
	gitOut(t, repo.Dir, "remote", "set-url", "--push", "origin", bare.Dir)
	return &passiveFixture{app: app, repo: repo, bare: bare, rec: importRepo(t, app, repo.Dir).ID}
}

// open reads the board the way the window does, which opens the repos of its tasks and starts
// their watchers.
func (f *passiveFixture) open(t *testing.T) {
	t.Helper()
	board(t, f.app)
	if _, err := f.app.W.AdeTask.ChangeRequests(ctx); err != nil {
		t.Fatal(err)
	}
}

func (f *passiveFixture) rowNamed(t *testing.T, taskID, name string) (adewire.Branch, bool) {
	t.Helper()
	for _, br := range branchesOf(t, f.app, taskID) {
		if br.Name == name {
			return br, true
		}
	}
	return adewire.Branch{}, false
}

func (f *passiveFixture) waitRow(t *testing.T, taskID, name string, ok func(adewire.Branch) bool) adewire.Branch {
	t.Helper()
	var got adewire.Branch
	testx.WaitUntil(t, waitFor, func() bool {
		br, found := f.rowNamed(t, taskID, name)
		got = br
		return found && ok(br)
	})
	return got
}

func (f *passiveFixture) addWorktree(t *testing.T, path, branch, from string) {
	t.Helper()
	gitWorktreeAdd(t, f.repo.Dir, path, branch, from)
}

func pushEvents(t *testing.T, app *wireapp.App, taskID string) []adewire.TimelineEvent {
	t.Helper()
	tl, err := app.W.AdeTask.Timeline(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatal(err)
	}
	var out []adewire.TimelineEvent
	for _, e := range tl.Events {
		if e.Kind == adewire.EventPush {
			out = append(out, e)
		}
	}
	return out
}

// A worktree in the task's folder is adopted, a push is recorded once and refreshes the change
// request, and a fetch records nothing.
func TestPassiveGitBranchPushPR(t *testing.T) {
	forge := fakehost.New()
	f := newPassiveFixture(t, forge)
	task := createTask(t, f.app, "Passive git", f.rec)
	root := taskWorktreeRoot(f.app.Home, task.ID)
	f.open(t)

	wt := filepath.Join(root, "feat-x", "api")
	f.addWorktree(t, wt, "feat/x", "main")
	row := f.waitRow(t, task.ID, "feat/x", func(b adewire.Branch) bool { return b.Worktree == wt })
	if row.BaseInferred || row.RemoteTip != "" {
		t.Fatalf("row = %+v, want main as base and no remote tip", row)
	}

	commitIn(t, wt, "a.txt")
	forge.AddChangeRequest(githost.ChangeRequest{
		Number: 9, Title: "Passive git", State: "open", HeadRef: "feat/x", HeadOwner: "acme", BaseRef: "main",
		URL: "https://forge.test/acme/api/pull/9", UpdatedAt: time.Now().UnixMilli(),
	})
	gitOut(t, wt, "push", "-q", "origin", "feat/x")
	tip := gitOut(t, wt, "rev-parse", "HEAD")
	pushed := f.waitRow(t, task.ID, "feat/x", func(b adewire.Branch) bool { return b.RemoteTip == tip })
	testx.WaitUntil(t, waitFor, func() bool { return len(pushEvents(t, f.app, task.ID)) == 1 })
	ev := pushEvents(t, f.app, task.ID)[0]
	if ev.BranchID != pushed.ID || ev.Branch != "feat/x" || ev.Target != "origin/feat/x" {
		t.Fatalf("push event = %+v, want feat/x to origin/feat/x", ev)
	}
	var cr adewire.ChangeRequest
	testx.WaitUntil(t, waitFor, func() bool {
		prs, err := f.app.W.AdeTask.ChangeRequests(ctx)
		cr = prs.Branches[pushed.ID]
		return err == nil && cr.Number == 9
	})
	f.app.Contract(t, passiveScenario, "AdeTaskService.ChangeRequests#pushed", cr, passiveMask)
	f.app.Contract(t, passiveScenario, "AdeTaskService.Board#pushed", []adewire.Branch{pushed}, passiveMask)

	// A fetch moves the remote ref without a push from here: no second event.
	f.bare.Git("update-ref", "refs/heads/feat/x", f.bare.Git("rev-parse", "main"))
	gitOut(t, f.repo.Dir, "fetch", "-q", f.bare.Dir, "+refs/heads/*:refs/remotes/origin/*")
	f.waitRow(t, task.ID, "feat/x", func(b adewire.Branch) bool { return b.RemoteTip != "" && b.RemoteTip != tip })
	if n := len(pushEvents(t, f.app, task.ID)); n != 1 {
		t.Fatalf("push events after a fetch = %d, want 1", n)
	}
}

// Commits another person pushes to the branch's remote ref show as upstream commits the local
// branch lacks, with no push event.
func TestPassiveGitRemoteCommits(t *testing.T) {
	f := newPassiveFixture(t, fakehost.New())
	task := createTask(t, f.app, "Remote commits", f.rec)
	f.open(t)

	wt := filepath.Join(taskWorktreeRoot(f.app.Home, task.ID), "feat-x", "api")
	f.addWorktree(t, wt, "feat/x", "main")
	f.waitRow(t, task.ID, "feat/x", func(b adewire.Branch) bool { return b.Worktree == wt })
	commitIn(t, wt, "a.txt")
	gitOut(t, wt, "push", "-q", "origin", "feat/x")
	f.waitRow(t, task.ID, "feat/x", func(b adewire.Branch) bool { return b.RemoteTip != "" })
	testx.WaitUntil(t, waitFor, func() bool { return len(pushEvents(t, f.app, task.ID)) == 1 })

	other := f.bare.Clone(filepath.Join(t.TempDir(), "other"))
	gitOut(t, other.Dir, "checkout", "-q", "feat/x")
	commitIn(t, other.Dir, "b.txt")
	gitOut(t, other.Dir, "push", "-q", "origin", "feat/x")
	gitOut(t, f.repo.Dir, "fetch", "-q", f.bare.Dir, "+refs/heads/*:refs/remotes/origin/*")

	row := f.waitRow(t, task.ID, "feat/x", func(b adewire.Branch) bool { return b.UpstreamBehind == 1 })
	if !strings.HasSuffix(row.Upstream, "origin/feat/x") || row.UpstreamAhead != 0 {
		t.Fatalf("row = %+v, want one commit behind origin/feat/x and none ahead", row)
	}
	if n := len(pushEvents(t, f.app, task.ID)); n != 1 {
		t.Fatalf("push events = %d, want only the local push", n)
	}
	f.app.Contract(t, passiveScenario, "AdeTaskService.Board#remoteAhead", []adewire.Branch{row}, passiveMask)
}

// A push made before the pass that adopts the row still records and refreshes the change request.
func TestPassiveGitPushInAdoptionWindow(t *testing.T) {
	forge := fakehost.New()
	f := newPassiveFixture(t, forge)
	task := createTask(t, f.app, "Passive git", f.rec)
	root := taskWorktreeRoot(f.app.Home, task.ID)
	f.open(t)
	// A first pass seeds the repo, so a later one records.
	warm := filepath.Join(root, "warm", "api")
	f.addWorktree(t, warm, "feat/warm", "main")
	f.waitRow(t, task.ID, "feat/warm", func(b adewire.Branch) bool { return b.Worktree == warm })

	wt := filepath.Join(root, "feat-y", "api")
	f.addWorktree(t, wt, "feat/y", "main")
	commitIn(t, wt, "a.txt")
	gitOut(t, wt, "push", "-q", "origin", "feat/y")
	f.waitRow(t, task.ID, "feat/y", func(b adewire.Branch) bool { return b.Worktree == wt })
	testx.WaitUntil(t, waitFor, func() bool { return len(pushEvents(t, f.app, task.ID)) == 1 })
}

// Adopting a branch that already sits at its remote tip records no push; the remote ref was
// there before the pass saw the row.
func TestPassiveGitAdoptedRemoteBranchRecordsNoPush(t *testing.T) {
	f := newPassiveFixture(t, fakehost.New())
	task := createTask(t, f.app, "Passive git", f.rec)
	root := taskWorktreeRoot(f.app.Home, task.ID)
	f.open(t)
	warm := filepath.Join(root, "warm", "api")
	f.addWorktree(t, warm, "feat/warm", "main")
	f.waitRow(t, task.ID, "feat/warm", func(b adewire.Branch) bool { return b.Worktree == warm })

	// The branch reaches the remote and the clone fetches it; a later pass sees the ref.
	gitOut(t, f.repo.Dir, "push", "-q", "origin", "main:refs/heads/feat/z")
	gitOut(t, f.repo.Dir, "fetch", "-q", f.bare.Dir, "+refs/heads/*:refs/remotes/origin/*")
	next := filepath.Join(root, "next", "api")
	f.addWorktree(t, next, "feat/next", "main")
	f.waitRow(t, task.ID, "feat/next", func(b adewire.Branch) bool { return b.Worktree == next })

	wt := filepath.Join(root, "z", "api")
	gitOut(t, f.repo.Dir, "worktree", "add", "-q", wt, "feat/z")
	row := f.waitRow(t, task.ID, "feat/z", func(b adewire.Branch) bool { return b.Worktree == wt })
	time.Sleep(2 * time.Second)
	if n := len(pushEvents(t, f.app, task.ID)); n != 0 {
		t.Fatalf("push events after adopting %s = %d, want 0", row.Name, n)
	}
}

// A pass that attaches one worktree keeps its decision to leave another alone: the next pass,
// with the agent's task strong, must not take the person's worktree.
func TestPassiveGitLeftAloneSurvivesLaterAttach(t *testing.T) {
	f := newPassiveFixture(t, fakehost.New())
	createTask(t, f.app, "Idle", f.rec)
	f.open(t)
	mine := filepath.Join(f.app.Work, "mine", "api")
	f.addWorktree(t, mine, "feat/mine", "main")
	time.Sleep(2 * time.Second)

	task, l := f.app.StartAgent(t, "Solo", f.rec, "feat/solo")
	waitSession(t, f.app, l.SessionID, "running")
	agentEvent(t, f.app, testseam.AgentEventArgs{TerminalID: l.TerminalID, Event: harness.EventToolStart, ToolName: "Bash", ToolUseID: "u1", Cwd: f.repo.Dir})
	own := filepath.Join(taskWorktreeRoot(f.app.Home, task.ID), "second", "api")
	f.addWorktree(t, own, "feat/second", "main")
	f.waitRow(t, task.ID, "feat/second", func(b adewire.Branch) bool { return b.Worktree == own })

	agentEvent(t, f.app, testseam.AgentEventArgs{TerminalID: l.TerminalID, Event: harness.EventToolEnd, ToolName: "Bash", ToolUseID: "u1", Cwd: f.repo.Dir})
	time.Sleep(2 * time.Second)
	if _, ok := f.rowNamed(t, task.ID, "feat/mine"); ok || len(board(t, f.app).Unattached) != 0 {
		t.Fatalf("a person's own worktree was taken: unattached %+v", board(t, f.app).Unattached)
	}
}

// The path rule, the inferred base, and the strong and ambiguous cases.
func TestPassiveGitWorktreePlacement(t *testing.T) {
	t.Run("a worktree stacked on another row infers its base", func(t *testing.T) {
		f := newPassiveFixture(t, fakehost.New())
		task := createTask(t, f.app, "Stack", f.rec)
		root := taskWorktreeRoot(f.app.Home, task.ID)
		f.open(t)
		parent := filepath.Join(root, "parent", "api")
		f.addWorktree(t, parent, "feat/parent", "main")
		commitIn(t, parent, "p.txt")
		f.waitRow(t, task.ID, "feat/parent", func(b adewire.Branch) bool { return b.Worktree == parent })
		child := filepath.Join(root, "child", "api")
		f.addWorktree(t, child, "feat/child", "feat/parent")
		commitIn(t, child, "c.txt")
		row := f.waitRow(t, task.ID, "feat/child", func(b adewire.Branch) bool { return b.Worktree == child })
		if row.Base != "feat/parent" || !row.BaseInferred {
			t.Fatalf("child = base %q inferred %v, want feat/parent inferred", row.Base, row.BaseInferred)
		}
		f.app.Contract(t, passiveScenario, "AdeTaskService.Board#inferred", []adewire.Branch{row}, passiveMask)
	})

	// startShell starts a task's agent and has it begin a shell tool call in the repo.
	startShell := func(t *testing.T, f *passiveFixture, title, branch string) adewire.Task {
		t.Helper()
		task, l := f.app.StartAgent(t, title, f.rec, branch)
		waitSession(t, f.app, l.SessionID, "running")
		agentEvent(t, f.app, testseam.AgentEventArgs{TerminalID: l.TerminalID, Event: harness.EventToolStart, ToolName: "Bash", ToolUseID: "u1", Cwd: f.repo.Dir})
		return task
	}

	t.Run("one task running a shell takes a worktree outside its folder", func(t *testing.T) {
		f := newPassiveFixture(t, fakehost.New())
		task := startShell(t, f, "Solo", "feat/solo")
		wt := filepath.Join(f.app.Work, "elsewhere", "api")
		f.addWorktree(t, wt, "feat/found", "main")
		f.waitRow(t, task.ID, "feat/found", func(b adewire.Branch) bool { return b.Worktree == wt })
		if got := board(t, f.app).Unattached; len(got) != 0 {
			t.Fatalf("unattached = %+v, want none", got)
		}
	})

	t.Run("two tasks running a shell leave it unattached until one is chosen", func(t *testing.T) {
		f := newPassiveFixture(t, fakehost.New())
		t1 := startShell(t, f, "First", "feat/one")
		t2 := startShell(t, f, "Second", "feat/two")
		wt := filepath.Join(f.app.Work, "elsewhere", "api")
		f.addWorktree(t, wt, "feat/found", "main")
		var un adewire.UnattachedWorktree
		testx.WaitUntil(t, waitFor, func() bool {
			got := board(t, f.app).Unattached
			if len(got) != 1 {
				return false
			}
			un = got[0]
			return true
		})
		want := []string{t1.ID, t2.ID}
		slices.Sort(want)
		got := slices.Clone(un.Candidates)
		slices.Sort(got)
		if !slices.Equal(got, want) || un.Branch != "feat/found" || un.Path != wt {
			t.Fatalf("unattached = %+v, want feat/found at %s for %v", un, wt, want)
		}
		f.app.Contract(t, passiveScenario, "AdeTaskService.Board#unattached", board(t, f.app).Unattached, passiveMask)

		if err := f.app.W.AdeTask.AttachWorktree(ctx, adewire.AttachWorktreeArgs{TaskID: t2.ID, CodeRepoID: f.rec, Path: wt}); err != nil {
			t.Fatal(err)
		}
		f.waitRow(t, t2.ID, "feat/found", func(b adewire.Branch) bool { return b.Worktree == wt })
		if got := board(t, f.app).Unattached; len(got) != 0 {
			t.Fatalf("unattached after attach = %+v, want none", got)
		}
		if _, ok := f.rowNamed(t, t1.ID, "feat/found"); ok {
			t.Fatal("the other task got the row too")
		}
	})

	t.Run("a worktree nobody was working beside is left alone", func(t *testing.T) {
		f := newPassiveFixture(t, fakehost.New())
		task := createTask(t, f.app, "Idle", f.rec)
		wt := filepath.Join(f.app.Work, "mine", "api")
		f.addWorktree(t, wt, "feat/mine", "main")
		time.Sleep(2 * time.Second)
		if _, ok := f.rowNamed(t, task.ID, "feat/mine"); ok || len(board(t, f.app).Unattached) != 0 {
			t.Fatalf("a person's own worktree was taken: unattached %+v", board(t, f.app).Unattached)
		}
	})
}

// A Bash switch or rename in a task's worktree moves its row with no tool call. Contract
// ade-git-exec: tests/ui/ade-v2-git-exec.spec.ts reads Board#followed and Board#renamed.
func TestPassiveBranchFollow(t *testing.T) {
	f := newPassiveFixture(t, fakehost.New())
	task := createTask(t, f.app, "Fix login", f.rec)
	root := taskWorktreeRoot(f.app.Home, task.ID)
	f.open(t)

	wt := filepath.Join(root, "feat-login", "api")
	f.addWorktree(t, wt, "feat/login", "main")
	first := f.waitRow(t, task.ID, "feat/login", func(b adewire.Branch) bool { return b.Worktree == wt })

	gitOut(t, wt, "switch", "-q", "-c", "feat/login-2")
	row := f.waitRow(t, task.ID, "feat/login-2", func(b adewire.Branch) bool { return b.Worktree == wt && b.Detached == nil })
	if row.ID != first.ID {
		t.Fatalf("switch made row %s, want the row %s moved", row.ID, first.ID)
	}
	f.app.Contract(t, gitScenario, "AdeTaskService.Board#followed", []adewire.Branch{row}, adoptMask)

	gitOut(t, wt, "branch", "-m", "feat/login-3")
	row = f.waitRow(t, task.ID, "feat/login-3", func(b adewire.Branch) bool { return b.Worktree == wt && b.Detached == nil })
	if row.ID != first.ID {
		t.Fatalf("rename made row %s, want the row %s renamed", row.ID, first.ID)
	}
	f.app.Contract(t, gitScenario, "AdeTaskService.Board#renamed", []adewire.Branch{row}, adoptMask)
}

// agentEvent feeds the tracker one hook event.
func agentEvent(t *testing.T, app *wireapp.App, ev testseam.AgentEventArgs) {
	t.Helper()
	if err := app.Test.AgentEvent(ctx, ev); err != nil {
		t.Fatalf("AgentEvent: %v", err)
	}
}
