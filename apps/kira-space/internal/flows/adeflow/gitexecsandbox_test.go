package adeflow_test

import (
	"os"
	"os/exec"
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
// exec, since exec spawns git outside the sandbox, and no repo hook runs.
func TestGitExecSandboxedTask(t *testing.T) {
	fake := &sandboxtest.Fake{Dir: t.TempDir()}
	sf := newSupFixture(t, []fakeagent.Action{{WaitFile: filepath.Join(t.TempDir(), "never")}}, flowharness.WithSandbox(fake))
	sf.start(t)
	app := sf.app
	repoDir := filepath.Join(app.Work, "api")
	f := &gitFixture{app: app, api: sf.repoID, task: sf.task, sess: grantGit(t, app, "git-session", sf.task.ID, repoDir)}
	path := f.addWorktree(t, "feat/held", "main")

	marker := filepath.Join(app.Work, "hook-ran")
	hooks := filepath.Join(app.Work, "hooks")
	if err := os.MkdirAll(hooks, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(hooks, "pre-push"), []byte("#!/bin/sh\ntouch "+marker+"\n"), 0o755); err != nil {
		t.Fatal(err)
	}
	if out, err := exec.Command("git", "-C", repoDir, "config", "core.hooksPath", hooks).CombinedOutput(); err != nil {
		t.Fatalf("git config: %v\n%s", err, out)
	}
	wt := branchOf(t, board(t, app), sf.task.ID, sf.repoID).Worktree
	sd := adewire.LaunchSandbox{Access: adewire.SandboxWrite}
	if _, err := app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: sf.task.ID, Patch: adewire.TaskPatch{Sandbox: &sd}}); err != nil {
		t.Fatalf("UpdateTask sandbox: %v", err)
	}
	if _, err := app.W.AdeBoard.LaunchAgent(ctx, sf.orch, agentmcp.LaunchAgentArgs{Name: "writer", Worktree: wt, Prompt: "look"}); err != nil {
		t.Fatalf("agent.spawn: %v", err)
	}

	t.Run("a hook never runs through exec", func(t *testing.T) {
		if out, bad := f.git(t, "git -C "+path+" push origin feat/held"); !bad || strings.Contains(out, "hook ran") {
			t.Fatalf("sandboxed push = %q (error %v), want a refusal", out, bad)
		}
		if _, err := os.Stat(marker); err == nil {
			t.Fatal("a repo hook ran through exec for a sandboxed task")
		}
	})

	t.Run("remote commands refuse from the main checkout too", func(t *testing.T) {
		for _, c := range []string{"fetch origin", "push origin feat/held", "push origin --delete feat/held"} {
			for _, dir := range []string{repoDir, path} {
				out, bad := f.git(t, "git -C "+dir+" "+c)
				if !bad || !strings.Contains(out, "sandboxed run cannot") {
					t.Fatalf("%s in %s = %q (error %v), want a sandbox refusal", c, dir, out, bad)
				}
			}
		}
	})
}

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
