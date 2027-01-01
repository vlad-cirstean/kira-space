package adeflow_test

import (
	"os"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/internal/flowtest"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Network git through exec, local git and worktrees in Bash.

var adoptMask = flowtest.Mask("id", "taskId", "branchId", "codeRepoId", "worktree", "addedAt", "tip", "base", "setup", "createdAt", "expiresAt", "session")

func newGitFixture(t *testing.T) *gitFixture {
	t.Helper()
	app := wireapp.New(t)
	repo, _ := app.CloneWithMain(filepath.Join(app.Work, "api"))
	api := app.ImportRepo(t, repo.Dir)
	task := createTask(t, app, "Fix login", api.ID)
	return &gitFixture{app: app, repo: repo, api: api.ID, task: task, sess: grantGit(t, app, "git-session", task.ID, repo.Dir)}
}

// Local git and worktrees are plain Bash; Kira follows. Contract ade-git-exec:
// tests/ui/ade-v2-git-exec.spec.ts reads these.
func TestStateGitBookkeeping(t *testing.T) {
	f := newGitFixture(t)
	var wt string

	t.Run("a Bash worktree names the draft row and adopts the folder", func(t *testing.T) {
		wt = f.addWorktree(t, "feat/login", "main")
		row := f.row(t)
		if row.Name != "feat/login" || row.Worktree != wt || row.Base != "main" {
			t.Fatalf("row = %q at %q on %q, want feat/login at %q on main", row.Name, row.Worktree, row.Base, wt)
		}
		// The conflict check runs behind the board, which reports "checking" until it ends.
		testx.WaitUntil(t, waitFor, func() bool { row = f.row(t); return row.ConflictCheck != "checking" })
		f.app.Contract(t, gitScenario, "AdeTaskService.Board#adopted", []adewire.Branch{row}, adoptMask)
	})

	t.Run("commit, diff and log run in Bash and the row follows", func(t *testing.T) {
		if err := os.WriteFile(filepath.Join(wt, "a.txt"), []byte("a\n"), 0o644); err != nil {
			t.Fatal(err)
		}
		gitIn(t, wt, "add", "a.txt")
		gitIn(t, wt, "commit", "-m", "add-a")
		testx.WaitUntil(t, waitFor, func() bool { return f.row(t).Ahead == 1 })
	})

	t.Run("a Bash worktree with a start branch stacks the row", func(t *testing.T) {
		other := f.addWorktree(t, "feat/b", "feat/login")
		var a, b adewire.Branch
		for _, br := range board(t, f.app).Branches {
			switch br.Name {
			case "feat/login":
				a = br
			case "feat/b":
				b = br
			}
		}
		if b.Base != "feat/login" || b.BaseBranchID != a.ID || b.Worktree != other {
			t.Fatalf("feat/b = base %q (%s) at %q, want base feat/login (%s) at %q", b.Base, b.BaseBranchID, b.Worktree, a.ID, other)
		}
	})
}

// Bash git outside state never rewrites a row; the board flags what moved: a folder left on
// another branch or a detached commit shows as detached, a removed branch as missing.
func TestGitBashChange(t *testing.T) {
	f := newGitFixture(t)
	wt := f.addWorktree(t, "feat/ext", "main")

	t.Run("switch in Bash flags the row without moving it", func(t *testing.T) {
		before := f.row(t)
		gitIn(t, wt, "switch", "-c", "feat/ext-2")
		testx.WaitUntil(t, waitFor, func() bool { return f.row(t).Detached != nil })
		row := f.row(t)
		if row.ID != before.ID || row.Name != "feat/ext" || row.Detached.Head != "feat/ext-2" {
			t.Fatalf("row = %q detached %+v, want feat/ext flagged with head feat/ext-2", row.Name, row.Detached)
		}
	})

	t.Run("a detached folder keeps the row and shows the mismatch", func(t *testing.T) {
		gitIn(t, wt, "switch", "--detach")
		testx.WaitUntil(t, waitFor, func() bool {
			row := f.row(t)
			return row.Detached != nil && row.Detached.Head == "" && row.ConflictCheck != "checking"
		})
		row := f.row(t)
		if row.Name != "feat/ext" {
			t.Fatalf("row = %q detached %+v, want feat/ext on a detached commit", row.Name, row.Detached)
		}
		f.app.Contract(t, gitScenario, "AdeTaskService.Board#detached", []adewire.Branch{row}, adoptMask)
	})

	t.Run("branch deleted in Bash flags the row", func(t *testing.T) {
		gitIn(t, f.repo.Dir, "worktree", "remove", "--force", wt)
		gitIn(t, f.repo.Dir, "branch", "-D", "feat/ext")
		testx.WaitUntil(t, waitFor, func() bool { return f.row(t).BranchMissing })
		f.app.Contract(t, gitScenario, "AdeTaskService.Board#missing", []adewire.Branch{f.row(t)}, adoptMask)
	})
}
