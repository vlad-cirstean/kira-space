package adeflow_test

import (
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/oplog"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Kira follows a row's base from git with no tool call. Contract ade-passive-base:
// tests/ui/ade-v2-passive-base.spec.ts and tests/mobile/passive-base.spec.ts read it.

const passiveBaseScenario = "ade-passive-base"

// settle outlasts the reconcile debounce (300 ms, at most 2 s late) after a ref move the board
// already shows.
func settle() { time.Sleep(2500 * time.Millisecond) }

// reconcileOps counts the ok agentReconcile op rows whose command starts with prefix.
func reconcileOps(t *testing.T, f *passiveFixture, prefix string) int {
	t.Helper()
	rows, err := f.app.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 500})
	if err != nil {
		t.Fatal(err)
	}
	n := 0
	for _, r := range rows {
		if r.Kind == "agentReconcile" && r.Status == oplog.StatusOK && r.Command != nil && strings.HasPrefix(*r.Command, prefix) {
			n++
		}
	}
	return n
}

func baseMoves(t *testing.T, f *passiveFixture, branch string) int {
	t.Helper()
	return reconcileOps(t, f, "base of "+branch+":")
}

// twoRows is a task with feat/parent and feat/child, each a commit off main, in the task folder.
func twoRows(t *testing.T, f *passiveFixture) (task adewire.Task, parent, child string) {
	t.Helper()
	task = createTask(t, f.app, "Stack", f.rec)
	root := taskWorktreeRoot(f.app.Home, task.ID)
	f.open(t)
	parent, child = filepath.Join(root, "parent", "api"), filepath.Join(root, "child", "api")
	f.addWorktree(t, parent, "feat/parent", "main")
	commitIn(t, parent, "p.txt")
	f.waitRow(t, task.ID, "feat/parent", func(b adewire.Branch) bool { return b.Worktree == parent })
	f.addWorktree(t, child, "feat/child", "main")
	commitIn(t, child, "c.txt")
	f.waitRow(t, task.ID, "feat/child", func(b adewire.Branch) bool { return b.Worktree == child })
	return task, parent, child
}

// waitChangeRequest waits until the board reads the branch's change request with that base ref.
func (f *passiveFixture) waitChangeRequest(t *testing.T, taskID, name, baseRef string) {
	t.Helper()
	testx.WaitUntil(t, waitFor, func() bool {
		row, ok := f.rowNamed(t, taskID, name)
		prs, err := f.app.W.AdeTask.ChangeRequests(ctx)
		return ok && err == nil && prs.Branches[row.ID].BaseRef == baseRef
	})
}

