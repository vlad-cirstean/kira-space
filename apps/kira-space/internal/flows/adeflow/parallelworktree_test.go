package adeflow_test

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// gate is the test side of flowharness.WithGitGate: it holds worktree add and remove until
// released and reads what ran together from the log.
type gate struct {
	dir  string
	base int // log lines before the part under test
}

func newGate(t *testing.T) *gate {
	g := &gate{dir: t.TempDir()}
	g.release(t) // open until a test closes it
	return g
}

func (g *gate) release(t *testing.T) {
	t.Helper()
	if err := os.WriteFile(filepath.Join(g.dir, "release"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
}

// hold closes the gate and marks the log position: only lines after it count.
func (g *gate) hold(t *testing.T) {
	t.Helper()
	if err := os.Remove(filepath.Join(g.dir, "release")); err != nil {
		t.Fatal(err)
	}
	raw, _ := os.ReadFile(filepath.Join(g.dir, "log"))
	g.base = strings.Count(string(raw), "\n")
}

// events are the log's `start|end <repo> <op>` entries after hold.
func (g *gate) events() [][3]string {
	raw, _ := os.ReadFile(filepath.Join(g.dir, "log"))
	var out [][3]string
	for i, l := range strings.Split(strings.TrimSpace(string(raw)), "\n") {
		f := strings.Fields(l)
		if len(f) == 3 && i >= g.base {
			out = append(out, [3]string{f[0], f[1], f[2]})
		}
	}
	return out
}

func (g *gate) started(op string) int {
	n := 0
	for _, e := range g.events() {
		if e[0] == "start" && e[2] == op {
			n++
		}
	}
	return n
}

// waitStarts waits until n ops started, so n ops ran together held by the gate.
func (g *gate) waitStarts(t *testing.T, op string, n int) {
	t.Helper()
	testx.WaitUntil(t, waitFor, func() bool { return g.started(op) >= n })
}

// maxConcurrent is the most ops of op running at once, overall and in one repo.
func (g *gate) maxConcurrent(op string) (overall, perRepo int) {
	live := map[string]int{}
	total := 0
	for _, e := range g.events() {
		if e[2] != op {
			continue
		}
		d := 1
		if e[0] == "end" {
			d = -1
		}
		live[e[1]] += d
		total += d
		overall, perRepo = max(overall, total), max(perRepo, live[e[1]])
	}
	return overall, perRepo
}

// gatedApp boots an app with `n` imported repos named r0.. and a done-at-once fake agent.
func gatedApp(t *testing.T, n int) (*flowharness.App, *gate, []string) {
	t.Helper()
	g := newGate(t)
	app := flowharness.New(t, flowharness.WithGitGate(g.dir))
	claude(app, map[string][]fakeagent.Action{"*": {{Name: "done"}}})
	var repoIDs []string
	for i := range n {
		r, _ := cloneWithMain(app, filepath.Join(app.Work, fmt.Sprintf("r%d", i)))
		repoIDs = append(repoIDs, importRepo(t, app, r.Dir).ID)
	}
	return app, g, repoIDs
}

// A row's create does not hold the task lock: a create in another repo runs beside it.
func TestParallelWorktreeCreate(t *testing.T) {
	app, g, repoIDs := gatedApp(t, 3)
	task := createTask(t, app, "Parallel create", repoIDs...)
	rows := branchesOf(t, app, task.ID)
	g.hold(t)

	var wg sync.WaitGroup
	errs := make(chan error, 2)
	var launch adewire.Launch
	wg.Add(1)
	go func() {
		defer wg.Done()
		var err error
		launch, err = app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: rows[0].ID})
		errs <- err
	}()
	g.waitStarts(t, "add", 1)
	wg.Add(1)
	go func() {
		defer wg.Done()
		_, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: rows[1].ID, Name: "feat/second"})
		errs <- err
	}()
	g.waitStarts(t, "add", 2)
	g.release(t)
	wg.Wait()
	close(errs)
	for err := range errs {
		if err != nil {
			t.Fatal(err)
		}
	}
	if launch.Cwd != branchesOf(t, app, task.ID)[0].Worktree {
		t.Fatalf("launch cwd = %q, want the row's worktree", launch.Cwd)
	}
	if overall, per := g.maxConcurrent("add"); overall != 2 || per != 1 {
		t.Fatalf("concurrent adds = %d overall, %d per repo, want 2 and 1", overall, per)
	}
	for _, r := range branchesOf(t, app, task.ID)[:2] {
		if r.Name == "" || r.Worktree == "" {
			t.Fatalf("row %+v, want a branch and a worktree", r)
		}
		if _, err := os.Stat(r.Worktree); err != nil {
			t.Fatal(err)
		}
	}
}

