package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/repocfg"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// The merge prompt names the git commands an agent runs through exec; each one passes the gate
// while the dialog's grant holds, and none does without it.
func TestGitExecMerge(t *testing.T) {
	f := newGateFixture(t)
	other := f.bare.Clone(filepath.Join(f.app.Work, "other"))
	other.Git("checkout", "-q", "-b", "develop", "origin/main")
	other.Commit("develop work", map[string]string{"dev.txt": "dev\n"})
	other.Git("push", "-q", "origin", "develop")
	setRepoFile(t, f.app, f.api, func(rf *repocfg.File) { rf.IntegrationBranches = []string{"develop"} })

	wt := f.newWorktree(t)
	f.mustGit(t, "git -C "+f.repo.Dir+" worktree add "+wt+" -b feat/merge")
	if err := os.WriteFile(filepath.Join(wt, "feat.txt"), []byte("feat\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	gitIn(t, wt, "add", "-A")
	gitIn(t, wt, "-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "-q", "-m", "feat")
	branch := f.rows(t)["feat/merge"]

	prompt := llmprompts.AdeMergePrompt.Text(llmprompts.Defaults(), llmprompts.MergeVars{
		Repo: "api", Branch: "feat/merge", Target: "develop", Remote: "origin", Push: true,
	})
	mergeWT := f.newWorktree(t)
	steps := []string{
		"git fetch origin",
		"git worktree add PATH develop",
		"git merge --ff-only origin/develop",
		"git merge feat/merge",
		"git push origin develop",
	}
	for _, s := range steps {
		if !strings.Contains(prompt, s) {
			t.Fatalf("prompt lacks %q:\n%s", s, prompt)
		}
	}

	// Without a grant the integration branch is the repo's: no worktree, no push.
	if out, bad := f.git(t, "git -C "+f.repo.Dir+" worktree add "+mergeWT+" develop"); !bad {
		t.Fatalf("worktree add of develop without a grant = %s, want a refusal", out)
	}
	if err := f.app.W.AdeTask.BeginMerge(ctx, adewire.BeginMergeArgs{BranchID: branch.ID, Target: "main", Push: true}); err == nil {
		t.Fatal("BeginMerge accepted a target that is not an integration branch")
	}

	if err := f.app.W.AdeTask.BeginMerge(ctx, adewire.BeginMergeArgs{BranchID: branch.ID, Target: "develop", Push: true}); err != nil {
		t.Fatal(err)
	}
	// state.yaml names the folder for the target's worktree, though the task's branch has its own.
	stateYAML(t, f.app, f.task.ID, func(d map[string]any) bool {
		repos, _ := d["repos"].([]any)
		for _, r := range repos {
			if m, _ := r.(map[string]any); m["worktree"] != "" && m["nextWorktree"] != nil {
				return true
			}
		}
		return false
	})
	f.mustGit(t, "git -C "+f.repo.Dir+" fetch origin")
	f.mustGit(t, "git -C "+f.repo.Dir+" worktree add "+mergeWT+" develop")
	if _, ok := f.rows(t)["develop"]; ok {
		t.Fatal("the merge worktree became a branch row of the task")
	}
	f.mustGit(t, "git -C "+mergeWT+" merge --ff-only origin/develop")
	f.mustGit(t, "git -C "+mergeWT+" merge feat/merge")
	if out, bad := f.git(t, "git -C "+mergeWT+" switch main"); !bad {
		t.Fatalf("switch in the merge worktree = %s, want a refusal", out)
	}
	if out, bad := f.git(t, "git -C "+mergeWT+" push origin main"); !bad {
		t.Fatalf("push of another branch from the merge worktree = %s, want a refusal", out)
	}
	if out, bad := f.ask(t, "git -C "+mergeWT+" push origin develop", "", true); bad {
		t.Fatalf("push of develop = %s, want it to run", out)
	}
	if got := f.bare.Git("rev-parse", "refs/heads/develop"); got != gitIn(t, mergeWT, "rev-parse", "HEAD") {
		t.Fatalf("origin develop = %s, want the merged tip", got)
	}

	if err := f.app.W.AdeTask.RecordMerge(ctx, adewire.RecordMergeArgs{BranchID: branch.ID, Target: "develop"}); err != nil {
		t.Fatal(err)
	}
	// RecordMerge ends the grant.
	if out, bad := f.git(t, "git -C "+mergeWT+" merge feat/merge"); !bad {
		t.Fatalf("merge after the grant ended = %s, want a refusal", out)
	}

	// EndMerge drops a live grant without recording a merge; ending again with none is fine.
	if err := f.app.W.AdeTask.BeginMerge(ctx, adewire.BeginMergeArgs{BranchID: branch.ID, Target: "develop", Push: true}); err != nil {
		t.Fatal(err)
	}
	if out, bad := f.git(t, "git -C "+mergeWT+" merge feat/merge"); bad {
		t.Fatalf("merge under a fresh grant = %s, want it to run", out)
	}
	if err := f.app.W.AdeTask.EndMerge(ctx, adewire.BranchArgs{BranchID: branch.ID}); err != nil {
		t.Fatal(err)
	}
	if out, bad := f.git(t, "git -C "+mergeWT+" merge feat/merge"); !bad {
		t.Fatalf("merge after EndMerge = %s, want a refusal", out)
	}
	if err := f.app.W.AdeTask.EndMerge(ctx, adewire.BranchArgs{BranchID: branch.ID}); err != nil {
		t.Fatalf("EndMerge without a grant: %v", err)
	}
}
