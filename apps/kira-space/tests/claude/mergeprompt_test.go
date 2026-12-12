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
	f := newAdeFixture(t, nil)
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
	step := "  - id: two\n    name: two\n    kind: agent\n    runs_on: each repo\n    timeout: 8m\n    allowed_tools: [\"Bash\"]\n    prompt: |\n"
	for _, line := range strings.Split(prompt, "\n") {
		step += "      " + line + "\n"
	}
	step += "      Then call state with action step.finish and args status done.\n"
	f.saveWorkflow(t, "flow", agentStepYAML+step+manualStepYAML)

	// Step one only creates feat/work off feat/a; the merge step then runs under the grant.
	task, err := f.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{
		Title: "Merge", CodeRepoIDs: []string{f.repoID}, WorkflowID: "flow",
		Bases: map[string]adewire.BaseChoice{f.repoID: {Ref: "feat/a"}},
	})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	b, err := f.W.AdeTask.Board(ctx)
	if err != nil {
		t.Fatal(err)
	}
	var branchID string
	for _, br := range b.Branches {
		if br.TaskID == task.ID {
			branchID = br.ID
		}
	}
	if _, err := f.W.AdeTask.StartRun(ctx, adewire.StartRunArgs{TaskID: task.ID, BranchNames: map[string]string{branchID: "feat/work"}}); err != nil {
		t.Fatalf("StartRun: %v", err)
	}
	// The branch is named once step one starts; the grant lands before step two's agent runs.
	if err := f.W.AdeTask.BeginMerge(ctx, adewire.BeginMergeArgs{BranchID: branchID, Target: "develop", Push: true}); err != nil {
		t.Fatalf("BeginMerge: %v", err)
	}
	// The push is a write the user approves in the dialog's session; the test answers for them.
	stop := answerApprovals(f.realApp, true)
	defer stop()
	var run adewire.Run
	testx.WaitUntil(t, 8*time.Minute, func() bool {
		b, err := f.W.AdeTask.Board(ctx)
		if err != nil {
			return false
		}
		for _, tk := range b.Tasks {
			for _, r := range tk.Runs {
				if tk.ID == task.ID && r.StepID == "two" && r.State != "running" && r.State != "queued" {
					run = r
					return true
				}
			}
		}
		return false
	})
	log := f.runLog(t, run.ID)
	if run.State != "done" {
		t.Fatalf("run = %+v, want done; log:\n%s", run, tail(log, 3000))
	}
	f.repo.Git("fetch", "-q", "origin")
	if got := f.repo.Git("show", "origin/develop:a.txt"); strings.TrimSpace(got) != "a" {
		t.Fatalf("origin/develop:a.txt = %q, want the merged file; log:\n%s", got, tail(log, 3000))
	}
	f.requireCostUnder(t)
}
