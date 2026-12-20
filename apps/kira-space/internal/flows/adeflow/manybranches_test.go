package adeflow_test

import (
	"os"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// The agent makes many branches of one repo; the first is the task's, the rest are temp. Contract
// ade-many-branches: tests/ui/ade-v2-many-branches.spec.ts.

const manyScenario = "ade-many-branches"

func (f *brFixture) rowNamed(t *testing.T, name string) adewire.Branch {
	t.Helper()
	for _, r := range branchesOf(t, f.app, f.task.ID) {
		if r.Name == name {
			return r
		}
	}
	t.Fatalf("no row %s", name)
	return adewire.Branch{}
}

func TestManyBranches(t *testing.T) {
	f := newRemoveFixture(t, []fakeagent.Action{{Name: "done"}})
	f.agentCreate(t, "api", "feat/main")
	var t3, t4, t2 adewire.Branch
	for _, n := range []string{"t1", "t2", "t3", "t4", "t5", "t6"} {
		b := f.agentCreate(t, "api", "feat/"+n)
		switch n {
		case "t2":
			t2 = b
		case "t3":
			t3 = b
		case "t4":
			t4 = b
		}
	}
	if err := os.WriteFile(filepath.Join(t3.Worktree, "wip.txt"), []byte("wip\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { return len(f.rowNamed(t, "feat/t3").Dirty) > 0 })
	for _, r := range f.sortedRows(t) {
		if r.Name == "" {
			continue
		}
		if want := r.Name != "feat/main"; r.Temp != want {
			t.Fatalf("%s temp = %v, want %v", r.Name, r.Temp, want)
		}
	}
	f.app.Contract(t, manyScenario, "AdeTaskService.Board#before", f.sortedRows(t), rowMask)

	if err := f.app.W.AdeTask.SetBranchTemp(ctx, adewire.SetBranchTempArgs{BranchID: t2.ID, Temp: false}); err != nil {
		t.Fatalf("SetBranchTemp: %v", err)
	}
	if f.rowNamed(t, "feat/t2").Temp {
		t.Fatal("feat/t2 still temp")
	}
	f.app.Contract(t, manyScenario, "AdeTaskService.Board#flipped", f.sortedRows(t), rowMask)

	// The agent removes only a folder; the branch stays unmerged, so the row stays and stays temp.
	gitOut(t, f.repo.Dir, "worktree", "remove", t4.Worktree)
	f.app.Contract(t, manyScenario, "AdeTaskService.Board#folderGone", f.sortedRows(t), rowMask)
	if r := f.rowNamed(t, "feat/t4"); !r.Temp {
		t.Fatal("feat/t4 lost temp")
	}
}