// Converting a review task creates the worktrees of different repos together, one repo's in order.
func TestSameRepoSerial(t *testing.T) {
	g := newGate(t)
	app := flowharness.New(t, flowharness.WithGitGate(g.dir))
	var recs []string
	topic := func(dir, branch string) {
		repo := app.NewRepo(dir)
		repo.Commit("base", map[string]string{"a.txt": "base\n"})
		for _, b := range strings.Split(branch, ",") {
			repo.Git("checkout", "-q", "-b", b, "main")
			repo.Commit(b, map[string]string{strings.ReplaceAll(b, "/", "_") + ".txt": b + "\n"})
			repo.Checkout("main")
		}
		repo.Git("config", "user.email", "me@example.com")
		recs = append(recs, importRepo(t, app, repo.Dir).ID)
	}
	topic("a", "sara/one,sara/two")
	topic("b", "sara/three")
	first, err := app.W.AdeTask.AddExistingBranch(ctx, adewire.AddExistingBranchArgs{CodeRepoID: recs[0], Name: "sara/one"})
	if err != nil {
		t.Fatal(err)
	}
	taskID := first.Task.ID
	for _, a := range []adewire.AddExistingBranchArgs{
		{CodeRepoID: recs[0], Name: "sara/two", TaskID: taskID},
		{CodeRepoID: recs[1], Name: "sara/three", TaskID: taskID},
	} {
		if _, err := app.W.AdeTask.AddExistingBranch(ctx, a); err != nil {
			t.Fatal(err)
		}
	}
	g.hold(t)

	done := make(chan error, 1)
	kind := "task"
	go func() {
		_, err := app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: taskID, Patch: adewire.TaskPatch{Kind: &kind}})
		done <- err
	}()
	g.waitStarts(t, "add", 2)
	g.release(t)
	if err := <-done; err != nil {
		t.Fatal(err)
	}
	if overall, per := g.maxConcurrent("add"); overall != 2 || per != 1 {
		t.Fatalf("concurrent adds = %d overall, %d per repo, want 2 and 1", overall, per)
	}
	rows := branchesOf(t, app, taskID)
	if len(rows) != 3 {
		t.Fatalf("rows = %d, want 3", len(rows))
	}
	for _, r := range rows {
		if r.Worktree == "" {
			t.Fatalf("row %s has no worktree", r.Name)
		}
	}
}

// withWorktrees names a branch on every row of a task, so each repo has a worktree.
func withWorktrees(t *testing.T, app *flowharness.App, taskID string) []adewire.Branch {
	t.Helper()
	for i, r := range branchesOf(t, app, taskID) {
		if _, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: r.ID, Name: fmt.Sprintf("feat/row-%d", i)}); err != nil {
			t.Fatal(err)
		}
	}
	return branchesOf(t, app, taskID)
}

// trashLeft lists what is in the worktree trash folder next to a worktree's repo folder.
func trashLeft(worktree string) []string {
	ents, _ := os.ReadDir(ade.TrashDir(filepath.Dir(filepath.Dir(filepath.Dir(worktree)))))
	var out []string
	for _, e := range ents {
		out = append(out, e.Name())
	}
	return out
}

// Archive removes repos in parallel up to the bound, and the folder delete leaves the write gate.
func TestParallelArchiveBound(t *testing.T) {
	app, g, repoIDs := gatedApp(t, 5)
	task := createTask(t, app, "Archive wide", repoIDs...)
	rows := withWorktrees(t, app, task.ID)
	// An ignored dependency folder: git deletes it with the worktree.
	exclude := filepath.Join(app.Work, "r0", ".git", "info", "exclude")
	if err := os.WriteFile(exclude, []byte("node_modules/\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	dep := filepath.Join(rows[0].Worktree, "node_modules", "pkg")
	if err := os.MkdirAll(dep, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dep, "index.js"), []byte("x"), 0o644); err != nil {
		t.Fatal(err)
	}
	g.hold(t)

	done := make(chan error, 1)
	go func() { done <- app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: task.ID}) }()
	g.waitStarts(t, "remove", 4)
	time.Sleep(300 * time.Millisecond)
	if n := g.started("remove"); n != 4 {
		t.Fatalf("removes started = %d while held, want the bound 4", n)
	}
	g.release(t)
	if err := <-done; err != nil {
		t.Fatal(err)
	}
	if overall, per := g.maxConcurrent("remove"); overall != 4 || per != 1 {
		t.Fatalf("concurrent removes = %d overall, %d per repo, want 4 and 1", overall, per)
	}
	for _, r := range rows {
		gone(t, r.Worktree)
	}
	testx.WaitUntil(t, waitFor, func() bool { return len(trashLeft(rows[0].Worktree)) == 0 })
	if len(history(t, app)) != 1 {
		t.Fatalf("history = %+v, want the archived task", history(t, app))
	}
}

// One repo's failed remove leaves the others removed and the task live, with the row's error shown.
func TestArchiveOneRepoFails(t *testing.T) {
	app, g, repoIDs := gatedApp(t, 3)
	task := createTask(t, app, "Archive one fails", repoIDs...)
	rows := withWorktrees(t, app, task.ID)
	if err := os.WriteFile(filepath.Join(g.dir, "fail-r1"), nil, 0o644); err != nil {
		t.Fatal(err)
	}

	err := app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: task.ID})
	if err == nil || !strings.Contains(err.Error(), rows[1].Name) {
		t.Fatalf("ArchiveTask = %v, want an error naming %s", err, rows[1].Name)
	}
	gone(t, rows[0].Worktree)
	gone(t, rows[2].Worktree)
	if _, err := os.Stat(rows[1].Worktree); err != nil {
		t.Fatalf("failed repo's worktree folder: %v", err)
	}
	if out := gitOut(t, filepath.Join(app.Work, "r1"), "worktree", "list", "--porcelain"); !strings.Contains(out, rows[1].Worktree) {
		t.Fatalf("worktrees of r1 = %s, want %s still registered", out, rows[1].Worktree)
	}
	testx.WaitUntil(t, waitFor, func() bool { return len(trashLeft(rows[0].Worktree)) == 0 })
	taskOf(t, board(t, app), task.ID)
	after := branchesOf(t, app, task.ID)
	for i, r := range after {
		if (r.WorktreeError != "") != (i == 1) {
			t.Fatalf("row %d worktreeError = %q, want one only on the failed repo", i, r.WorktreeError)
		}
	}
	mask := flowharness.Mask("id", "taskId", "codeRepoId", "worktree", "addedAt", "tip", "base", "setup", "baseBranchId")
	app.Contract(t, "ade-worktree-ops", "AdeTaskBoard.Board.branches", after, mask)
}
