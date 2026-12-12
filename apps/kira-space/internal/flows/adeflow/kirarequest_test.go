package adeflow_test

import (
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/testx"
)

type rbFx struct {
	app    *flowharness.App
	repo   *flowharness.Repo
	repoID string
}

// newRbFx is an app with clone "api" holding pushed task branch feat/a with a worktree, and a main
// that moved on.
func newRbFx(t *testing.T, opts ...flowharness.Opt) (*rbFx, adewire.Task, adewire.Branch) {
	t.Helper()
	app := flowharness.New(t, opts...)
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	f := &rbFx{app: app, repo: repo, repoID: importRepo(t, app, repo.Dir).ID}
	repo.Git("checkout", "-q", "-b", "feat/a", "main")
	repo.Commit("work a", map[string]string{"a.txt": "a\n"})
	repo.Git("push", "-q", "origin", "feat/a")
	repo.Checkout("main")
	saveWorkflow(t, app, "flow", flowYAML("flow", agentStep("one", "")))
	added, err := app.W.AdeTask.AddExistingBranch(ctx, adewire.AddExistingBranchArgs{CodeRepoID: f.repoID, Name: "feat/a"})
	if err != nil {
		t.Fatalf("AddExistingBranch: %v", err)
	}
	f.advanceMain(t, "m1.txt", "m1\n")
	return f, added.Task, branchOf(t, board(t, app), added.Task.ID, f.repoID)
}

func (f *rbFx) advanceMain(t *testing.T, file, body string) {
	t.Helper()
	f.repo.Checkout("main")
	f.repo.Commit("main "+file, map[string]string{file: body})
	f.repo.Git("push", "-q", "origin", "main")
}

// waitBoardBehind waits until the board shows the branch n commits behind.
func (f *rbFx) waitBoardBehind(t *testing.T, taskID string, n int) {
	t.Helper()
	testx.WaitUntil(t, waitFor, func() bool { return f.branch(t, taskID).Behind == n })
}

func (f *rbFx) branch(t *testing.T, taskID string) adewire.Branch {
	t.Helper()
	return branchOf(t, board(t, f.app), taskID, f.repoID)
}

func (f *rbFx) ask(t *testing.T, br adewire.Branch, args adewire.AskArgs) adewire.AskResult {
	t.Helper()
	args.BranchID = br.ID
	if args.Request == "" {
		args.Request = adewire.RequestRebase
	}
	res, err := f.app.W.AdeTask.AskOrchestrator(ctx, args)
	if err != nil {
		t.Fatalf("AskOrchestrator: %v", err)
	}
	return res
}

// stackChild creates a task stacked on parent whose fake agent commits a file.
func (f *rbFx) stackChild(t *testing.T, parent adewire.Branch, name, file string) (adewire.Task, adewire.Branch) {
	t.Helper()
	task, err := f.app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{
		Title: name, CodeRepoIDs: []string{f.repoID}, WorkflowID: "flow",
		Bases: map[string]adewire.BaseChoice{f.repoID: {BranchID: parent.ID}},
	})
	if err != nil {
		t.Fatal(err)
	}
	row := f.branch(t, task.ID)
	claude(f.app, map[string][]fakeagent.Action{"*": {{Name: "done", Sh: "echo " + name + " > " + file + " && git add -A && git commit -q -m " + name}}})
	if _, err := f.app.W.AdeTask.StartRun(ctx, adewire.StartRunArgs{TaskID: task.ID, BranchNames: map[string]string{row.ID: "feat/" + name}}); err != nil {
		t.Fatal(err)
	}
	waitRun(t, f.app, task.ID, "one", "done")
	return task, f.branch(t, task.ID)
}

// tryGit runs git the way the orchestrator's own tools do, tolerating a failure.
func tryGit(dir string, args ...string) error {
	cmd := exec.Command("git", args...)
	cmd.Dir = dir
	return cmd.Run()
}

func requestEvents(t *testing.T, f *rbFx, taskID string) []adewire.TimelineEvent {
	t.Helper()
	tl, err := f.app.W.AdeTask.Timeline(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatal(err)
	}
	var out []adewire.TimelineEvent
	for _, ev := range tl.Events {
		if ev.Kind == adewire.EventMessage && ev.Request != "" {
			out = append(out, ev)
		}
	}
	return out
}

