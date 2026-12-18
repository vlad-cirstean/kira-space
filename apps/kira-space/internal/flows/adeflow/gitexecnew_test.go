package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// askOnPush sets the owner exec rule that makes every git push ask, until the test ends.
func (f *gitFixture) askOnPush(t *testing.T) {
	t.Helper()
	set := func(rules []execrules.Rule) {
		if _, err := f.app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecRules: &rules}}}); err != nil {
			t.Fatal(err)
		}
	}
	set([]execrules.Rule{{Action: execcmd.Ask, Tool: "git", Verbs: []string{"push"}, Targets: []string{"*"}, Effects: []string{"*"}}})
	t.Cleanup(func() { set([]execrules.Rule{}) })
}

// A push follows the owner's exec rules (here: git push asks), a plain --force passes through
// to git, and git's own lease check still refuses a remote commit the agent never fetched.
// Contract ade-git-exec: tests/ui/ade-v2-git-exec.spec.ts reads #forcePush.
func TestExecForcePush(t *testing.T) {
	f := newGateFixture(t)
	f.askOnPush(t)
	wt := f.addWorktree(t, "feat/lease", "main")
	gitIn(t, wt, "push", "-q", "-u", "origin", "feat/lease")
	gitIn(t, wt, "commit", "-q", "--amend", "-m", "amended")
	local := gitIn(t, wt, "rev-parse", "HEAD")

	// A plain --force reaches git, after the owner's rule asks.
	if out, bad := f.ask(t, "git -C "+wt+" push --force origin feat/lease", "", true); bad || f.bare.Git("rev-parse", "feat/lease") != local {
		t.Fatalf("push --force = %q (error %v), want the amended tip on the remote", out, bad)
	}

	// Another clone moves the branch: the lease still names the old tip, so git refuses.
	mate := f.bare.Clone(filepath.Join(f.app.Work, "mate"))
	mate.Git("checkout", "-q", "feat/lease")
	mate.Commit("mate", map[string]string{"mate.txt": "m\n"})
	mate.Git("push", "-q", "origin", "feat/lease")
	mateTip := f.bare.Git("rev-parse", "feat/lease")
	gitIn(t, wt, "fetch", "-q", "origin")
	out, _ := f.ask(t, "git -C "+wt+" push --force-with-lease origin feat/lease", "ApprovalsService.List#forcePush", true)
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
	// Outside the task folder: a sandboxed agent writes that folder, and the clone's git config
	// steers git run unsandboxed.
	if dest == "" || filepath.Base(filepath.Dir(dest)) != f.task.ID || filepath.Base(filepath.Dir(filepath.Dir(dest))) != ".clones" {
		t.Fatalf("clone result = %s, want .clones/%s/theirs under the task folders' root", out, f.task.ID)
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

// A clone's own config cannot widen the transports of exec fetch: the env allowlist wins over an
// `ext::` remote.
func TestExecGitCloneFetchPinsTransports(t *testing.T) {
	f := newGateFixture(t)
	url, _ := flowharness.SmartHTTP(t, f.app.Work, "", "")
	f.bare.Git("config", "http.receivepack", "true")
	out := f.mustGit(t, "git clone "+url+"/"+filepath.Base(f.bare.Dir)+" theirs")
	dest, _, _ := strings.Cut(strings.SplitN(out, "Cloning into '", 2)[1], "'")
	ran := filepath.Join(f.app.Work, "ext-ran")
	gitIn(t, dest, "config", "remote.origin.url", "ext::sh -c 'touch "+ran+"'")
	if out, _ := f.git(t, "git -C "+dest+" fetch"); !strings.Contains(out, "transport 'ext' not allowed") {
		t.Fatalf("fetch over ext:: = %s, want the transport refused", out)
	}
	if _, err := os.Stat(ran); err == nil {
		t.Fatal("ext:: remote command ran")
	}
}

// Git walks up from a folder of the clones root that is no clone: such a folder is no clone site,
// so a repo above the root (a dotfiles repo in the user's home) stays out of reach.
func TestExecGitCloneSiteNeedsClone(t *testing.T) {
	f := newGateFixture(t)
	url, _ := flowharness.SmartHTTP(t, f.app.Work, "", "")
	f.bare.Git("config", "http.receivepack", "true")
	remote := url + "/" + filepath.Base(f.bare.Dir)
	out := f.mustGit(t, "git clone "+remote+" theirs")
	dest, _, _ := strings.Cut(strings.SplitN(out, "Cloning into '", 2)[1], "'")
	root := filepath.Dir(dest)
	above := filepath.Dir(filepath.Dir(root))
	gitIn(t, above, "init", "-q")
	gitIn(t, above, "remote", "add", "origin", remote)
	if err := os.MkdirAll(filepath.Join(root, "plain"), 0o755); err != nil {
		t.Fatal(err)
	}
	for _, dir := range []string{root, filepath.Join(root, "plain")} {
		if out, bad := f.git(t, "git -C "+dir+" fetch"); !bad {
			t.Fatalf("git -C %s fetch = %s, want a refusal", dir, out)
		}
	}
	if _, err := os.Stat(filepath.Join(above, ".git", "FETCH_HEAD")); err == nil {
		t.Fatal("fetch ran in the repo above the clones folder")
	}
	f.mustGit(t, "git -C "+dest+" fetch")
}
