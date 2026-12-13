package adeflow_test

import (
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

// Contract ade-worktree-remove: tests/ui/ade-v2-worktree-remove.spec.ts reads these.

const removeScenario = "ade-worktree-remove"

var rowMask = flowharness.Mask("id", "taskId", "codeRepoId", "worktree", "addedAt", "tip", "base", "setup", "createdAt", "dirtyToken")

// agentCreate creates name for the task as the agent does, via state worktree.add, and
// returns its row.
func (f *brFixture) agentCreate(t *testing.T, repo, name string) adewire.Branch {
	t.Helper()
	if _, err := f.app.W.AdeBoard.AddWorktree(ctx, agentmcp.SpaceCall{TaskID: f.task.ID}, agentmcp.AddWorktreeArgs{Repo: repo, Branch: name, Base: "main"}); err != nil {
		t.Fatalf("worktree.add %s: %v", name, err)
	}
	return f.branchNamed(t, name)
}

func newRemoveFixture(t *testing.T, actions []fakeagent.Action, opts ...flowharness.Opt) *brFixture {
	t.Helper()
	return newBRFixture(t, actions, true, opts...)
}

// The user removes without a confirm dialog: clean goes at once; changes need the labelled discard.
func TestUserWorktreeRemoveNoConfirm(t *testing.T) {
	f := newRemoveFixture(t, []fakeagent.Action{{Name: "done"}})
	clean := f.agentCreate(t, "api", "feat/user-clean")
	if err := f.app.W.AdeTask.RemoveTaskBranch(ctx, adewire.RemoveTaskRowArgs{BranchID: clean.ID}); err != nil {
		t.Fatalf("RemoveTaskBranch clean: %v", err)
	}
	gone(t, clean.Worktree)

	dirty := f.agentCreate(t, "api", "feat/user-dirty")
	if err := os.WriteFile(filepath.Join(dirty.Worktree, "wip.txt"), []byte("wip\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := f.app.W.AdeTask.RemoveTaskBranch(ctx, adewire.RemoveTaskRowArgs{BranchID: dirty.ID}); errCode(err) != "E_BAD_REQUEST" || !strings.Contains(err.Error(), "use Discard changes and remove") {
		t.Fatalf("RemoveTaskBranch dirty = %v, want E_BAD_REQUEST naming the discard action", err)
	}
	if _, err := os.Stat(dirty.Worktree); err != nil {
		t.Fatalf("refused remove lost the worktree: %v", err)
	}
	// Changing the branch refuses the same way, then discards on the user's word.
	if _, err := f.app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: dirty.ID, Name: "feat/user-other"}); errCode(err) != "E_BAD_REQUEST" {
		t.Fatalf("SetTaskBranch dirty = %v, want E_BAD_REQUEST", err)
	}
	// Refresh first: the board is a cache that the watcher alone updates after the file write.
	fresh := freshBranch(t, f.app, f.task.ID, f.api)
	f.app.Contract(t, removeScenario, "AdeTaskService.Board#dirty", fresh, rowMask)
	seen := fresh.DirtyToken
	if seen == "" {
		t.Fatal("dirty row carries no dirtyToken")
	}
	// A file written after the user looked voids the token: nothing is discarded.
	if err := os.WriteFile(filepath.Join(dirty.Worktree, "late.txt"), []byte("late\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	if _, err := f.app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: dirty.ID, Name: "feat/user-other", DiscardToken: seen}); errCode(err) != "E_BAD_REQUEST" || !strings.Contains(err.Error(), "changed since you reviewed") {
		t.Fatalf("SetTaskBranch with a stale token = %v, want E_BAD_REQUEST naming the change", err)
	}
	if _, err := os.Stat(filepath.Join(dirty.Worktree, "late.txt")); err != nil {
		t.Fatalf("late.txt lost by a stale token: %v", err)
	}
	seen = freshBranch(t, f.app, f.task.ID, f.api).DirtyToken
	changed, err := f.app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: dirty.ID, Name: "feat/user-other", DiscardToken: seen})
	if err != nil || changed.Name != "feat/user-other" {
		t.Fatalf("SetTaskBranch with discard = %+v, %v", changed, err)
	}
	gone(t, dirty.Worktree)
	if err := os.WriteFile(filepath.Join(changed.Worktree, "wip.txt"), []byte("wip\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := f.app.W.AdeTask.RemoveTaskBranch(ctx, adewire.RemoveTaskRowArgs{BranchID: changed.ID, DiscardToken: freshBranch(t, f.app, f.task.ID, f.api).DirtyToken}); err != nil {
		t.Fatalf("RemoveTaskBranch with discard: %v", err)
	}
	gone(t, changed.Worktree)
	if out, err := exec.Command("git", "-C", f.repo.Dir, "branch", "--list", "feat/user-other").Output(); err != nil || strings.TrimSpace(string(out)) == "" {
		t.Fatalf("git branch lost: %q, %v", out, err)
	}
}