// A request queues for an absent orchestrator, shows as waiting, and is refused a second time.
func TestKiraRequestQueuesWithoutOrchestrator(t *testing.T) {
	f, task, br := newRbFx(t)
	f.waitBoardBehind(t, task.ID, 1)
	res := f.ask(t, br, adewire.AskArgs{})
	if res.Delivered || res.NoOp {
		t.Fatalf("ask = %+v, want a queued request", res)
	}
	evs := requestEvents(t, f, task.ID)
	if len(evs) != 1 || evs[0].Request != adewire.RequestRebase || evs[0].Branch != "feat/a" || evs[0].BranchID != br.ID || evs[0].To != "orchestrator" {
		t.Fatalf("request events = %+v, want one rebase request for feat/a", evs)
	}
	if !strings.Contains(evs[0].Text, "feat/a") || !strings.Contains(evs[0].Text, "origin/main") {
		t.Fatalf("request text = %q, want the branch and its base", evs[0].Text)
	}
	if o := taskOf(t, board(t, f.app), task.ID).Orchestrator; o.State != adewire.OrchestratorNone || o.Waiting != 1 {
		t.Fatalf("orchestrator = %+v, want none with 1 waiting", o)
	}
	if _, err := f.app.W.AdeTask.AskOrchestrator(ctx, adewire.AskArgs{BranchID: br.ID, Request: adewire.RequestRebase}); err == nil {
		t.Fatal("a second identical request was accepted")
	}
}

// Refusals leave every ref untouched and post nothing.
func TestKiraRequestRefusalsLeaveRefs(t *testing.T) {
	f, task, br := newRbFx(t)
	f.waitBoardBehind(t, task.ID, 1)
	commitIn(t, br.Worktree, "tracked.txt")
	gitOut(t, br.Worktree, "reset", "-q", "--soft", "HEAD~1")
	gitOut(t, br.Worktree, "add", "-A")
	refs := gitOut(t, f.repo.Dir, "for-each-ref", "--format=%(refname) %(objectname)")
	if _, err := f.app.W.AdeTask.AskOrchestrator(ctx, adewire.AskArgs{BranchID: br.ID, Request: adewire.RequestRebase}); err == nil {
		t.Fatal("a request for a dirty worktree was accepted")
	}
	if _, err := f.app.W.AdeTask.AskOrchestrator(ctx, adewire.AskArgs{BranchID: "no-such-branch", Request: adewire.RequestRebase}); err == nil {
		t.Fatal("a request for a missing branch was accepted")
	}
	if _, err := f.app.W.AdeTask.AskOrchestrator(ctx, adewire.AskArgs{BranchID: br.ID, Request: "merge"}); err == nil {
		t.Fatal("an unknown request kind was accepted")
	}
	if got := gitOut(t, f.repo.Dir, "for-each-ref", "--format=%(refname) %(objectname)"); got != refs {
		t.Fatalf("refs changed by refused requests:\n%s\nwas\n%s", got, refs)
	}
	if evs := requestEvents(t, f, task.ID); len(evs) != 0 {
		t.Fatalf("refused requests posted %+v", evs)
	}
}

