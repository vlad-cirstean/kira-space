package adeflow_test

import (
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

// foreignBranchRepo imports a repo holding someone else's branch sara/topic and the user's own
// branch feat/mine.
func foreignBranchRepo(t *testing.T, app *wireapp.App) (model.CodeRepo, *rig.Repo) {
	t.Helper()
	repo := app.NewRepo("api")
	repo.Commit("base", map[string]string{"a.txt": "base\n"})
	repo.Git("config", "user.email", "author@example.com")
	repo.Git("checkout", "-q", "-b", "sara/topic", "main")
	repo.Git("commit", "-q", "--allow-empty", "--author=Sara <sara@example.com>", "-m", "topic")
	repo.Git("checkout", "-q", "-b", "feat/mine", "main")
	repo.Commit("mine", nil)
	repo.Checkout("main")
	return app.ImportRepo(t, repo.Dir), repo
}

func setKind(t *testing.T, app *wireapp.App, id, kind string) (adewire.Task, error) {
	t.Helper()
	return app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: id, Patch: adewire.TaskPatch{Kind: &kind}})
}

func branchKinds(t *testing.T, app *wireapp.App, id string) map[string]string {
	t.Helper()
	out := map[string]string{}
	for _, br := range board(t, app).Branches {
		if br.TaskID == id {
			out[br.Name] = br.Kind
		}
	}
	return out
}

// A foreign branch added to a parked task stays review, so parked -> task never makes it rebase
// eligible; the user's own branch parks.
func TestParkedForeignStaysReview(t *testing.T) {
	app := wireapp.New(t)
	rec, _ := foreignBranchRepo(t, app)
	task := createTask(t, app, "Park")
	if _, err := setKind(t, app, task.ID, "parked"); err != nil {
		t.Fatal(err)
	}
	for _, n := range []string{"sara/topic", "feat/mine"} {
		if _, err := app.W.AdeTask.AddExistingBranch(ctx, adewire.AddExistingBranchArgs{CodeRepoID: rec.ID, Name: n, TaskID: task.ID}); err != nil {
			t.Fatalf("AddExistingBranch %s: %v", n, err)
		}
	}
	if got := branchKinds(t, app, task.ID); got["sara/topic"] != "review" || got["feat/mine"] != "parked" {
		t.Fatalf("on a parked task: %v, want sara/topic review and feat/mine parked", got)
	}
	if _, err := setKind(t, app, task.ID, "task"); err != nil {
		t.Fatal(err)
	}
	if got := branchKinds(t, app, task.ID); got["sara/topic"] != "review" || got["feat/mine"] != "mine" {
		t.Fatalf("after parked -> task: %v, want sara/topic review and feat/mine mine", got)
	}
}

// Every kind moves to every other; branch kinds follow the table: mine and parked swap, a review
// row stays review except on review -> task (Make task).
func TestTaskKindMoves(t *testing.T) {
	app := wireapp.New(t)
	rec, _ := foreignBranchRepo(t, app)
	task := createTask(t, app, "Kinds")
	for _, n := range []string{"sara/topic", "feat/mine"} {
		if _, err := app.W.AdeTask.AddExistingBranch(ctx, adewire.AddExistingBranchArgs{CodeRepoID: rec.ID, Name: n, TaskID: task.ID}); err != nil {
			t.Fatalf("AddExistingBranch %s: %v", n, err)
		}
	}
	steps := []struct{ to, foreign, own string }{
		{"parked", "review", "parked"},
		{"review", "review", "mine"},
		{"parked", "review", "parked"},
		{"task", "review", "mine"},
		{"review", "review", "mine"},
		{"task", "mine", "mine"},
		{"parked", "parked", "parked"},
	}
	for _, st := range steps {
		got, err := setKind(t, app, task.ID, st.to)
		if err != nil || got.Kind != st.to {
			t.Fatalf("-> %s: kind %q, %v", st.to, got.Kind, err)
		}
		if k := branchKinds(t, app, task.ID); k["sara/topic"] != st.foreign || k["feat/mine"] != st.own {
			t.Fatalf("-> %s: branches %v, want sara/topic %s and feat/mine %s", st.to, k, st.foreign, st.own)
		}
	}
	if _, err := setKind(t, app, task.ID, "bogus"); err == nil {
		t.Fatal("kind bogus accepted")
	}
	// Contract ade-task-kinds: tests/ui/ade-v2-task-kinds.spec.ts reads these.
	review, parked := "review", "parked"
	app.Contract(t, "ade-task-kinds", "args:AdeTaskService.UpdateTask#review",
		adewire.UpdateTaskArgs{TaskID: task.ID, Patch: adewire.TaskPatch{Kind: &review}}, flowtest.Mask("taskId"))
	app.Contract(t, "ade-task-kinds", "args:AdeTaskService.UpdateTask#parked",
		adewire.UpdateTaskArgs{TaskID: task.ID, Patch: adewire.TaskPatch{Kind: &parked}}, flowtest.Mask("taskId"))
}

