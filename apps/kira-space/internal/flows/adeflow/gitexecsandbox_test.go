package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// A sandboxed run holds one branch of the task: no remote command or repo hook runs, since exec
// spawns git outside the sandbox.
func TestGitExecSandboxedTask(t *testing.T) {
	app := flowharness.New(t)
	hold := filepath.Join(app.Work, "release")
	claude(app, map[string][]fakeagent.Action{"*": {{WaitBefore: hold, Name: "done"}}})
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	api := importRepo(t, app, repo.Dir)
	saveWorkflow(t, app, "flow", flowYAML("flow", onceStepYML+"    sandbox:\n      access: write\n"))
	task := createTask(t, app, "Fix login", "flow", api.ID)
	f := &gitFixture{app: app, repo: repo, api: api.ID, task: task, sess: grantGit(t, app, "git-session", task.ID, repo.Dir)}
	path := f.newWorktree(t)
	f.mustGit(t, "git -C "+repo.Dir+" worktree add "+path+" -b feat/held")

	marker := filepath.Join(app.Work, "hook-ran")
	hooks := filepath.Join(app.Work, "hooks")
	if err := os.MkdirAll(hooks, 0o755); err != nil {
		t.Fatal(err)
	}
	script := "#!/bin/sh\ntouch " + marker + "\n"
	if err := os.WriteFile(filepath.Join(hooks, "pre-commit"), []byte(script), 0o755); err != nil {
		t.Fatal(err)
	}
	repo.Git("config", "core.hooksPath", hooks)
	commit := func(name string) string {
		t.Helper()
		if err := os.WriteFile(filepath.Join(path, name), []byte(name), 0o644); err != nil {
			t.Fatal(err)
		}
		f.mustGit(t, "git -C "+path+" add "+name)
		return f.mustGit(t, "git -C "+path+" commit -m "+name)
	}

	commit("a.txt")
	if _, err := os.Stat(marker); err != nil {
		t.Fatalf("hook did not run outside a sandboxed run: %v", err)
	}
	if err := os.Remove(marker); err != nil {
		t.Fatal(err)
	}

	if _, err := app.W.AdeTask.StartRun(ctx, adewire.StartRunArgs{TaskID: task.ID}); err != nil {
		t.Fatalf("StartRun: %v", err)
	}
	testx.WaitUntil(t, waitFor, func() bool { r, ok := latestRun(t, app, task.ID, "one"); return ok && r.State == "running" })
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })

	t.Run("repo hooks stay off", func(t *testing.T) {
		if out := commit("b.txt"); !strings.Contains(out, "repo hooks did not run") {
			t.Fatalf("sandboxed commit output = %s, want the hooks-off note", out)
		}
		if _, err := os.Stat(marker); err == nil {
			t.Fatal("a repo hook ran for a sandboxed task")
		}
	})

	t.Run("remote commands refuse from the main checkout too", func(t *testing.T) {
		for _, c := range []string{"fetch origin", "push origin feat/held", "push origin --delete feat/held"} {
			for _, dir := range []string{repo.Dir, path} {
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
	path := f.newWorktree(t)
	f.mustGit(t, "git -C "+f.repo.Dir+" worktree add "+path+" -b feat/mine")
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