// Stack of three, conflict in the middle: abort restores its pre-rebase tip and leaves other refs.
func TestKiraRequestStackConflictAbort(t *testing.T) {
	f, task, a := newRbFx(t)
	_, b := f.stackChild(t, a, "mid", "clash.txt")
	_, c := f.stackChild(t, b, "top", "top.txt")
	oldA, oldB, oldC := gitOut(t, a.Worktree, "rev-parse", "HEAD"), gitOut(t, b.Worktree, "rev-parse", "HEAD"), gitOut(t, c.Worktree, "rev-parse", "HEAD")
	f.advanceMain(t, "clash.txt", "from main\n")
	f.waitBoardBehind(t, task.ID, 2)
	f.ask(t, a, adewire.AskArgs{})
	// The orchestrator runs the commands itself.
	if err := tryGit(a.Worktree, "fetch", "-q", "origin"); err != nil {
		t.Fatal(err)
	}
	if err := tryGit(a.Worktree, "rebase", "-q", "origin/main"); err != nil {
		t.Fatal(err)
	}
	if err := tryGit(b.Worktree, "rebase", "-q", "--onto", "feat/a", oldA); err == nil {
		t.Fatal("the middle rebase did not conflict")
	}
	gitDir := func(wt string) string { return gitOut(t, wt, "rev-parse", "--absolute-git-dir") }
	if _, err := os.Stat(filepath.Join(gitDir(b.Worktree), "rebase-merge")); err != nil {
		t.Fatalf("middle branch has no rebase in progress: %v", err)
	}
	if err := f.app.W.AdeTask.AbortRebase(ctx, adewire.BranchArgs{BranchID: b.ID}); err != nil {
		t.Fatalf("AbortRebase: %v", err)
	}
	if _, err := os.Stat(filepath.Join(gitDir(b.Worktree), "rebase-merge")); !os.IsNotExist(err) {
		t.Fatalf("rebase-merge remains after abort: %v", err)
	}
	for _, c := range []struct{ name, wt, want string }{{"mid", b.Worktree, oldB}, {"top", c.Worktree, oldC}} {
		if got := gitOut(t, c.wt, "rev-parse", "HEAD"); got != c.want {
			t.Errorf("%s tip after abort = %s, want the pre-rebase %s", c.name, got, c.want)
		}
	}
	if got := gitOut(t, f.repo.Dir, "rev-parse", "feat/mid"); got != oldB {
		t.Errorf("feat/mid ref = %s, want %s", got, oldB)
	}
	if err := f.app.W.AdeTask.AbortRebase(ctx, adewire.BranchArgs{BranchID: b.ID}); err == nil {
		t.Fatal("a second AbortRebase succeeded with nothing in progress")
	}
}

// startOrchestrator launches the task's orchestrator TUI on br and opens its terminal.
func (f *rbFx) startOrchestrator(t *testing.T, br adewire.Branch) adewire.Launch {
	t.Helper()
	l, err := f.app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, f.app, l)
	waitSession(t, f.app, l.SessionID, "running")
	return l
}

// A queued request waits, then goes to the orchestrator with its brief when it starts.
func TestKiraRequestDeliveredOnStart(t *testing.T) {
	f, task, br := newRbFx(t)
	f.waitBoardBehind(t, task.ID, 1)
	f.ask(t, br, adewire.AskArgs{})
	f.app.Contract(t, krScenario, "Board#waiting", taskOf(t, board(t, f.app), task.ID).Orchestrator)
	f.startOrchestrator(t, br)
	testx.WaitUntil(t, waitFor, func() bool {
		evs := requestEvents(t, f, task.ID)
		return len(evs) == 1 && evs[0].DeliveredAt != 0
	})
	if o := taskOf(t, board(t, f.app), task.ID).Orchestrator; o.Waiting != 0 {
		t.Fatalf("orchestrator = %+v, want no waiting request", o)
	}
	tl, err := f.app.W.AdeTask.Timeline(ctx, adewire.TaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatal(err)
	}
	f.app.Contract(t, krScenario, "Timeline#requests", tl, krMask)
}

// A request made while the orchestrator's turn is open goes in at the turn end.
func TestKiraRequestDeliveredAtTurnEnd(t *testing.T) {
	f, task, br := newRbFx(t)
	f.waitBoardBehind(t, task.ID, 1)
	l := f.startOrchestrator(t, br)
	f.app.W.Tracker.HandleEvent(harness.AgentEvent{TerminalID: l.TerminalID, Event: harness.EventPrompt})
	f.ask(t, br, adewire.AskArgs{})
	if evs := requestEvents(t, f, task.ID); len(evs) != 1 || evs[0].DeliveredAt != 0 {
		t.Fatalf("request events = %+v, want one waiting for the turn end", evs)
	}
	f.app.W.Tracker.HandleEvent(harness.AgentEvent{TerminalID: l.TerminalID, Event: harness.EventTurnEnd})
	testx.WaitUntil(t, waitFor, func() bool {
		evs := requestEvents(t, f, task.ID)
		return len(evs) == 1 && evs[0].DeliveredAt != 0
	})
}
