package adeflow_test

import (
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Status at a glance: a session ends with committed work and an uncommitted file. Contract
// ade-status-glance: tests/ui/ade-v2-status-glance.spec.ts and tests/mobile/status-glance.spec.ts
// read it.

var glanceMask = flowharness.Mask("id", "agentSessionId", "terminalId", "taskId", "branchId", "stepId", "runId", "resumes", "cwd", "startedAt", "lastActiveAt", "codeRepoId", "worktree", "addedAt", "tip", "remoteTip", "setup", "lastCommitAt", "mergedAt", "dirtyToken")

func TestStatusGlanceEndedDirty(t *testing.T) {
	work := "printf 'one\\ntwo\\nthree\\n' > a.txt && git rm -q base.txt && git add -A && git commit -q -m work && echo wip > wip.txt"
	f := newTaskFixture(t, []fakeagent.Action{{Name: "done", Sh: work}})
	l := f.run(t, "feat/glance")

	// The state writer may have started the conflict check already: read the board once it settled.
	var br adewire.Branch
	testx.WaitUntil(t, waitFor, func() bool {
		br = branchOf(t, board(t, f.app), f.taskID, f.repoID)
		return br.ConflictCheck == "done"
	})
	if br.DiffStat == nil || *br.DiffStat != (adewire.BranchChanges{Files: 2, Added: 3, Deleted: 1}) {
		t.Fatalf("diffStat = %+v, want 2 files, +3 -1", br.DiffStat)
	}
	if len(br.Dirty) != 1 || br.Dirty[0].Path != "wip.txt" {
		t.Fatalf("dirty = %+v, want wip.txt", br.Dirty)
	}
	res, err := f.app.W.AdeTask.Sessions(ctx)
	if err != nil {
		t.Fatal(err)
	}
	var mine []adewire.Session
	for _, s := range res.Sessions {
		if s.BranchID == br.ID {
			mine = append(mine, s)
		}
	}
	if len(mine) == 0 || mine[0].ID != l.SessionID {
		t.Fatalf("sessions of the branch = %+v, want the launched one", mine)
	}
	for _, s := range mine {
		if s.State != "stopped" {
			t.Fatalf("session %+v, want stopped", s)
		}
	}
	f.app.Contract(t, "ade-status-glance", "AdeTaskService.Board#ended-dirty", []adewire.Branch{br}, glanceMask)
	f.app.Contract(t, "ade-status-glance", "AdeTaskService.Sessions#ended-dirty", res, glanceMask)

	t.Run("a commit clears the dirty set", func(t *testing.T) {
		commitIn(t, br.Worktree, "wip.txt")
		testx.WaitUntil(t, waitFor, func() bool {
			return len(branchOf(t, board(t, f.app), f.taskID, f.repoID).Dirty) == 0
		})
		if got := branchOf(t, board(t, f.app), f.taskID, f.repoID).DiffStat; got == nil || got.Files != 3 {
			t.Fatalf("diffStat after commit = %+v, want 3 files", got)
		}
	})
}