func TestPassiveBase(t *testing.T) {
	t.Run("rebase onto a task row is followed and undone", func(t *testing.T) {
		f := newPassiveFixture(t, fakehost.New())
		task, _, child := twoRows(t, f)
		if row, _ := f.rowNamed(t, task.ID, "feat/child"); row.BaseInferred {
			t.Fatalf("child = %+v, want main with no inferred mark", row)
		}
		gitOut(t, child, "rebase", "-q", "--onto", "feat/parent", "main", "feat/child")
		rebased := f.waitRow(t, task.ID, "feat/child", func(b adewire.Branch) bool { return b.Base == "feat/parent" && b.BaseInferred })
		f.app.Contract(t, passiveBaseScenario, "AdeTaskService.Board#rebased", []adewire.Branch{rebased}, passiveMask)
		testx.WaitUntil(t, waitFor, func() bool { return baseMoves(t, f, "feat/child") == 1 })

		gitOut(t, child, "rebase", "-q", "--onto", "main", "feat/parent", "feat/child")
		onMain := f.waitRow(t, task.ID, "feat/child", func(b adewire.Branch) bool { return b.Base != "feat/parent" })
		if onMain.BaseInferred {
			t.Fatalf("child = %+v, want main with no chip", onMain)
		}
		f.app.Contract(t, passiveBaseScenario, "AdeTaskService.Board#onMain", []adewire.Branch{onMain}, passiveMask)
		testx.WaitUntil(t, waitFor, func() bool { return baseMoves(t, f, "feat/child") == 2 })
	})

	t.Run("a start point outside the task is the base", func(t *testing.T) {
		f := newPassiveFixture(t, fakehost.New())
		task := createTask(t, f.app, "Develop", f.rec)
		root := taskWorktreeRoot(f.app.Home, task.ID)
		f.repo.Git("checkout", "-q", "-b", "develop", "main")
		f.repo.Commit("develop work", map[string]string{"dev.txt": "dev\n"})
		f.repo.Checkout("main")
		f.open(t)
		wt := filepath.Join(root, "d", "api")
		f.addWorktree(t, wt, "feat/d", "develop")
		commitIn(t, wt, "d.txt")
		f.waitRow(t, task.ID, "feat/d", func(b adewire.Branch) bool { return b.Base == "develop" && b.BaseInferred })

		f.repo.Checkout("develop")
		f.repo.Commit("develop moves on", map[string]string{"dev2.txt": "dev2\n"})
		f.repo.Checkout("main")
		commitIn(t, wt, "d2.txt")
		tip := gitOut(t, wt, "rev-parse", "HEAD")
		f.waitRow(t, task.ID, "feat/d", func(b adewire.Branch) bool { return b.Tip == tip })
		settle()
		if row, _ := f.rowNamed(t, task.ID, "feat/d"); row.Base != "develop" || !row.BaseInferred {
			t.Fatalf("feat/d = base %q inferred %v, want develop inferred", row.Base, row.BaseInferred)
		}
	})

	t.Run("a tie keeps the previous base", func(t *testing.T) {
		f := newPassiveFixture(t, fakehost.New())
		task := createTask(t, f.app, "Tie", f.rec)
		root := taskWorktreeRoot(f.app.Home, task.ID)
		f.open(t)
		a := filepath.Join(root, "a", "api")
		f.addWorktree(t, a, "feat/a", "main")
		commitIn(t, a, "a.txt")
		f.waitRow(t, task.ID, "feat/a", func(b adewire.Branch) bool { return b.Worktree == a })
		// Created from HEAD: git names no branch, so adoption guesses.
		b := filepath.Join(root, "b", "api")
		f.addWorktree(t, b, "feat/b", "HEAD")
		commitIn(t, b, "b.txt")
		f.waitRow(t, task.ID, "feat/b", func(x adewire.Branch) bool { return x.Worktree == b })
		commitIn(t, b, "b2.txt")
		tip := gitOut(t, b, "rev-parse", "HEAD")
		f.waitRow(t, task.ID, "feat/b", func(x adewire.Branch) bool { return x.Tip == tip })
		settle()
		if row, _ := f.rowNamed(t, task.ID, "feat/b"); row.Base == "feat/a" {
			t.Fatalf("feat/b base = %q, want main kept", row.Base)
		}
	})

	t.Run("change request base wins", func(t *testing.T) {
		forge := fakehost.New()
		f := newPassiveFixture(t, forge)
		task := createTask(t, f.app, "CR", f.rec)
		root := taskWorktreeRoot(f.app.Home, task.ID)
		f.repo.Git("branch", "develop", "main")
		f.open(t)
		wt := filepath.Join(root, "x", "api")
		f.addWorktree(t, wt, "feat/x", "main")
		commitIn(t, wt, "x.txt")
		f.waitRow(t, task.ID, "feat/x", func(b adewire.Branch) bool { return b.Worktree == wt })
		cr := githost.ChangeRequest{
			Number: 4, Title: "CR", State: "open", HeadRef: "feat/x", HeadOwner: "acme", BaseRef: "develop",
			URL: "https://forge.test/acme/api/pull/4", UpdatedAt: time.Now().UnixMilli(),
		}
		forge.AddChangeRequest(cr)
		gitOut(t, wt, "push", "-q", "origin", "feat/x")
		f.waitChangeRequest(t, task.ID, "feat/x", "develop")
		f.waitRow(t, task.ID, "feat/x", func(b adewire.Branch) bool { return b.Base == "develop" && b.BaseInferred })

		cr.BaseRef, cr.UpdatedAt = "main", time.Now().UnixMilli()
		forge.SetChangeRequest(cr)
		commitIn(t, wt, "x2.txt")
		gitOut(t, wt, "push", "-q", "origin", "feat/x")
		f.waitChangeRequest(t, task.ID, "feat/x", "main")
		f.waitRow(t, task.ID, "feat/x", func(b adewire.Branch) bool { return b.Base != "develop" })
	})

	t.Run("owner edit wins", func(t *testing.T) {
		f := newPassiveFixture(t, fakehost.New())
		task, _, child := twoRows(t, f)
		f.repo.Git("branch", "develop", "main")
		f.repo.Git("push", "-q", "origin", "develop")
		row, _ := f.rowNamed(t, task.ID, "feat/child")
		if _, err := f.app.W.AdeTask.AskOrchestrator(ctx, adewire.AskArgs{BranchID: row.ID, Request: adewire.RequestChangeBase, Onto: &adewire.BaseChoice{Ref: "develop"}}); err != nil {
			t.Fatalf("AskOrchestrator: %v", err)
		}
		f.waitRow(t, task.ID, "feat/child", func(b adewire.Branch) bool { return b.Base == "develop" })
		gitOut(t, child, "rebase", "-q", "--onto", "feat/parent", "main", "feat/child")
		tip := gitOut(t, child, "rev-parse", "HEAD")
		f.waitRow(t, task.ID, "feat/child", func(b adewire.Branch) bool { return b.Tip == tip })
		settle()
		if got, _ := f.rowNamed(t, task.ID, "feat/child"); got.Base != "develop" || got.BaseInferred {
			t.Fatalf("child = base %q inferred %v, want the owner's develop", got.Base, got.BaseInferred)
		}
	})

	t.Run("a draft base set by the owner survives adoption", func(t *testing.T) {
		f := newPassiveFixture(t, fakehost.New())
		task := createTask(t, f.app, "Draft", f.rec)
		root := taskWorktreeRoot(f.app.Home, task.ID)
		f.repo.Git("branch", "develop", "main")
		f.repo.Git("push", "-q", "origin", "develop")
		f.open(t)
		draft := branchesOf(t, f.app, task.ID)[0]
		if err := f.app.W.AdeTask.SetBranchBase(ctx, adewire.SetBranchBaseArgs{BranchID: draft.ID, Base: adewire.BaseChoice{Ref: "develop"}}); err != nil {
			t.Fatal(err)
		}
		wt := filepath.Join(root, "n", "api")
		f.addWorktree(t, wt, "feat/n", "main")
		got := f.waitRow(t, task.ID, "feat/n", func(b adewire.Branch) bool { return b.Worktree == wt })
		if got.ID != draft.ID || got.Base != "develop" || got.BaseInferred {
			t.Fatalf("row = %+v, want the draft on develop, set by the owner", got)
		}
	})
}
