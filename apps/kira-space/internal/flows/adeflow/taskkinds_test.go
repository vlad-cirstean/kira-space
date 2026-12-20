package adeflow_test

import (
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// foreignBranchRepo imports a repo holding someone else's branch sara/topic and the user's own
// branch feat/mine.
func foreignBranchRepo(t *testing.T, app *flowharness.App) model.CodeRepo {
	t.Helper()
	repo := app.NewRepo("api")
	repo.Commit("base", map[string]string{"a.txt": "base\n"})
	repo.Git("config", "user.email", "author@example.com")
	repo.Git("checkout", "-q", "-b", "sara/topic", "main")
	repo.Git("commit", "-q", "--allow-empty", "--author=Sara <sara@example.com>", "-m", "topic")
	repo.Git("checkout", "-q", "-b", "feat/mine", "main")
	repo.Commit("mine", nil)
	repo.Checkout("main")
	return importRepo(t, app, repo.Dir)
}

func setKind(t *testing.T, app *flowharness.App, id, kind string) (adewire.Task, error) {
	t.Helper()
	return app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: id, Patch: adewire.TaskPatch{Kind: &kind}})
}

func branchKinds(t *testing.T, app *flowharness.App, id string) map[string]string {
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
	app := flowharness.New(t)
	rec := foreignBranchRepo(t, app)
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
	app := flowharness.New(t)
	rec := foreignBranchRepo(t, app)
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
		adewire.UpdateTaskArgs{TaskID: task.ID, Patch: adewire.TaskPatch{Kind: &review}}, flowharness.Mask("taskId"))
	app.Contract(t, "ade-task-kinds", "args:AdeTaskService.UpdateTask#parked",
		adewire.UpdateTaskArgs{TaskID: task.ID, Patch: adewire.TaskPatch{Kind: &parked}}, flowharness.Mask("taskId"))
}
