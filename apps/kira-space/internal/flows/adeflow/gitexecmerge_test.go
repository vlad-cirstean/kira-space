package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/repocfg"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// The merge prompt names fetch and push through exec, merge in Bash and the target worktree through
// state; each exec and state step passes the gate while the dialog's grant holds, and none does
// without it.
func TestGitExecMerge(t *testing.T) {
	f := newGateFixture(t)
	other := f.bare.Clone(filepath.Join(f.app.Work, "other"))
	other.Git("checkout", "-q", "-b", "develop", "origin/main")
	other.Commit("develop work", map[string]string{"dev.txt": "dev\n"})
	other.Git("push", "-q", "origin", "develop")
	setRepoFile(t, f.app, f.api, func(rf *repocfg.File) { rf.IntegrationBranches = []string{"develop"} })

	wt := f.addWorktree(t, "feat/merge", "main")
	if err := os.WriteFile(filepath.Join(wt, "feat.txt"), []byte("feat\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	gitIn(t, wt, "add", "-A")
	gitIn(t, wt, "-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "-q", "-m", "feat")
	branch := f.rows(t)["feat/merge"]

	prompt := llmprompts.AdeMergePrompt.Text(llmprompts.Defaults(), llmprompts.MergeVars{
		Repo: "api", Branch: "feat/merge", Target: "develop", Remote: "origin", Push: true,
	})
	for _, s := range []string{
		"exec: git fetch origin",
		"state worktree.add with branch develop",
		"git merge --ff-only origin/develop",
		"git merge feat/merge",
		"git push origin develop",
	} {
		if !strings.Contains(prompt, s) {
			t.Fatalf("prompt lacks %q:\n%s", s, prompt)
		}
	}
	addTarget := func() (agentmcp.GitStateResult, error) {
		return f.app.W.AdeBoard.AddWorktree(ctx, f.call(), agentmcp.AddWorktreeArgs{Repo: "api", Branch: "develop"})
	}

	// Without a grant the integration branch is the repo's: no worktree, no push.
	if _, err := addTarget(); err == nil {
		t.Fatal("worktree.add of develop without a grant ran, want a refusal")
	}
	if err := f.app.W.AdeTask.BeginMerge(ctx, adewire.BeginMergeArgs{BranchID: branch.ID, Target: "main", Push: true}); err == nil {
		t.Fatal("BeginMerge accepted a target that is not an integration branch")
	}

	if err := f.app.W.AdeTask.BeginMerge(ctx, adewire.BeginMergeArgs{BranchID: branch.ID, Target: "develop", Push: true}); err != nil {
		t.Fatal(err)
	}
	f.mustGit(t, "git -C "+f.repo.Dir+" fetch origin")
	res, err := addTarget()
	if err != nil {
		t.Fatalf("worktree.add of develop under a grant: %v", err)
	}
	mergeWT := res.Worktree
	if _, ok := f.rows(t)["develop"]; ok {
		t.Fatal("the merge worktree became a branch row of the task")
	}
	gitIn(t, mergeWT, "merge", "--ff-only", "origin/develop")
	gitIn(t, mergeWT, "-c", "user.name=t", "-c", "user.email=t@example.com", "merge", "feat/merge")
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
	if out, bad := f.git(t, "git -C "+mergeWT+" push origin develop"); !bad {
		t.Fatalf("push after the grant ended = %s, want a refusal", out)
	}

	// EndMerge drops a live grant without recording a merge; ending again with none is fine.
	if err := f.app.W.AdeTask.BeginMerge(ctx, adewire.BeginMergeArgs{BranchID: branch.ID, Target: "develop", Push: true}); err != nil {
		t.Fatal(err)
	}
	if out, bad := f.ask(t, "git -C "+mergeWT+" push origin develop", "", true); bad {
		t.Fatalf("push under a fresh grant = %s, want it to run", out)
	}
	if err := f.app.W.AdeTask.EndMerge(ctx, adewire.BranchArgs{BranchID: branch.ID}); err != nil {
		t.Fatal(err)
	}
	if out, bad := f.git(t, "git -C "+mergeWT+" push origin develop"); !bad {
		t.Fatalf("push after EndMerge = %s, want a refusal", out)
	}
	if err := f.app.W.AdeTask.EndMerge(ctx, adewire.BranchArgs{BranchID: branch.ID}); err != nil {
		t.Fatalf("EndMerge without a grant: %v", err)
	}
}
