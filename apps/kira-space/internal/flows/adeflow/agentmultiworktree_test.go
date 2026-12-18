package adeflow_test

import (
	"os"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// An agent names one of several branches of one repo; contract ade-agent-multi-worktree:
// tests/ui/ade-v2-agent-multi-worktree.spec.ts.

const multiScenario = "ade-agent-multi-worktree"

// sortedRows are the task's rows by name, the order the contract stores.
func (f *brFixture) sortedRows(t *testing.T) []adewire.Branch {
	t.Helper()
	rows := branchesOf(t, f.app, f.task.ID)
	slices.SortFunc(rows, func(a, b adewire.Branch) int { return strings.Compare(a.Name, b.Name) })
	return rows
}

// The agent removes one of two branches of one repo in Bash; Kira drops its row.
func TestAgentMultiWorktree(t *testing.T) {
	f := newRemoveFixture(t, []fakeagent.Action{{Name: "done"}})
	one := f.agentCreate(t, "api", "feat/one")
	two := f.agentCreate(t, "api", "feat/two")
	f.app.Contract(t, multiScenario, "AdeTaskService.Board#before", f.sortedRows(t), rowMask)
	gitOut(t, f.repo.Dir, "worktree", "remove", two.Worktree)
	gitOut(t, f.repo.Dir, "branch", "-D", "feat/two")
	testx.WaitUntil(t, waitFor, func() bool {
		for _, r := range branchesOf(t, f.app, f.task.ID) {
			if r.Name == "feat/two" {
				return false
			}
		}
		return true
	})
	gone(t, two.Worktree)
	if _, err := os.Stat(one.Worktree); err != nil {
		t.Fatalf("feat/one lost its worktree: %v", err)
	}
	f.app.Contract(t, multiScenario, "AdeTaskService.Board#afterRemove", f.sortedRows(t), rowMask)
}
