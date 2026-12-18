package adeflow_test

import (
	"os"
	"path/filepath"
	"slices"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/testx"
)

func TestReviewConvert(t *testing.T) {
	app := flowharness.New(t)
	repo := app.NewRepo("api")
	repo.Commit("base", map[string]string{"a.txt": "base\n"})
	repo.Git("checkout", "-q", "-b", "sara/topic", "main")
	repo.Commit("topic", map[string]string{"b.txt": "topic\n"})
	repo.Checkout("main")
	repo.Git("config", "user.email", "me@example.com")
	rec := importRepo(t, app, repo.Dir)

	res, err := app.W.AdeTask.AddExistingBranch(ctx, adewire.AddExistingBranchArgs{CodeRepoID: rec.ID, Name: "sara/topic"})
	if err != nil {
		t.Fatal(err)
	}
	id := res.Task.ID
	br := branchOf(t, board(t, app), id, rec.ID)
	if res.Task.Kind != "review" || res.Task.Owner == "" || br.Kind != "review" || br.Worktree != "" {
		t.Fatalf("before: task %q owner %q, branch %q worktree %q", res.Task.Kind, res.Task.Owner, br.Kind, br.Worktree)
	}

	update := func(kind string) (adewire.Task, error) {
		return app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: id, Patch: adewire.TaskPatch{Kind: &kind}})
	}
	if _, err := update("parked"); err == nil {
		t.Fatal("review -> parked succeeded, want refusal")
	}
	if got := taskOf(t, board(t, app), id); got.Kind != "review" {
		t.Fatalf("kind = %q after refused patch, want review", got.Kind)
	}

	// Contract ade-review-convert: tests/ui/ade-v2-task-menu.spec.ts "contract: ..." reads these.
	task := "task"
	args := adewire.UpdateTaskArgs{TaskID: id, Patch: adewire.TaskPatch{Kind: &task}}
	app.Contract(t, "ade-review-convert", "args:AdeTaskService.UpdateTask", args)
	got, err := app.W.AdeTask.UpdateTask(ctx, args)
	if err != nil {
		t.Fatal(err)
	}
	if got.Kind != "task" || got.Owner != "" {
		t.Fatalf("converted: kind %q owner %q, want task and none", got.Kind, got.Owner)
	}
	app.Contract(t, "ade-review-convert", "AdeTaskService.UpdateTask#converted", got, flowharness.Mask("id", "createdAt", "branchIds"))

	deadline := time.Now().Add(10 * time.Second)
	for {
		br = branchOf(t, board(t, app), id, rec.ID)
		if br.Worktree != "" || time.Now().After(deadline) {
			break
		}
		time.Sleep(50 * time.Millisecond)
	}
	if br.Kind != "mine" {
		t.Fatalf("branch kind = %q, want mine", br.Kind)
	}
	if fi, err := os.Stat(br.Worktree); err != nil || !fi.IsDir() {
		t.Fatalf("worktree %q: %v", br.Worktree, err)
	}
	app.Contract(t, "ade-review-convert", "AdeTaskService.Branch#converted", struct {
		Kind string `json:"kind"`
	}{br.Kind})

	if _, err := update("review"); err == nil {
		t.Fatal("task -> review succeeded, want refusal")
	}
}

// An agent write on a review task converts it to a regular task, or is refused with the owner's
// reviewTaskWrites off.
func TestReviewTaskAgentWrite(t *testing.T) {
	app := flowharness.New(t)
	repo := app.NewRepo("api")
	repo.Commit("base", map[string]string{"a.txt": "base\n"})
	repo.Git("checkout", "-q", "-b", "sara/topic", "main")
	repo.Commit("topic", map[string]string{"b.txt": "topic\n"})
	repo.Checkout("main")
	repo.Git("config", "user.email", "me@example.com")
	rec := importRepo(t, app, repo.Dir)
	res, err := app.W.AdeTask.AddExistingBranch(ctx, adewire.AddExistingBranchArgs{CodeRepoID: rec.ID, Name: "sara/topic"})
	if err != nil || res.Task.Kind != "review" {
		t.Fatalf("review task = %+v, %v", res.Task, err)
	}
	id := res.Task.ID
	board(t, app)
	root := ade.TaskWorktreeRoot(app.Home, id)

	setAgentRules(t, app, model.AgentPatch{ReviewTaskWrites: ptr(false)})
	off := filepath.Join(root, "feat-off", "api")
	gitWorktreeAdd(t, repo.Dir, off, "feat/off", "main")
	testx.WaitUntil(t, waitFor, func() bool {
		for _, u := range board(t, app).Unattached {
			if u.Path == off && slices.Contains(u.Candidates, id) {
				return true
			}
		}
		return false
	})
	if got := taskOf(t, board(t, app), id); got.Kind != "review" {
		t.Fatalf("kind = %q after a refused write, want review", got.Kind)
	}
	for _, br := range branchesOf(t, app, id) {
		if br.Name == "feat/off" {
			t.Fatalf("row %+v added with the setting off", br)
		}
	}
	app.Contract(t, "ade-passive-git", "AdeTaskService.Board#reviewUnattached", board(t, app).Unattached, passiveMask)

	setAgentRules(t, app, model.AgentPatch{ReviewTaskWrites: ptr(true)})
	bashWorktree(t, app, repo.Dir, id, "feat/x", "main")
	if got := taskOf(t, board(t, app), id); got.Kind != "task" || got.Owner != "" {
		t.Fatalf("task = kind %q owner %q, want a task", got.Kind, got.Owner)
	}
	tl, err := app.W.AdeTask.Timeline(ctx, adewire.TaskArgs{TaskID: id})
	if err != nil {
		t.Fatal(err)
	}
	var changes []adewire.TimelineEvent
	for _, e := range tl.Events {
		if e.Kind == adewire.EventKindChange && e.From == "review" && e.To == "task" {
			changes = append(changes, e)
		}
	}
	if len(changes) != 1 {
		t.Fatalf("kind.change events = %d, want 1", len(changes))
	}
	app.Contract(t, "ade-review-task-write", "Event#kindChange", changes[0], flowharness.Mask("id", "taskId", "at"))
}