// A review task takes the writes of a normal task: estimate, shelves, plan day, note, repo rows,
// orchestrator start and child tasks. Its foreign row stays review and refuses a rename.
func TestReviewTaskLikeTask(t *testing.T) {
	app := wireapp.New(t)
	rec, repo := foreignBranchRepo(t, app)
	res, err := app.W.AdeTask.AddExistingBranch(ctx, adewire.AddExistingBranchArgs{CodeRepoID: rec.ID, Name: "sara/topic"})
	if err != nil || res.Task.Kind != "review" {
		t.Fatalf("review task = %+v, %v", res.Task, err)
	}
	id := res.Task.ID
	row := branchOf(t, board(t, app), id, rec.ID)

	est, title := "2h", "Review Sara"
	if _, err := app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: id, Patch: adewire.TaskPatch{Est: &est, Title: &title}}); err != nil {
		t.Fatalf("estimate and rename: %v", err)
	}
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: id, Body: "check the tests"}); err != nil {
		t.Fatalf("AddNote: %v", err)
	}
	for _, shelf := range []string{adewire.ShelfBacklog, adewire.ShelfLater} {
		if err := app.W.AdeTask.ShelveTask(ctx, adewire.ShelveTaskArgs{TaskID: id, Shelf: shelf}); err != nil {
			t.Fatalf("ShelveTask %s: %v", shelf, err)
		}
	}
	day := "2030-01-02"
	b := board(t, app)
	if err := app.W.AdeTask.SetPlan(ctx, adewire.SetPlanArgs{Rev: b.Plan.Rev, Order: []string{id}, Days: map[string]*string{id: &day}}); err != nil {
		t.Fatalf("SetPlan: %v", err)
	}
	if got := taskOf(t, board(t, app), id); got.Est != est || got.Title != title || got.Kind != "review" {
		t.Fatalf("task = %+v, want est %s, title %s, still review", got, est, title)
	}

	// The foreign row is never renamed or replaced, but removable.
	if _, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: row.ID, Name: "sara/renamed"}); err == nil {
		t.Fatal("SetTaskBranch on a review row succeeded")
	}

	// Orchestrator start and a child task.
	launch, err := app.W.AdeTask.StartTask(ctx, adewire.StartTaskArgs{TaskID: id})
	if err != nil || launch.Cwd == "" {
		t.Fatalf("StartTask on a review task = %+v, %v", launch, err)
	}
	noteOf := func(want string) {
		t.Helper()
		stateYAML(t, app, id, func(d map[string]any) bool {
			task, _ := d["task"].(map[string]any)
			note, _ := task["note"].(string)
			return strings.Contains(note, want)
		})
	}
	noteOf("Sara")
	if _, err := setKind(t, app, id, "parked"); err != nil {
		t.Fatalf("review -> parked: %v", err)
	}
	noteOf("No git tracking")
	if _, err := setKind(t, app, id, "review"); err != nil {
		t.Fatalf("parked -> review: %v", err)
	}
	noteOf("Review:")
	child, err := tools(t, app).SpawnTask(ctx, agentmcp.SpaceCall{TaskID: id, Role: agentmcp.RoleOrchestrator},
		agentmcp.CreateTaskArgs{Title: "Follow up", Brief: "fix the nit"})
	if err != nil || child.Outcome != "created" {
		t.Fatalf("create_task under a review task = %+v, %v", child, err)
	}

	// A Bash worktree of a new branch adds a mine row; the task stays review.
	if mine := bashWorktree(t, app, repo.Dir, id, "feat/x", "main"); mine.Kind != "mine" {
		t.Fatalf("Bash worktree row kind = %q, want mine", mine.Kind)
	}
	if got := taskOf(t, board(t, app), id); got.Kind != "review" {
		t.Fatalf("kind = %q after a Bash worktree, want review", got.Kind)
	}

	if err := app.W.AdeTask.RemoveTaskRepo(ctx, adewire.RemoveTaskRowArgs{BranchID: row.ID}); err != nil {
		t.Fatalf("RemoveTaskRepo: %v", err)
	}
}
