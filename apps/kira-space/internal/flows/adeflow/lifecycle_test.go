package adeflow_test

import (
	"os"
	"path/filepath"
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

// doneFixture runs the task's single step to done, so its worktree exists.
func doneFixture(t *testing.T, branch string) (*taskFixture, adewire.Branch) {
	t.Helper()
	f := newTaskFixture(t, []fakeagent.Action{{Name: "done"}})
	f.run(t, branch)
	return f, branchOf(t, board(t, f.app), f.taskID, f.repoID)
}

func TestArchiveRisk(t *testing.T) {
	f, br := doneFixture(t, "feat/api-risk")
	app := f.app
	risk, err := app.W.AdeTask.ArchiveRisk(ctx, adewire.TaskArgs{TaskID: f.taskID})
	if err != nil || len(risk.Branches) != 1 || risk.Branches[0].Unmerged != 0 || len(risk.Branches[0].Dirty) != 0 {
		t.Fatalf("clean worktree risk = %+v, %v, want nothing at risk", risk, err)
	}
	// Contract ade-task: tests/ui/ade-v2-archive.spec.ts "contract: ..." reads these.
	app.Contract(t, "ade-task", "AdeTaskService.ArchiveRisk#clean", risk)

	commitIn(t, br.Worktree, "unpushed.txt")
	if err := os.WriteFile(filepath.Join(br.Worktree, "wip.txt"), []byte("wip\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	risk, err = app.W.AdeTask.ArchiveRisk(ctx, adewire.TaskArgs{TaskID: f.taskID})
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, "ade-task", "AdeTaskService.ArchiveRisk#at-risk", risk, flowharness.Mask("dirtyToken"))
	app.Contract(t, "ade-task", "args:AdeTaskService.ArchiveTask", adewire.ArchiveTaskArgs{TaskID: f.taskID, DiscardTokens: map[string]string{}})
	got := risk.Branches[0]
	if got.DirtyToken == "" {
		t.Fatal("at-risk branch has no dirtyToken")
	}
	if got.BranchID != br.ID || got.Worktree != br.Worktree || got.Unmerged != 1 || len(got.Dirty) != 1 || got.Dirty[0].Path != "wip.txt" {
		t.Fatalf("risk = %+v, want 1 unmerged commit and dirty wip.txt in %s", got, br.Worktree)
	}

	opened, err := app.W.AdeTask.OpenReviewWindow(ctx, bridge.OpenReviewWindowArgs{BranchID: br.ID})
	if err != nil || !opened.Opened {
		t.Fatalf("OpenReviewWindow = %+v, %v", opened, err)
	}
	key := app.WindowMgr.Opened[len(app.WindowMgr.Opened)-1].Key

	liveTitle := taskOf(t, board(t, app), f.taskID).Title
	if err := app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: f.taskID, DiscardTokens: map[string]string{br.ID: got.DirtyToken}}); err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(br.Worktree); !os.IsNotExist(err) {
		t.Fatalf("worktree %s survives the archive: %v", br.Worktree, err)
	}
	if out := gitOut(t, f.repo.Dir, "branch", "--list", "feat/api-risk"); out == "" {
		t.Fatal("archive deleted the branch")
	}
	b, hist := board(t, app), history(t, app)
	if len(b.Tasks) != 0 || len(hist) != 1 || hist[0].TaskID != f.taskID {
		t.Fatalf("board after archive: tasks %d, history %+v", len(b.Tasks), hist)
	}
	if got := hist[0].Title; got != liveTitle {
		t.Fatalf("history title = %q, want the live title %q", got, liveTitle)
	}
	if tgt, err := app.W.AdeTask.ReviewWindowTarget(ctx, adewire.WindowKeyArgs{WindowKey: key}); err != nil || tgt != nil {
		t.Fatalf("review target after archive = %+v, %v, want nil", tgt, err)
	}
	if closed := app.WindowMgr.Closed; !slices.Contains(closed, key) {
		t.Fatalf("window manager closed %v, want the review window %s", closed, key)
	}
}
