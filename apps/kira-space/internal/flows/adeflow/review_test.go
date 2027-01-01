package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/internal/flowtest"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
)

// The Review code controls read ahead and dirty from the board and preview the diff base: both must
// be real git facts.
func TestReviewOpenFacts(t *testing.T) {
	f, br := doneFixture(t, "feat/api-open")
	app := f.app
	refresh := func() adewire.Branch {
		t.Helper()
		if _, err := app.W.AdeTask.Refresh(ctx, adewire.RefreshArgs{CodeRepoIDs: []string{br.CodeRepoID}}); err != nil {
			t.Fatal(err)
		}
		return settledBranch(t, app, f.taskID, f.repoID)
	}

	if err := os.WriteFile(filepath.Join(br.Worktree, "wip.txt"), []byte("wip\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	got := refresh()
	if got.Ahead != 0 || len(got.Dirty) != 1 {
		t.Fatalf("uncommitted only: ahead %d, dirty %d, want 0 and 1", got.Ahead, len(got.Dirty))
	}
	// Contract ade-review-open: tests/ui/ade-v2-review-open.spec.ts "contract: ..." reads these.
	app.Contract(t, "ade-review-open", "AdeTaskService.Branch#uncommitted", got, flowtest.Mask("startedAt", "finishedAt", "tip", "createdAt", "addedAt", "lastCommitAt", "sha", "dirtyToken"))

	gitOut(t, br.Worktree, "add", "-A")
	gitOut(t, br.Worktree, "commit", "-q", "-m", "add wip")
	got = refresh()
	if got.Ahead != 1 || len(got.Dirty) != 0 {
		t.Fatalf("committed: ahead %d, dirty %d, want 1 and 0", got.Ahead, len(got.Dirty))
	}
	app.Contract(t, "ade-review-open", "AdeTaskService.Branch#committed", got, flowtest.Mask("startedAt", "finishedAt", "tip", "createdAt", "addedAt", "lastCommitAt", "sha", "dirtyToken"))

	app.Contract(t, "ade-review-open", "args:AdeTaskService.OpenReviewWindow", bridge.OpenReviewWindowArgs{BranchID: br.ID})
	tgt := openReviewTarget(t, app, br.ID)
	if tgt.Base != got.Base && strings.TrimPrefix(tgt.Base, "origin/") != got.Base {
		t.Fatalf("window base %q, board base %q: the preview names another branch", tgt.Base, got.Base)
	}
	opened, err := app.W.AdeTask.OpenReviewWindow(ctx, bridge.OpenReviewWindowArgs{BranchID: br.ID})
	if err != nil || opened.Opened {
		t.Fatalf("second OpenReviewWindow = %+v, %v, want a focus of the open window", opened, err)
	}
	app.Contract(t, "ade-review-open", "AdeTaskService.OpenReviewWindow#existing", opened)
}
