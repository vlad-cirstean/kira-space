package adeflow_test

import (
	"strings"
	"testing"
)

// With default settings an exec push, a lease push and a remote delete raise no approval card and
// land on the remote. Contract ade-git-exec: tests/ui/ade-v2-git-exec.spec.ts reads #execPush.
func TestExecPushNoCard(t *testing.T) {
	f := newGateFixture(t)
	wt := f.addWorktree(t, "feat/x", "main")

	f.mustGit(t, "git -C "+wt+" push origin feat/x")
	if f.bare.Git("rev-parse", "feat/x") != gitIn(t, wt, "rev-parse", "HEAD") {
		t.Fatal("remote feat/x is not the local tip after push")
	}
	gitIn(t, wt, "commit", "-q", "--allow-empty", "--amend", "-m", "amended")
	f.mustGit(t, "git -C "+wt+" push --force-with-lease origin feat/x")
	if f.bare.Git("rev-parse", "feat/x") != gitIn(t, wt, "rev-parse", "HEAD") {
		t.Fatal("remote feat/x is not the amended tip after lease push")
	}
	f.mustGit(t, "git -C "+wt+" push origin --delete feat/x")
	if out := f.bare.Git("branch", "--list", "feat/x"); strings.TrimSpace(out) != "" {
		t.Fatalf("remote still lists feat/x: %q", out)
	}

	items, err := f.app.W.ApprovalsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	if len(items) != 0 {
		t.Fatalf("approval items = %d, want none", len(items))
	}
	f.app.Contract(t, gitScenario, "ApprovalsService.List#execPush", items)
}
