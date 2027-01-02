package claude

import (
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/repocfg"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// TestAdeMergePrompt gives a real agent the Merge dialog's prompt under the merge grant: it merges
// the task branch into the integration branch in Bash and pushes it.
func TestAdeMergePrompt(t *testing.T) {
	f := newAdeFixture(t, allowShell)
	f.repo.Git("checkout", "-q", "-b", "develop", "main")
	f.repo.Git("push", "-q", "origin", "develop")
	f.repo.Git("checkout", "-q", "-b", "feat/a", "main")
	f.repo.Commit("work a", map[string]string{"a.txt": "a\n"})
	f.repo.Git("push", "-q", "origin", "feat/a")
	f.repo.Checkout("main")
	f.setIntegrationBranches(t, "develop")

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

// setIntegrationBranches saves the fixture repo's first config file, as the settings page does.
func (f *adeFixture) setIntegrationBranches(t *testing.T, branches ...string) {
	t.Helper()
	view, err := f.W.RepoConfigSvc.File(repocfg.FileArgs{Path: f.repoPath})
	if err != nil || view.Exists {
		t.Fatalf("RepoConfig.File = %+v, %v, want no config yet", view, err)
	}
	text, err := configfs.RenderYAML(struct {
		Path                string   `json:"path"`
		IntegrationBranches []string `json:"integration_branches,omitempty"`
	}{filepath.Clean(f.repoPath), branches}, "")
	if err != nil {
		t.Fatalf("render repo config: %v", err)
	}
	if _, err := f.W.RepoConfigSvc.SaveFile(repocfg.SaveArgs{Path: f.repoPath, File: view.File, Text: string(text), BaseHash: view.Hash}); err != nil {
		t.Fatalf("RepoConfig.SaveFile: %v", err)
	}
}
