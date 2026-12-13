package adeflow_test

import (
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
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

// A refused duplicate change-base leaves the stored base on the first request's target.
func TestKiraRequestDuplicateChangeBaseKeepsBase(t *testing.T) {
	f, task, br := newRbFx(t)
	for _, name := range []string{"dev", "release"} {
		f.repo.Git("branch", name, "main")
		f.repo.Git("push", "-q", "origin", name)
	}
	f.ask(t, br, adewire.AskArgs{Request: adewire.RequestChangeBase, Onto: &adewire.BaseChoice{Ref: "dev"}})
	want := f.branch(t, task.ID).Base
	_, err := f.app.W.AdeTask.AskOrchestrator(ctx, adewire.AskArgs{BranchID: br.ID, Request: adewire.RequestChangeBase, Onto: &adewire.BaseChoice{Ref: "release"}})
	if err == nil {
		t.Fatal("a second change-base was accepted while the first is queued")
	}
	// A refused request does not refresh the board snapshot; force one before reading the base.
	if _, err := f.app.W.AdeTask.Refresh(ctx, adewire.RefreshArgs{}); err != nil {
		t.Fatal(err)
	}
	if got := f.branch(t, task.ID).Base; got != want {
		t.Fatalf("base = %q after the refused request, want %q", got, want)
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

// A no-op change-base back to the current base is refused while the first request is queued, so
// the stored target stays on the queued one.
func TestKiraRequestNoOpChangeBaseKeepsQueuedTarget(t *testing.T) {
	f, task, br := newRbFx(t)
	f.repo.Git("checkout", "-q", "-b", "dev", "main")
	f.repo.Commit("dev work", map[string]string{"dev.txt": "d\n"})
	f.repo.Git("push", "-q", "origin", "dev")
	f.repo.Checkout("main")
	// Up to date on main, so asking for main is a no-op plan.
	gitOut(t, br.Worktree, "fetch", "-q", "origin")
	gitOut(t, br.Worktree, "rebase", "-q", "origin/main")
	f.ask(t, br, adewire.AskArgs{Request: adewire.RequestChangeBase, Onto: &adewire.BaseChoice{Ref: "dev"}})
	want := f.branch(t, task.ID).Base
	if _, err := f.app.W.AdeTask.AskOrchestrator(ctx, adewire.AskArgs{BranchID: br.ID, Request: adewire.RequestChangeBase, Onto: &adewire.BaseChoice{Ref: "main"}}); err == nil {
		t.Fatal("a change-base back to the old base was accepted while the first is queued")
	}
	if _, err := f.app.W.AdeTask.Refresh(ctx, adewire.RefreshArgs{}); err != nil {
		t.Fatal(err)
	}
	if got := f.branch(t, task.ID).Base; got != want {
		t.Fatalf("base = %q after the refused no-op, want %q", got, want)
	}
	if evs := requestEvents(t, f, task.ID); len(evs) != 1 || evs[0].DeliveredAt != 0 {
		t.Fatalf("request events = %+v, want the one queued request", evs)
	}
}

// Mail folded into a launch stays queued until the launch composes, and returns to the queue when
// the launch is aborted.
func TestKiraRequestStaysQueuedUntilLaunchComposes(t *testing.T) {
	f, task, br := newRbFx(t)
	f.waitBoardBehind(t, task.ID, 1)
	f.ask(t, br, adewire.AskArgs{})
	l, err := f.app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID})
	if err != nil {
		t.Fatal(err)
	}
	waiting := func() int { return taskOf(t, board(t, f.app), task.ID).Orchestrator.Waiting }
	if evs := requestEvents(t, f, task.ID); len(evs) != 1 || evs[0].DeliveredAt != 0 || waiting() != 1 {
		t.Fatalf("prepared launch consumed the request: %+v waiting %d", evs, waiting())
	}
	if _, _, err := f.app.W.Tracker.Compose(l.TerminalID, l.Cwd, l.Command); err != nil {
		t.Fatal(err)
	}
	if evs := requestEvents(t, f, task.ID); len(evs) != 1 || evs[0].DeliveredAt == 0 {
		t.Fatalf("composed launch left the request undelivered: %+v", evs)
	}
	f.app.W.Tracker.Abort(l.TerminalID)
	if evs := requestEvents(t, f, task.ID); len(evs) != 1 || evs[0].DeliveredAt != 0 || waiting() != 1 {
		t.Fatalf("aborted launch lost the request: %+v waiting %d", evs, waiting())
	}
}
