package adeflow_test

import (
	"strings"
	"testing"
)

// A push from any folder names a branch on this task, never a name the repo reserves or another
// task owns.
func TestGitExecPushScope(t *testing.T) {
	f := newGateFixture(t)
	f.repo.Branch("feat/other", "main")
	f.repo.Git("push", "-q", "origin", "main")
	path := f.addWorktree(t, "feat/mine", "main")
	tip := f.bare.Git("rev-parse", "main")

	for _, c := range []struct{ cmd, want string }{
		{"push origin main", "push needs a branch on this task"},
		{"push origin feat/other", "push needs a branch on this task"},
		{"push origin feat/mine:main", "belongs to the repo"},
		{"push origin feat/mine:refs/heads/main", "belongs to the repo"},
		{"push origin heads/main", "push needs a branch on this task"},
	} {
		for _, dir := range []string{f.repo.Dir, path} {
			out, bad := f.git(t, "git -C "+dir+" "+c.cmd)
			if !bad || !strings.Contains(out, c.want) {
				t.Fatalf("%s in %s = %q (error %v), want %q", c.cmd, dir, out, bad, c.want)
			}
		}
	}
	if got := f.bare.Git("rev-parse", "main"); got != tip {
		t.Fatalf("origin main moved from %s to %s", tip, got)
	}
	if out, bad := f.ask(t, "git -C "+f.repo.Dir+" push origin feat/mine", "", true); bad {
		t.Fatalf("push of the task's own branch from the main checkout = %s", out)
	}
}
