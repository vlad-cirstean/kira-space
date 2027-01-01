package adeflow_test

import (
	"errors"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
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
	wt := filepath.Join(taskWorktreeRoot(f.app.Home, taskID), seg)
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
		if n := reconcileOps(t, f, "remove feat/m:"); n != 1 {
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

	// rm -rf leaves the worktree registered: git keeps reporting its path until a prune, which Kira
	// never runs.
	t.Run("a folder removed with rm leaves the task once merged", func(t *testing.T) {
		f := newPassiveFixture(t, fakehost.New())
		task := createTask(t, f.app, "Gone", f.rec)
		f.open(t)
		wt := f.adopted(t, task.ID, "api-rm", "feat/rm")
		if err := os.RemoveAll(wt); err != nil {
			t.Fatal(err)
		}
		gitOut(t, f.repo.Dir, "merge", "-q", "--ff-only", "feat/rm")
		f.rowGone(t, task.ID, "feat/rm")
	})

	t.Run("a folder removed with rm keeps an unmerged row", func(t *testing.T) {
		f := newPassiveFixture(t, fakehost.New())
		task := createTask(t, f.app, "Gone", f.rec)
		f.open(t)
		wt := f.adopted(t, task.ID, "api-rmu", "feat/rmu")
		if err := os.RemoveAll(wt); err != nil {
			t.Fatal(err)
		}
		gitOut(t, f.repo.Dir, "branch", "poke")
		f.waitRow(t, task.ID, "feat/rmu", func(b adewire.Branch) bool { return b.Worktree == "" })
		settle()
		if row, ok := f.rowNamed(t, task.ID, "feat/rmu"); !ok || row.BranchMissing {
			t.Fatalf("row = %+v (found %v), want live with its branch", row, ok)
		}
	})

	t.Run("a row with a running session waits", func(t *testing.T) {
		f := newPassiveFixture(t, fakehost.New())
		// The default fake agent exits at once; only a live one keeps its session running.
		f.app.Scenario(fakeagent.Scenario{Claude: map[string][]fakeagent.Action{"*": {{Name: "sleep"}}}})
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
		root := taskWorktreeRoot(f.app.Home, task.ID)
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
	grant, err := f.app.Test.AgentGrant(ctx, testseam.AgentGrantArgs{TaskID: task.ID, Role: agentmcp.RoleOrchestrator, Space: true})
	if err != nil {
		t.Fatalf("AgentGrant: %v", err)
	}
	agent := f.app.AgentTools(grant)
	send := func(branch string) error {
		t.Helper()
		res := await(t, callTool(agent, "state", map[string]any{"action": "message.send", "args": map[string]any{"to": "user", "text": "look", "branch": branch}}))
		if text := wireapp.ToolText(res); res.IsError || strings.Contains(text, "no branch named") {
			return errors.New(text)
		}
		return nil
	}
	// A row on the task puts its repo in the lookup's flush set.
	warm := filepath.Join(taskWorktreeRoot(f.app.Home, task.ID), "api-warm")
	f.addWorktree(t, warm, "feat/warm", "main")
	f.waitRow(t, task.ID, "feat/warm", func(b adewire.Branch) bool { return b.Worktree == warm })
	wt := filepath.Join(taskWorktreeRoot(f.app.Home, task.ID), "api-flush")
	f.addWorktree(t, wt, "feat/flush", "main")
	// No wait for the debounced pass: the lookup reconciles first.
	if err := send("feat/flush"); err != nil {
		t.Fatalf("message.send branch: %v", err)
	}
	wt2 := filepath.Join(taskWorktreeRoot(f.app.Home, task.ID), "api-flush2")
	f.addWorktree(t, wt2, "feat/flush2", "main")
	if err := send("feat/flush2"); err != nil {
		t.Fatalf("message.send branch: %v", err)
	}

	err = send("feat/nowhere")
	if err == nil || !strings.Contains(err.Error(), "no branch named") {
		t.Fatalf("message.send on an unknown branch = %v, want the refusal text", err)
	}
}
