package claude

import (
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/repocfg"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/repocfg/repocfgtest"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// TestAdeMergePrompt gives a real agent the Merge dialog's prompt under the merge grant: it merges
// the task branch into the integration branch in Bash and pushes it through exec.
func TestAdeMergePrompt(t *testing.T) {
	f := newAdeFixture(t, allowShell)
	f.repo.Git("checkout", "-q", "-b", "develop", "main")
	f.repo.Git("push", "-q", "origin", "develop")
	f.repo.Git("checkout", "-q", "-b", "feat/a", "main")
	f.repo.Commit("work a", map[string]string{"a.txt": "a\n"})
	f.repo.Git("push", "-q", "origin", "feat/a")
	f.repo.Checkout("main")
	rec, err := f.W.Repos.CodeRepos.Get(f.repoID)
	if err != nil || rec == nil {
		t.Fatalf("code repo %s: %v", f.repoID, err)
	}
	repocfgtest.Set(t, f.W.RepoConfig, rec.RepoID, func(rf *repocfg.File) { rf.IntegrationBranches = []string{"develop"} })

	prompt := llmprompts.AdeMergePrompt.Text(llmprompts.Defaults(), llmprompts.MergeVars{
		Repo: "api", Branch: "feat/work", Target: "develop", Remote: "origin", Push: true,
	})
	task, err := f.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{
		Title: "Merge", CodeRepoIDs: []string{f.repoID},
		Bases: map[string]adewire.BaseChoice{f.repoID: {Ref: "feat/a"}},
	})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	br, err := f.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: f.branchRow(t, task.ID).ID, Name: "feat/work"})
	if err != nil {
		t.Fatalf("SetTaskBranch: %v", err)
	}
	if err := f.W.AdeTask.BeginMerge(ctx, adewire.BeginMergeArgs{BranchID: br.ID, Target: "develop", Push: true}); err != nil {
		t.Fatalf("BeginMerge: %v", err)
	}
	// The push raises no card: it follows the owner's exec rules, and none ask. Any card counts.
	stop := answerApprovals(f.realApp, true)
	launch, err := f.W.AdeTask.StartBranch(ctx, adewire.StartBranchArgs{BranchID: br.ID, Message: prompt})
	if err != nil {
		t.Fatalf("StartBranch: %v", err)
	}
	_, mark := f.openLaunch(t, launch)
	f.waitTurns(t, mark, launch.TerminalID, 1)
	testx.WaitUntil(t, 2*time.Minute, func() bool {
		f.repo.Git("fetch", "-q", "origin")
		return strings.TrimSpace(f.repo.Git("show", "origin/develop:a.txt")) == "a"
	})
	if n := stop(); n != 0 {
		t.Fatalf("approvals answered = %d, want none for the merge push", n)
	}
	f.requireCostUnder(t)
}
