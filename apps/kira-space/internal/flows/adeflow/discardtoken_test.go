package adeflow_test

import (
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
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
// its old branch, worktree and Files window included; a change that lands closes the window.
func TestSetTaskBranchFailureKeepsOldBranch(t *testing.T) {
	f, br := doneFixture(t, "feat/api-keep")
	if ok, err := f.app.W.AdeTask.OpenFilesWindow(ctx, adewire.FilesWindowArgs{BranchID: br.ID}); err != nil || !ok {
		t.Fatalf("open files window = %v, %v", ok, err)
	}
	keys := filesKeys(f.app)
	if len(keys) != 1 {
		t.Fatalf("files windows = %v, want one", keys)
	}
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
	if slices.Contains(f.app.WindowMgr.Log().Closed, keys[0]) {
		t.Fatal("a failed branch change closed the row's files window")
	}
	if _, err := f.app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: br.ID, Name: "feat/api-keep-2"}); err != nil {
		t.Fatal(err)
	}
	if !slices.Contains(f.app.WindowMgr.Log().Closed, keys[0]) {
		t.Fatal("a landed branch change left the replaced row's files window open")
	}
}

// Archive stops a running agent first, then compares the token once: an agent save after the dialog
// opened does not refuse.
func TestArchiveWithRunningAgentEditing(t *testing.T) {
	f := newBRFixture(t, []fakeagent.Action{{Sh: "echo wip > wip.txt", WaitFile: filepath.Join(t.TempDir(), "never")}}, false)
	app := f.app
	f.start(t, "feat/api-live")
	waitSession(t, app, f.sid, "running")
	br := branchOf(t, board(t, app), f.task.ID, f.api)
	wip := filepath.Join(br.Worktree, "wip.txt")
	testx.WaitUntil(t, waitFor, func() bool { _, err := os.Stat(wip); return err == nil })

	risk, err := app.W.AdeTask.ArchiveRisk(ctx, adewire.TaskArgs{TaskID: f.task.ID})
	if err != nil || len(risk.Branches) != 1 || risk.Branches[0].DirtyToken == "" {
		t.Fatalf("ArchiveRisk = %+v, %v, want the dirty worktree", risk, err)
	}
	// The agent saves again after the dialog listed wip.txt.
	if err := os.WriteFile(wip, []byte("wip, saved again by the agent\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	tokens := map[string]string{risk.Branches[0].BranchID: risk.Branches[0].DirtyToken}
	if err := app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: f.task.ID, DiscardTokens: tokens}); err != nil {
		t.Fatalf("ArchiveTask with a live agent: %v", err)
	}
	if _, err := os.Stat(br.Worktree); !os.IsNotExist(err) {
		t.Fatalf("worktree after archive: %v, want gone", err)
	}
}
