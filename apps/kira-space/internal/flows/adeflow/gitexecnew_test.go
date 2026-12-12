package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/harness"
)

// A lease push always asks, and git's own lease check still refuses a remote commit the agent
// never fetched. Contract ade-git-exec: tests/ui/ade-v2-git-exec.spec.ts reads #forcePush.
func TestExecForcePush(t *testing.T) {
	f := newGateFixture(t)
	wt := f.addWorktree(t, "feat/lease", "main")
	gitIn(t, wt, "push", "-q", "-u", "origin", "feat/lease")
	gitIn(t, wt, "commit", "-q", "--amend", "-m", "amended")
	local := gitIn(t, wt, "rev-parse", "HEAD")

	// A plain push of the amended branch is refused by git, and --force is not offered.
	out, bad := f.git(t, "git -C "+wt+" push --force origin feat/lease")
	if !bad || !strings.Contains(out, "--force-with-lease") || !strings.Contains(out, "Nothing ran") {
		t.Fatalf("push --force = %q (error %v), want the lease hint", out, bad)
	}

	// Another clone moves the branch: the lease still names the old tip, so git refuses.
	mate := f.bare.Clone(filepath.Join(f.app.Work, "mate"))
	mate.Git("checkout", "-q", "feat/lease")
	mate.Commit("mate", map[string]string{"mate.txt": "m\n"})
	mate.Git("push", "-q", "origin", "feat/lease")
	mateTip := f.bare.Git("rev-parse", "feat/lease")
	gitIn(t, wt, "fetch", "-q", "origin")
	out, _ = f.ask(t, "git -C "+wt+" push --force-with-lease origin feat/lease", "ApprovalsService.List#forcePush", true)
	if strings.Contains(out, `"exitCode":0`) || f.bare.Git("rev-parse", "feat/lease") != mateTip {
		t.Fatalf("lease push over a moved remote = %s, want git to refuse and keep %s", out, mateTip)
	}

	// Rebased onto the remote tip, the lease holds and the push lands after an approval.
	gitIn(t, wt, "reset", "-q", "--hard", mateTip)
	if err := os.WriteFile(filepath.Join(wt, "n.txt"), []byte("n\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	gitIn(t, wt, "add", "n.txt")
	gitIn(t, wt, "commit", "-q", "-m", "n")
	gitIn(t, wt, "commit", "-q", "--amend", "-m", "n2")
	if out, bad := f.ask(t, "git -C "+wt+" push --force-with-lease origin feat/lease", "", true); bad {
		t.Fatalf("lease push = %s", out)
	}
	if got := f.bare.Git("rev-parse", "feat/lease"); got != gitIn(t, wt, "rev-parse", "HEAD") || got == local {
		t.Fatalf("remote tip = %s, want the amended local tip", got)
	}
}

// exec clones a loopback repo into the task folder, read only; local sources are refused.
func TestExecGitClone(t *testing.T) {
	f := newGateFixture(t)
	url, _ := flowharness.SmartHTTP(t, f.app.Work, "", "")
	f.bare.Git("config", "http.receivepack", "true")
	src := url + "/" + filepath.Base(f.bare.Dir)
	out := f.mustGit(t, "git clone "+src+" theirs")
	dest := ""
	if _, rest, ok := strings.Cut(out, "Cloning into '"); ok {
		dest, _, _ = strings.Cut(rest, "'")
	}
	if dest == "" || filepath.Base(filepath.Dir(dest)) != "clones" {
		t.Fatalf("clone result = %s, want a clones/theirs folder", out)
	}
	if _, err := os.Stat(filepath.Join(dest, "base.txt")); err != nil {
		t.Fatalf("clone has no checkout: %v", err)
	}
	for _, c := range []string{"git clone /tmp/anything", "git clone file:///tmp/anything", "git clone ext::sh", "git clone " + src + " theirs"} {
		if out, bad := f.git(t, c); !bad {
			t.Fatalf("%s = %s, want a refusal", c, out)
		}
	}
	f.noApprovalItems(t)
}

// Space agents get Bash for local git and none of the bookkeeping or network verbs; Docker host
// tasks keep plain git.
func TestAgentGitDenies(t *testing.T) {
	denies := harness.GitBookkeepingDenies()
	for _, want := range []string{"Bash(git worktree add:*)", "Bash(git switch:*)", "Bash(git branch -m:*)", "Bash(git push:*)", "Bash(git fetch:*)", "Bash(git clone:*)"} {
		found := false
		for _, d := range denies {
			found = found || d == want
		}
		if !found {
			t.Fatalf("denies %v lack %q", denies, want)
		}
	}
	for _, d := range denies {
		if strings.Contains(d, "git rebase") || strings.Contains(d, "git commit") || strings.Contains(d, "git add") {
			t.Fatalf("deny %q blocks local git the agent runs in Bash", d)
		}
	}
}
