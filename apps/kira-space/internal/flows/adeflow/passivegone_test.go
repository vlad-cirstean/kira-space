package adeflow_test

import (
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// A row whose worktree folder was removed with plain git leaves the task once its branch is merged
// or deleted; unmerged work keeps the row. Contract ade-passive-git: the desktop and phone passive
// specs read Board#goneMerged and Board#goneKept.

func (f *passiveFixture) rowGone(t *testing.T, taskID, name string) {
	t.Helper()
	testx.WaitUntil(t, waitFor, func() bool { _, ok := f.rowNamed(t, taskID, name); return !ok })
}

// adopted adds a worktree in the task folder with a commit, as Bash git does, and waits for its
// row.
func (f *passiveFixture) adopted(t *testing.T, taskID, seg, branch string) string {
	t.Helper()
	wt := filepath.Join(ade.TaskWorktreeRoot(f.app.Home, taskID), seg)
	f.addWorktree(t, wt, branch, "main")
	commitIn(t, wt, seg+".txt")
	f.waitRow(t, taskID, branch, func(b adewire.Branch) bool { return b.Worktree == wt })
	return wt
}

func (f *passiveFixture) draftRows(t *testing.T, taskID string) int {
	t.Helper()
	n := 0
	for _, br := range branchesOf(t, f.app, taskID) {
		if br.Name == "" && br.CodeRepoID == f.rec {
			n++
		}
	}
	return n
}

func reconcileOps(t *testing.T, f *passiveFixture, branch string) int {
	t.Helper()
	rows, err := f.app.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 500})
	if err != nil {
		t.Fatal(err)
	}
	n := 0
	for _, r := range rows {
		if r.Kind == "agentReconcile" && r.Status == oplog.StatusOK && r.Command != nil && strings.HasPrefix(*r.Command, "remove "+branch+":") {
			n++
		}
	}
	return n
}

