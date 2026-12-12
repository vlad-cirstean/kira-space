package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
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
	wt := f.addWorktree(t, "feat/x", "main")
	if err := os.WriteFile(filepath.Join(wt, "feat.txt"), []byte("feat\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	gitIn(t, wt, "add", "feat.txt")
	gitIn(t, wt, "commit", "-m", "feat")
	return f, wt
}

func (f *gitFixture) waitBase(t *testing.T, want string) adewire.Branch {
	t.Helper()
	testx.WaitUntil(t, waitFor, func() bool { return f.rows(t)["feat/x"].Base == want })
	return f.rows(t)["feat/x"]
}

// Rebase is plain Bash; Kira never detects a new base from it. state branch.base records one,
// and the board shows it. Contract ade-git-exec: tests/ui/ade-v2-git-exec.spec.ts reads
// Board#rebased and Board#rebased-main.
func TestBashRebaseBase(t *testing.T) {
	f, wt := newRebaseFixture(t)
	call := agentmcp.SpaceCall{TaskID: f.task.ID}

	gitIn(t, wt, "rebase", "develop")
	time.Sleep(300 * time.Millisecond) // a watcher pass that would auto-detect has had its chance
	if row := f.rows(t)["feat/x"]; row.Base != "main" {
		t.Fatalf("base = %q after a Bash rebase, want main until state branch.base", row.Base)
	}
	if _, err := f.app.W.AdeBoard.SetAgentBase(ctx, call, agentmcp.SetBaseArgs{Repo: "api", Base: "develop"}); err != nil {
		t.Fatal(err)
	}
	row := f.waitBase(t, "develop")
	if row.BasePendingFrom != "" || row.Behind != 0 || row.Ahead != 1 {
		t.Fatalf("row = base %q pending %q ahead %d behind %d, want develop, none, 1, 0", row.Base, row.BasePendingFrom, row.Ahead, row.Behind)
	}
	f.app.Contract(t, gitScenario, "AdeTaskService.Board#rebased", []adewire.Branch{row}, execRebaseMask)

	gitIn(t, wt, "rebase", "--onto", "main", "develop")
	if _, err := f.app.W.AdeBoard.SetAgentBase(ctx, call, agentmcp.SetBaseArgs{Repo: "api", Base: "main"}); err != nil {
		t.Fatal(err)
	}
	row = f.waitBase(t, "main")
	f.app.Contract(t, gitScenario, "AdeTaskService.Board#rebased-main", []adewire.Branch{row}, execRebaseMask)
}

// exec git has no rebase: it points the agent at Bash.
func TestGitExecRefusesRebase(t *testing.T) {
	f, wt := newRebaseFixture(t)
	out, bad := f.git(t, "git -C "+wt+" rebase develop")
	if !bad || !strings.Contains(out, "is local") || !strings.Contains(out, "Nothing ran") {
		t.Fatalf("exec rebase = %q (error %v), want the local-git refusal", out, bad)
	}
	f.noApprovalItems(t)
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

	f.addWorktree(t, "feat/y", "main")
	refused(agentmcp.SetBaseArgs{Repo: "api", Base: "develop"}, "several branches")
}
