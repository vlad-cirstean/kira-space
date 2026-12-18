package adeflow_test

import (
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/agentsandbox/sandboxtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

// An agent under the task's sandbox holds one branch of the task: no remote command runs through
// exec, since exec spawns git outside the sandbox.
func TestGitExecSandboxedTask(t *testing.T) {
	fake := &sandboxtest.Fake{Dir: t.TempDir()}
	sf := newSupFixture(t, []fakeagent.Action{{WaitFile: filepath.Join(t.TempDir(), "never")}}, flowharness.WithSandbox(fake))
	sf.start(t)
	app := sf.app
	repoDir := filepath.Join(app.Work, "api")
	f := &gitFixture{app: app, api: sf.repoID, task: sf.task, sess: grantGit(t, app, "git-session", sf.task.ID, repoDir)}
	path := f.addWorktree(t, "feat/held", "main")

	wt := branchOf(t, board(t, app), sf.task.ID, sf.repoID).Worktree
	sd := adewire.LaunchSandbox{Access: adewire.SandboxWrite}
	if _, err := app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: sf.task.ID, Patch: adewire.TaskPatch{Sandbox: &sd}}); err != nil {
		t.Fatalf("UpdateTask sandbox: %v", err)
	}
	if _, err := app.W.AdeBoard.LaunchAgent(ctx, sf.orch, agentmcp.LaunchAgentArgs{Name: "writer", Worktree: wt, Prompt: "look"}); err != nil {
		t.Fatalf("agent.spawn: %v", err)
	}

	t.Run("remote commands run in a sandboxed task", func(t *testing.T) {
		for _, c := range []string{"fetch origin", "push origin feat/held", "push origin --delete feat/held"} {
			for _, dir := range []string{repoDir, path} {
				out, bad := f.git(t, "git -C "+dir+" "+c)
				if bad || strings.Contains(out, "Nothing ran") {
					t.Fatalf("%s in %s = %q (error %v), want it to run", c, dir, out, bad)
				}
			}
		}
	})
}

// A push from any folder runs; a name the repo reserves or another task owns only adds a note.
func TestGitExecPushScope(t *testing.T) {
	f := newGateFixture(t)
	f.repo.Branch("feat/other", "main")
	f.repo.Git("push", "-q", "origin", "main")
	path := f.addWorktree(t, "feat/mine", "main")
	tip := f.bare.Git("rev-parse", "main")

	for _, c := range []struct{ cmd, note string }{
		{"push origin main", "main branch"},
		{"push origin feat/other", ""},
		{"push origin feat/mine:main", "main branch"},
		{"push origin feat/mine:refs/heads/main", "main branch"},
		{"push origin heads/main", "main branch"},
	} {
		for _, dir := range []string{f.repo.Dir, path} {
			out, bad := f.git(t, "git -C "+dir+" "+c.cmd)
			if bad || strings.Contains(out, "Nothing ran") || (c.note != "") != strings.Contains(out, "note:") || !strings.Contains(out, c.note) {
				t.Fatalf("%s in %s = %q (error %v), want it to run with note %q", c.cmd, dir, out, bad, c.note)
			}
		}
	}
	if got := f.bare.Git("rev-parse", "main"); got != tip {
		t.Fatalf("origin main moved from %s to %s", tip, got)
	}
	if out, bad := f.git(t, "git -C "+f.repo.Dir+" push origin feat/mine"); bad {
		t.Fatalf("push of the task's own branch from the main checkout = %s", out)
	}
}
