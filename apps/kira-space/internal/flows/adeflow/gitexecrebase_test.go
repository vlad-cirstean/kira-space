package adeflow_test

import (
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Rebase through exec records the row's new base. Contract ade-git-exec:
// tests/ui/ade-v2-git-exec.spec.ts reads Board#rebased and Board#rebased-main.

var execRebaseMask = flowharness.Mask("id", "taskId", "branchId", "codeRepoId", "worktree", "addedAt", "tip", "setup", "createdAt", "expiresAt", "session", "baseBranchId", "conflictCheck", "lastCommitAt")

// newRebaseFixture is a task with feat/x (one commit, feat.txt) in its own worktree; main has
// develop (one commit) and develop2 (a conflicting feat.txt) beside it.
func newRebaseFixture(t *testing.T) (*gitFixture, string) {
	t.Helper()
	f := newGitFixture(t)
	r := f.repo
	r.Git("checkout", "-q", "-b", "develop")
	r.Commit("dev", map[string]string{"dev.txt": "dev\n"})
	r.Git("checkout", "-q", "main")
	r.Git("checkout", "-q", "-b", "develop2")
	r.Commit("dev2", map[string]string{"feat.txt": "develop2\n"})
	r.Git("checkout", "-q", "main")
	wt := f.newWorktree(t)
	f.mustGit(t, "git -C "+r.Dir+" worktree add "+wt+" -b feat/x")
	if err := os.WriteFile(filepath.Join(wt, "feat.txt"), []byte("feat\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	f.mustGit(t, "git -C "+wt+" add feat.txt")
	f.mustGit(t, "git -C "+wt+" commit -m feat")
	return f, wt
}

func (f *gitFixture) waitBase(t *testing.T, want string) adewire.Branch {
	t.Helper()
	testx.WaitUntil(t, waitFor, func() bool { return f.rows(t)["feat/x"].Base == want })
	return f.rows(t)["feat/x"]
}

func TestGitExecRebase(t *testing.T) {
	t.Run("rebase onto develop records the base, --onto main moves it back", func(t *testing.T) {
		f, wt := newRebaseFixture(t)
		out := f.mustGit(t, "git -C "+wt+" rebase develop")
		if !strings.Contains(out, "base of feat/x is now develop") {
			t.Fatalf("rebase = %s, want the base note", out)
		}
		row := f.waitBase(t, "develop")
		if row.BasePendingFrom != "" || row.Behind != 0 || row.Ahead != 1 {
			t.Fatalf("row = base %q pending %q ahead %d behind %d, want develop, none, 1, 0", row.Base, row.BasePendingFrom, row.Ahead, row.Behind)
		}
		f.app.Contract(t, gitScenario, "AdeTaskService.Board#rebased", []adewire.Branch{row}, execRebaseMask)

		f.mustGit(t, "git -C "+wt+" rebase --onto main develop")
		row = f.waitBase(t, "main")
		f.app.Contract(t, gitScenario, "AdeTaskService.Board#rebased-main", []adewire.Branch{row}, execRebaseMask)
	})

	t.Run("conflict then continue records on completion", func(t *testing.T) {
		f, wt := newRebaseFixture(t)
		out, bad := f.git(t, "git -C "+wt+" rebase develop2")
		if bad || !strings.Contains(out, `"exitCode":1`) || !strings.Contains(out, "rebase stopped on conflicts") {
			t.Fatalf("conflicting rebase = %s (error %v), want exit 1 and the conflict note", out, bad)
		}
		if row := f.rows(t)["feat/x"]; row.Base != "main" {
			t.Fatalf("base = %q while the rebase is stopped, want main", row.Base)
		}
		if err := os.WriteFile(filepath.Join(wt, "feat.txt"), []byte("resolved\n"), 0o644); err != nil {
			t.Fatal(err)
		}
		f.mustGit(t, "git -C "+wt+" add feat.txt")
		out = f.mustGit(t, "git -C "+wt+" rebase --continue")
		if !strings.Contains(out, "base of feat/x is now develop2") {
			t.Fatalf("rebase --continue = %s, want the base note", out)
		}
		f.waitBase(t, "develop2")
	})

	t.Run("abort keeps the base and forgets the target", func(t *testing.T) {
		f, wt := newRebaseFixture(t)
		f.git(t, "git -C "+wt+" rebase develop2")
		f.mustGit(t, "git -C "+wt+" rebase --abort")
		if out, _ := f.git(t, "git -C "+wt+" rebase --continue"); strings.Contains(out, "is now") {
			t.Fatalf("rebase --continue after abort = %s, want no recorded base", out)
		}
		if row := f.rows(t)["feat/x"]; row.Base != "main" {
			t.Fatalf("base = %q, want main", row.Base)
		}
	})

	t.Run("an object id target asks, then leaves the base", func(t *testing.T) {
		f, wt := newRebaseFixture(t)
		out, bad := f.ask(t, "git -C "+wt+" rebase "+f.repo.Git("rev-parse", "develop"), "", true)
		if bad {
			t.Fatalf("rebase onto a sha = %s", out)
		}
		if !strings.Contains(out, "base unchanged") || !strings.Contains(out, "state branch.base") {
			t.Fatalf("rebase onto a sha = %s, want base unchanged and the state hint", out)
		}
		if row := f.rows(t)["feat/x"]; row.Base != "main" {
			t.Fatalf("base = %q, want main", row.Base)
		}
	})

	t.Run("a rebase ended outside exec leaves no stale target", func(t *testing.T) {
		f, wt := newRebaseFixture(t)
		f.repo.Git("checkout", "-q", "-b", "develop3", "main")
		f.repo.Commit("dev3", map[string]string{"feat.txt": "develop3\n"})
		f.repo.Git("checkout", "-q", "main")
		f.git(t, "git -C "+wt+" rebase develop2")
		gitIn(t, wt, "rebase", "--abort")
		if out, err := exec.Command("git", "-C", wt, "rebase", "develop3").CombinedOutput(); err == nil {
			t.Fatalf("rebase onto develop3 = %s, want a conflict", out)
		}
		if err := os.WriteFile(filepath.Join(wt, "feat.txt"), []byte("resolved\n"), 0o644); err != nil {
			t.Fatal(err)
		}
		f.mustGit(t, "git -C "+wt+" add feat.txt")
		out := f.mustGit(t, "git -C "+wt+" rebase --continue")
		if strings.Contains(out, "is now develop2") || !strings.Contains(out, "base unchanged") {
			t.Fatalf("rebase --continue = %s, want the stale target dropped", out)
		}
		if row := f.rows(t)["feat/x"]; row.Base != "main" {
			t.Fatalf("base = %q, want main", row.Base)
		}
	})

	t.Run("configured update-refs and rebase-merges stay off", func(t *testing.T) {
		f, wt := newRebaseFixture(t)
		f.repo.Git("branch", "mid") // sits on the feat commit; update-refs would move it
		gitIn(t, wt, "config", "rebase.updateRefs", "true")
		f.mustGit(t, "git -C "+wt+" rebase develop")
		if got, want := f.repo.Git("rev-parse", "mid"), f.repo.Git("rev-parse", "feat/x"); got == want {
			t.Fatalf("mid = %s moved with feat/x, want it left alone", got)
		}
	})

	t.Run("a pending Change base clears", func(t *testing.T) {
		f, wt := newRebaseFixture(t)
		id := f.rows(t)["feat/x"].ID
		if err := (&repos.AdeTaskRepo{DB: f.app.DB()}).SetBranchBase(id, "develop", "", "main"); err != nil {
			t.Fatal(err)
		}
		f.mustGit(t, "git -C "+wt+" rebase develop")
		testx.WaitUntil(t, waitFor, func() bool { return f.rows(t)["feat/x"].BasePendingFrom == "" })
		if row := f.rows(t)["feat/x"]; row.Base != "develop" {
			t.Fatalf("base = %q, want develop", row.Base)
		}
	})

	t.Run("a pushed branch is pointed at Force push", func(t *testing.T) {
		f, wt := newRebaseFixture(t)
		if out, bad := f.ask(t, "git -C "+wt+" push -u origin feat/x", "", true); bad {
			t.Fatalf("push = %s", out)
		}
		out := f.mustGit(t, "git -C "+wt+" rebase develop")
		if !strings.Contains(out, "Force push") || !strings.Contains(out, "state branch.push") {
			t.Fatalf("rebase of a pushed branch = %s, want the Force push note", out)
		}
	})

	t.Run("shapes and sites are gated and never ask", func(t *testing.T) {
		f, wt := newRebaseFixture(t)
		other := createTask(t, f.app, "Other", "flow", f.api)
		f2 := &gitFixture{app: f.app, repo: f.repo, api: f.api, task: other, sess: grantGit(t, f.app, "git-session-2", other.ID, f.repo.Dir)}
		wt2 := f2.newWorktree(t)
		f2.mustGit(t, "git -C "+f.repo.Dir+" worktree add "+wt2+" -b feat/other")
		for _, c := range []string{
			"git -C " + wt + " rebase -i main",
			"git -C " + wt + " rebase --exec true main",
			"git -C " + wt + " rebase --root",
			"git -C " + wt + " rebase --update-refs main",
			"git -C " + wt + " rebase main feat/x",
			"git -C " + wt + " rebase --onto HEAD~1 HEAD",
			"git -C " + f.repo.Dir + " rebase develop",
			"git -C " + wt2 + " rebase develop",
		} {
			out, bad := f.git(t, c)
			if !bad || !strings.Contains(out, "Nothing ran") {
				t.Fatalf("%s = %q (error %v), want a refusal", c, out, bad)
			}
		}
		f.noApprovalItems(t)
	})
}

func TestStateBranchBase(t *testing.T) {
	f, wt := newRebaseFixture(t)
	call := agentmcp.SpaceCall{TaskID: f.task.ID}
	set := func(args agentmcp.SetBaseArgs) (agentmcp.SetBaseResult, error) {
		return f.app.W.AdeBoard.SetAgentBase(ctx, call, args)
	}
	refused := func(args agentmcp.SetBaseArgs, want string) {
		t.Helper()
		_, err := set(args)
		if err == nil || !strings.Contains(err.Error(), want) {
			t.Fatalf("SetAgentBase(%+v) = %v, want a refusal with %q", args, err, want)
		}
	}

	refused(agentmcp.SetBaseArgs{Repo: "api", Base: "develop"}, "does not contain base develop")
	gitIn(t, wt, "rebase", "develop") // a rebase outside Kira, as Bash does
	refused(agentmcp.SetBaseArgs{Repo: "api", Base: "develop2"}, "does not contain base develop2")
	refused(agentmcp.SetBaseArgs{Repo: "api", Base: "nope"}, "names no branch")
	refused(agentmcp.SetBaseArgs{Repo: "api", Base: "feat/x"}, "its own base")
	res, err := set(agentmcp.SetBaseArgs{Repo: "api", Base: "develop"})
	if err != nil || res.Branch != "feat/x" || res.Base != "develop" {
		t.Fatalf("SetAgentBase = %+v, %v, want feat/x on develop", res, err)
	}
	f.waitBase(t, "develop")

	f.mustGit(t, "git -C "+f.repo.Dir+" worktree add "+f.newWorktree(t)+" -b feat/y")
	refused(agentmcp.SetBaseArgs{Repo: "api", Base: "develop"}, "several branches")
}
