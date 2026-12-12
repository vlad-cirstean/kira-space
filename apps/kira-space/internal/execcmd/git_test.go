package execcmd

import (
	"errors"
	"strings"
	"testing"
)

// One table over verb, flag and refspec interplay: what is read, write, destructive or refused.
func TestParseGit(t *testing.T) {
	ok := []struct {
		cmd, op string
		effect  Effect
	}{
		{"git status -s", GitRead, Read},
		{"git -C /w/api log --oneline -n 5 main..HEAD", GitRead, Read},
		{"git branch", GitRead, Read},
		{"git branch -a --contains abc123", GitRead, Read},
		{"git branch fix-login main", GitBranchNew, Write},
		{"git branch -m old new", GitBranchRename, Write},
		{"git branch -d old", GitBranchDelete, Destructive},
		{"git branch -D old", GitBranchDelete, Destructive},
		{"git branch -u origin/main", GitBranchConfig, Write},
		{"git tag", GitRead, Read},
		{"git tag v1 abc", GitTagNew, Write},
		{"git tag -d v1", GitTagDelete, Destructive},
		{"git switch main", GitSwitch, Write},
		{"git switch -c fix main", GitSwitch, Write},
		{"git checkout -b fix", GitSwitch, Write},
		{"git checkout -- a.go b.go", GitTree, Write},
		{"git worktree list", GitRead, Read},
		{"git worktree add /w/wt_1 -b fix main", GitWorktreeAdd, Write},
		{"git worktree add /w/wt_1 fix", GitWorktreeAdd, Write},
		{"git worktree remove --force /w/wt_1", GitWorktreeRm, Destructive},
		{"git fetch origin", GitFetch, Write},
		{"git pull --ff-only", GitPull, Write},
		{"git push -u origin fix:fix", GitPush, Destructive},
		{"git push --delete origin old", GitPushDelete, Destructive},
		{"git merge --no-ff main", GitTree, Write},
		{"git cherry-pick abc", GitTree, Write},
		{"git revert abc", GitTree, Write},
		{"git stash list", GitRead, Read},
		{"git stash", GitTree, Write},
		{"git stash pop stash@{1}", GitTree, Write},
		{"git stash drop", GitTree, Destructive},
		{"git clean -n -d", GitRead, Read},
		{"git clean -f -d", GitTree, Destructive},
		{"git remote -v", GitRead, Read},
		{"git add -A", GitTree, Write},
	}
	for _, c := range ok {
		g, err := ParseGit(strings.Fields(c.cmd))
		if err != nil || g.Op != c.op || g.Effect != c.effect {
			t.Errorf("%s: op %q effect %q err %v, want %q %q", c.cmd, g.Op, g.Effect, err, c.op, c.effect)
		}
	}
	refused := []struct{ cmd, want string }{
		{"git reset --hard", "never rewritten"},
		{"git commit --amend -m x", "never rewritten"},
		{"git push --force origin fix", "never rewritten"},
		{"git push --force-with-lease origin fix", "never rewritten"},
		{"git push origin +fix", "never rewritten"},
		{"git push origin fix:+main", "never rewritten"},
		{"git push --mirror origin", "never rewritten"},
		{"git branch -f fix main", "never rewritten"},
		{"git branch -M new", "never rewritten"},
		{"git switch -C fix", "never rewritten"},
		{"git checkout -B fix", "never rewritten"},
		{"git tag -f v1", "never rewritten"},
		{"git reflog expire --all", "never rewritten"},
		{"git pull --rebase", "never rewritten"},
		{"git pull", "--ff-only"},
		{"git config --get remote.origin.url", "credentials"},
		{"git credential fill", "credentials"},
		{"git -c core.editor=x log", "not allowed"},
		{"git --git-dir=/x log", "not allowed"},
		{"git log --output=/etc/x", "not supported"},
		{"git diff --ext-diff", "not supported"},
		{"git remote add o https://u:p@h/r", "supports"},
		{"git push origin :old", "not accepted"},
		{"git clean", "needs -n"},
		{"git clean -fd", "write each flag as its own word (-f -d)"},
		{"git commit -mfix", "write each flag as its own word (-m fix)"},
		{"git log -n5", "write each flag as its own word (-n 5)"},
		{"git log -n 5 -n 6", "given twice"},
		{"git status --short --short", "given twice"},
		{"git submodule update", "not supported"},
		{"git rebase -i main", "needs an editor"},
		{"git rebase --exec true main", "runs shell commands"},
		{"git rebase --exec=true main", "runs shell commands"},
		{"git rebase -x true main", "runs shell commands"},
		{"git rebase --root", "whole history"},
		{"git rebase --update-refs main", "moves other branches"},
		{"git rebase -Xours main", "not supported"},
		{"git rebase main feat/x", "one upstream"},
		{"git rebase --onto", "needs a value"},
		{"git rebase", "needs an upstream"},
		{"git rebase --abort main", "no other argument"},
		{"git rebase --continue --skip", "one of"},
		{"git rebase --keep-base develop", "not supported"},
		{"git rebase --onto HEAD~1 HEAD", "not a branch"},
		{"git rebase --onto main HEAD~3", "not a branch"},
		{"git rebase @{1}", "not a branch"},
	}
	for _, c := range refused {
		_, err := ParseGit(strings.Fields(c.cmd))
		var r *Refusal
		if !errors.As(err, &r) || r.Escapable || !strings.Contains(err.Error(), c.want) {
			t.Errorf("%s: err %v, want a non-escapable refusal with %q", c.cmd, err, c.want)
		}
	}
	for _, c := range []struct{ cmd, onto, mode string }{
		{"git rebase main", "main", ""},
		{"git rebase --autostash develop", "develop", ""},
		{"git rebase --onto develop main", "develop", ""},
		{"git rebase --onto=develop main", "develop", ""},
		{"git rebase --continue", "", "continue"},
		{"git rebase --abort", "", "abort"},
		{"git rebase --skip", "", "skip"},
	} {
		g, err := ParseGit(strings.Fields(c.cmd))
		if err != nil || g.Op != GitRebase || g.Effect != Write || !g.Tree() || g.Onto != c.onto || g.Mode != c.mode {
			t.Errorf("%s: %+v %v, want onto %q mode %q", c.cmd, g, err, c.onto, c.mode)
		}
	}
	if g, err := ParseGit(strings.Fields("git rebase --onto main 0a1b2c3d")); err != nil || g.Effect != Destructive || g.Onto != "main" {
		t.Errorf("rebase onto an object id: %+v %v, want destructive", g, err)
	}
	g, err := ParseGit([]string{"git", "commit", "-m", "fix\nbody", "-a"})
	if err != nil || g.Op != GitTree {
		t.Errorf("commit: %+v %v", g, err)
	}
	if g, err := ParseGit(strings.Fields("git -C /w/api switch -c fix main")); err != nil || g.Dir != "/w/api" || g.Branch != "fix" || g.From != "main" || strings.Join(g.Argv, " ") != "switch -c fix main" {
		t.Errorf("switch -c: %+v %v", g, err)
	}
}
