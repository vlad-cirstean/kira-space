package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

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

// exec git has no rebase: it points the agent at Bash.
func TestGitExecRefusesRebase(t *testing.T) {
	f, wt := newRebaseFixture(t)
	out, bad := f.git(t, "git -C "+wt+" rebase develop")
	if !bad || !strings.Contains(out, "runs locally") || !strings.Contains(out, "Nothing ran") {
		t.Fatalf("exec rebase = %q (error %v), want the local-git refusal", out, bad)
	}
	f.noApprovalItems(t)
}

// A repo the agent creates inside its worktree never supplies exec git's config: git runs in the
// worktree root, so `origin` stays the real remote.
func TestGitExecIgnoresNestedRepo(t *testing.T) {
	f, wt := newRebaseFixture(t)
	nested := filepath.Join(wt, "nested")
	if err := os.MkdirAll(nested, 0o755); err != nil {
		t.Fatal(err)
	}
	gitIn(t, nested, "init", "-q", "-b", "evil-only")
	gitIn(t, nested, "remote", "add", "origin", nested)
	gitIn(t, nested, "config", "core.sshCommand", "false")
	out, bad := f.git(t, "git -C "+nested+" ls-remote origin")
	if bad || !strings.Contains(out, "refs/heads/main") || strings.Contains(out, "evil-only") {
		t.Fatalf("ls-remote in a nested repo = %q (error %v), want the worktree repo's origin", out, bad)
	}
}