func TestPassiveGitWorktreeGone(t *testing.T) {
	t.Run("merged branch leaves the task", func(t *testing.T) {
		f := newPassiveFixture(t, fakehost.New())
		task := createTask(t, f.app, "Gone", f.rec)
		f.open(t)
		wt := f.adopted(t, task.ID, "api-m", "feat/m")
		gitOut(t, f.repo.Dir, "merge", "-q", "--ff-only", "feat/m")
		gitOut(t, f.repo.Dir, "worktree", "remove", wt)
		f.rowGone(t, task.ID, "feat/m")
		testx.WaitUntil(t, waitFor, func() bool { return f.draftRows(t, task.ID) == 1 })
		if n := reconcileOps(t, f, "feat/m"); n != 1 {
			t.Fatalf("remove ops = %d, want 1", n)
		}
		f.app.Contract(t, passiveScenario, "AdeTaskService.Board#goneMerged", branchesOf(t, f.app, task.ID), passiveMask)
	})

	t.Run("deleted branch leaves the task", func(t *testing.T) {
		f := newPassiveFixture(t, fakehost.New())
		task := createTask(t, f.app, "Gone", f.rec)
		f.open(t)
		wt := f.adopted(t, task.ID, "api-d", "feat/d")
		gitOut(t, f.repo.Dir, "worktree", "remove", "--force", wt)
		gitOut(t, f.repo.Dir, "branch", "-D", "feat/d")
		f.rowGone(t, task.ID, "feat/d")
	})

	t.Run("unmerged branch keeps its row", func(t *testing.T) {
		f := newPassiveFixture(t, fakehost.New())
		task := createTask(t, f.app, "Gone", f.rec)
		f.open(t)
		wt := f.adopted(t, task.ID, "api-u", "feat/u")
		gitOut(t, f.repo.Dir, "worktree", "remove", wt)
		f.waitRow(t, task.ID, "feat/u", func(b adewire.Branch) bool { return b.Worktree == "" })
		settle()
		row, ok := f.rowNamed(t, task.ID, "feat/u")
		if !ok || row.Worktree != "" || row.BranchMissing {
			t.Fatalf("row = %+v (found %v), want live, no worktree, branch present", row, ok)
		}
		f.app.Contract(t, passiveScenario, "AdeTaskService.Board#goneKept", []adewire.Branch{row}, passiveMask)
	})

	t.Run("a row with a running session waits", func(t *testing.T) {
		f := newPassiveFixture(t, fakehost.New())
		task, l := f.app.StartAgent(t, "Busy", f.rec, "feat/busy")
		waitSession(t, f.app, l.SessionID, "running")
		f.open(t)
		row := f.waitRow(t, task.ID, "feat/busy", func(b adewire.Branch) bool { return b.Worktree != "" })
		gitOut(t, f.repo.Dir, "worktree", "remove", "--force", row.Worktree)
		gitOut(t, f.repo.Dir, "branch", "-D", "feat/busy")
		f.waitRow(t, task.ID, "feat/busy", func(b adewire.Branch) bool { return b.BranchMissing })
		settle()
		if _, ok := f.rowNamed(t, task.ID, "feat/busy"); !ok {
			t.Fatal("a row with a session left the task")
		}
	})

	t.Run("a stacked row moves onto the gone row's base", func(t *testing.T) {
		f := newPassiveFixture(t, fakehost.New())
		task := createTask(t, f.app, "Gone", f.rec)
		root := ade.TaskWorktreeRoot(f.app.Home, task.ID)
		f.open(t)
		parent := f.adopted(t, task.ID, "api-p", "feat/p")
		child := filepath.Join(root, "api-c")
		f.addWorktree(t, child, "feat/c", "feat/p")
		commitIn(t, child, "c.txt")
		f.waitRow(t, task.ID, "feat/c", func(b adewire.Branch) bool { return b.Worktree == child && b.Base == "feat/p" })
		gitOut(t, f.repo.Dir, "merge", "-q", "--ff-only", "feat/p")
		gitOut(t, f.repo.Dir, "worktree", "remove", parent)
		f.rowGone(t, task.ID, "feat/p")
		got := f.waitRow(t, task.ID, "feat/c", func(b adewire.Branch) bool { return b.BaseBranchID == "" })
		if got.Base != "feat/p" {
			t.Fatalf("child base = %q, want feat/p kept by name", got.Base)
		}
	})
}

// A lookup that misses runs one reconcile and retries, so a row git just made is found with no
// wait.
func TestRowLookupFlush(t *testing.T) {
	f := newPassiveFixture(t, fakehost.New())
	task := createTask(t, f.app, "Flush", f.rec)
	f.open(t)
	orch := agentmcp.SpaceCall{TaskID: task.ID, Role: agentmcp.RoleOrchestrator}
	wt := filepath.Join(ade.TaskWorktreeRoot(f.app.Home, task.ID), "api-flush")
	f.addWorktree(t, wt, "feat/flush", "main")
	// No wait for the debounced pass: the lookup reconciles first.
	res, err := f.app.W.AdeBoard.SetAgentBase(ctx, orch, agentmcp.SetBaseArgs{Repo: "api", Branch: "feat/flush", Base: "main"})
	if err != nil || res.Branch != "feat/flush" {
		t.Fatalf("branch.base = %+v, %v, want feat/flush", res, err)
	}
	wt2 := filepath.Join(ade.TaskWorktreeRoot(f.app.Home, task.ID), "api-flush2")
	f.addWorktree(t, wt2, "feat/flush2", "main")
	if _, err := f.app.W.AdeBoard.SendMessage(ctx, orch, "user", "look", "feat/flush2"); err != nil {
		t.Fatalf("message.send branch: %v", err)
	}

	_, err = f.app.W.AdeBoard.SetAgentBase(ctx, orch, agentmcp.SetBaseArgs{Repo: "api", Branch: "feat/nowhere", Base: "main"})
	if err == nil || !strings.Contains(err.Error(), "No created branch of yours matches") {
		t.Fatalf("branch.base on an unknown branch = %v, want the refusal text", err)
	}
}
