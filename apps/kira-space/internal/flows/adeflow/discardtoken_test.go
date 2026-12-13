package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Saving a listed file again keeps the discard token; a new path voids it, and the refusal pushes
// the board.
func TestDiscardTokenFollowsShownSet(t *testing.T) {
	f, br := doneFixture(t, "feat/api-token")
	app := f.app
	wip := filepath.Join(br.Worktree, "wip.txt")
	if err := os.WriteFile(wip, []byte("wip\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	seen := freshBranch(t, app, f.taskID, f.repoID).DirtyToken
	if seen == "" {
		t.Fatal("dirty row carries no dirtyToken")
	}
	if err := os.WriteFile(wip, []byte("wip, saved again with more\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	if got := freshBranch(t, app, f.taskID, f.repoID).DirtyToken; got != seen {
		t.Fatalf("token after re-saving a listed file = %q, want unchanged %q", got, seen)
	}

	if err := os.WriteFile(filepath.Join(br.Worktree, "late.txt"), []byte("late\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	_, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: br.ID, Name: "feat/api-token-2", DiscardToken: seen})
	if errCode(err) != "E_BAD_REQUEST" || !strings.Contains(err.Error(), "changed since you reviewed") {
		t.Fatalf("SetTaskBranch with a stale token = %v, want the changed-since refusal", err)
	}
	// The refusal pushed the board: the row now carries the token of the set with late.txt.
	testx.WaitUntil(t, waitFor, func() bool {
		b := branchOf(t, board(t, app), f.taskID, f.repoID)
		return b.DirtyToken != "" && b.DirtyToken != seen
	})
	fresh := branchOf(t, board(t, app), f.taskID, f.repoID).DirtyToken
	if _, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: br.ID, Name: "feat/api-token-2", DiscardToken: fresh}); err != nil {
		t.Fatalf("SetTaskBranch with the reloaded token: %v", err)
	}
}

// A new branch git cannot create (its name collides with the old branch's ref) leaves the task on
// its old branch, worktree included.
func TestSetTaskBranchFailureKeepsOldBranch(t *testing.T) {
	f, br := doneFixture(t, "feat/api-keep")
	_, err := f.app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: br.ID, Name: "feat/api-keep/sub"})
	if err == nil {
		t.Fatal("SetTaskBranch onto a name git refuses succeeded")
	}
	got := branchOf(t, board(t, f.app), f.taskID, f.repoID)
	if got.Name != "feat/api-keep" || got.Worktree == "" {
		t.Fatalf("branch after the failed change = %q at %q, want feat/api-keep with its worktree", got.Name, got.Worktree)
	}
	if _, err := os.Stat(got.Worktree); err != nil {
		t.Fatalf("old worktree not restored: %v", err)
	}
}
