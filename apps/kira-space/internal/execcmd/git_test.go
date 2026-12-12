package execcmd

import (
	"errors"
	"strings"
	"testing"
)

// One table over verb, flag, refspec and clone-URL interplay: what is read, write, destructive or
// refused.
func TestParseGit(t *testing.T) {
	ok := []struct {
		cmd, op string
		effect  Effect
	}{
		{"git remote -v", GitRead, Read},
		{"git remote show origin", GitRead, Read},
		{"git ls-remote --heads origin main", GitRead, Read},
		{"git fetch origin", GitFetch, Write},
		{"git fetch --prune origin main:main", GitFetch, Write},
		{"git pull --ff-only", GitPull, Write},
		{"git push -u origin fix:fix", GitPush, Destructive},
		{"git push --delete origin old", GitPushDelete, Destructive},
		{"git push --force-with-lease origin fix", GitPush, Destructive},
		{"git push --force-with-lease=fix:0a1b2c3d origin fix", GitPush, Destructive},
		{"git clone https://github.com/o/r.git", GitClone, Write},
		{"git clone git@github.com:o/r.git mine", GitClone, Write},
		{"git clone ssh://git@host.example/o/r", GitClone, Write},
		{"git clone http://127.0.0.1:8080/o/r.git", GitClone, Write},
		{"git clone http://localhost/o/r.git", GitClone, Write},
	}
	for _, c := range ok {
		g, err := ParseGit(strings.Fields(c.cmd))
		if err != nil || g.Op != c.op || g.Effect != c.effect {
			t.Errorf("%s: op %q effect %q err %v, want %q %q", c.cmd, g.Op, g.Effect, err, c.op, c.effect)
		}
	}
	refused := []struct{ cmd, want string }{
		{"git status", "git status is local: run it in Bash"},
		{"git commit -m x", "git commit is local"},
		{"git rebase main", "git rebase is local"},
		{"git reset --hard", "git reset is local"},
		{"git branch", "git branch is local"},
		{"git checkout main", "git checkout is local"},
		{"git worktree add /w -b x", "use state worktree.add, branch.switch or branch.rename"},
		{"git switch -c fix", "use state worktree.add"},
		{"git checkout -b fix", "use state worktree.add"},
		{"git branch -m new", "use state worktree.add"},
		{"git branch fix main", "use state worktree.add"},
		{"git push --force origin fix", "Push with --force-with-lease"},
		{"git push -f origin fix", "Push with --force-with-lease"},
		{"git push --force-if-includes origin fix", "overwrites history"},
		{"git push --force-with-lease=a:zz origin fix", "not accepted"},
		{"git push --delete --force-with-lease origin fix", "takes no --force-with-lease"},
		{"git push origin +fix", "overwrites history"},
		{"git push origin fix:+main", "overwrites history"},
		{"git push --mirror origin", "overwrites history"},
		{"git pull --rebase", "overwrites history"},
		{"git pull", "--ff-only"},
		{"git fetch -f origin", "not supported"},
		{"git config --get remote.origin.url", "credentials"},
		{"git credential fill", "credentials"},
		{"git -c core.editor=x fetch", "not allowed"},
		{"git remote add o https://u:p@h/r", "supports"},
		{"git push origin :old", "not accepted"},
		{"git ls-remote https://h/r", "not a valid name"},
		{"git submodule update", "git submodule is local"},
		{"git frobnicate", "not supported"},
		{"git clone file:///tmp/r", "not accepted"},
		{"git clone /tmp/r", "not accepted"},
		{"git clone ../r", "not accepted"},
		{"git clone ext::sh", "not accepted"},
		{"git clone file:/tmp/r", "not accepted"},
		{"git clone http://example.com/o/r", "localhost only"},
		{"git clone https://u:p@example.com/o/r", "holds a password"},
		{"git clone git://example.com/o/r", "scheme"},
		{"git clone --depth 1 https://example.com/o/r", "no option"},
		{"git clone https://example.com/o/r a/b", "not a valid name"},
		{"git clone https://example.com/o/r ..", "not a valid name"},
		{"git clone -- https://example.com/o/r", "no option"},
	}
	for _, c := range refused {
		_, err := ParseGit(strings.Fields(c.cmd))
		var r *Refusal
		if !errors.As(err, &r) || r.Escapable || !strings.Contains(err.Error(), c.want) {
			t.Errorf("%s: err %v, want a non-escapable refusal with %q", c.cmd, err, c.want)
		}
	}
	g, err := ParseGit(strings.Fields("git clone git@github.com:o/r.git"))
	if err != nil || g.Target != "github.com/o/r" || g.Path != "r" || g.URL != "git@github.com:o/r.git" {
		t.Errorf("clone target: %+v %v", g, err)
	}
	g, err = ParseGit(strings.Fields("git push --force-with-lease=fix:0a1b2c3d origin fix"))
	if err != nil || !g.Lease || g.LeaseRef != "fix:0a1b2c3d" || g.Branch != "fix" {
		t.Errorf("lease: %+v %v", g, err)
	}
}

func TestParseGitState(t *testing.T) {
	g, err := ParseGitState(strings.Fields("git -C /w/api switch -c fix main"))
	if err != nil || g.Op != GitSwitch || g.Dir != "/w/api" || g.Branch != "fix" || g.From != "main" || !g.New || strings.Join(g.Argv, " ") != "switch -c fix main" {
		t.Errorf("switch -c: %+v %v", g, err)
	}
	if g, err = ParseGitState(strings.Fields("git worktree add /w/wt_1 -b fix main")); err != nil || g.Op != GitWorktreeAdd || g.Branch != "fix" || g.From != "main" || !g.New || g.Path != "/w/wt_1" {
		t.Errorf("worktree add -b: %+v %v", g, err)
	}
	if g, err = ParseGitState(strings.Fields("git worktree add /w/wt_1 fix")); err != nil || g.Branch != "fix" || g.New {
		t.Errorf("worktree add existing: %+v %v", g, err)
	}
	if g, err = ParseGitState(strings.Fields("git branch -m old new")); err != nil || g.Op != GitBranchRename || g.From != "old" || g.Branch != "new" {
		t.Errorf("branch -m: %+v %v", g, err)
	}
	for _, cmd := range []string{"git status", "git switch", "git worktree remove /w", "git branch -m", "git branch -m a b c"} {
		if _, err := ParseGitState(strings.Fields(cmd)); err == nil {
			t.Errorf("%s: accepted", cmd)
		}
	}
}
