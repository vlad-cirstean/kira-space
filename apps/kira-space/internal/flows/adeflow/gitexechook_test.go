package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
)

// Repo hooks run with the user's login shell environment: a tool only the login PATH holds is
// found by a hook that exec's git starts. Contract git-exec-hook: tests/ui/ops-git-hook.spec.ts
// renders the failed row.
func TestGitExecHookLoginPath(t *testing.T) {
	work := t.TempDir()
	tools := filepath.Join(work, "logintools")
	write := func(path, content string) {
		t.Helper()
		if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(path, []byte(content), 0o755); err != nil {
			t.Fatal(err)
		}
	}
	marker := filepath.Join(work, "hook-ran")
	write(filepath.Join(tools, "hooktool"), "#!/bin/sh\nif [ -e \"$PWD/.block\" ]; then echo 'pre-commit blocked by hooktool' >&2; exit 1; fi\ntouch "+marker+"\n")
	fakesh := filepath.Join(work, "fakesh")
	write(fakesh, "#!/bin/sh\nPATH=\""+tools+":$PATH\"; export PATH\nexec /bin/sh -c \"$4\"\n")
	t.Setenv("SHELL", fakesh)

	app := flowharness.New(t, flowharness.WithLoginShell())
	if strings.Contains(os.Getenv("PATH"), tools) {
		t.Fatal("the process PATH already holds the login tools")
	}
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	api := importRepo(t, app, repo.Dir)
	saveWorkflow(t, app, "flow", flowYAML("flow", onceStepYML))
	task := createTask(t, app, "Fix login", "flow", api.ID)
	f := &gitFixture{app: app, repo: repo, api: api.ID, task: task, sess: grantGit(t, app, "git-session", task.ID, repo.Dir)}
	path := f.newWorktree(t)
	f.mustGit(t, "git -C "+repo.Dir+" worktree add "+path+" -b feat/hook")

	hooks := filepath.Join(app.Work, "hooks")
	write(filepath.Join(hooks, "pre-commit"), "#!/usr/bin/env sh\nexec hooktool\n")
	repo.Git("config", "core.hooksPath", hooks)
	stage := func(name string) {
		t.Helper()
		if err := os.WriteFile(filepath.Join(path, name), []byte(name), 0o644); err != nil {
			t.Fatal(err)
		}
		f.mustGit(t, "git -C "+path+" add "+name)
	}

	t.Run("hook runs with the login shell PATH", func(t *testing.T) {
		stage("a.txt")
		f.mustGit(t, "git -C "+path+" commit -m a")
		if _, err := os.Stat(marker); err != nil {
			t.Fatalf("hook did not run with the login PATH: %v", err)
		}
	})

	t.Run("hook failure is reported", func(t *testing.T) {
		stage("b.txt")
		if err := os.WriteFile(filepath.Join(path, ".block"), nil, 0o644); err != nil {
			t.Fatal(err)
		}
		out, bad := f.git(t, "git -C "+path+" commit -m b")
		if !bad && !strings.Contains(out, `"exitCode":1`) {
			t.Fatalf("blocked commit = %s, want a failure", out)
		}
		if !strings.Contains(out, "pre-commit blocked by hooktool") {
			t.Fatalf("blocked commit output = %s, want the hook text", out)
		}
		if log := repo.Git("-C", path, "log", "--format=%s"); strings.Contains(log, "b\n") || strings.HasPrefix(log, "b") {
			t.Fatalf("log = %q, the blocked commit landed", log)
		}
		recent, err := app.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 50})
		if err != nil {
			t.Fatal(err)
		}
		var row *oplog.Record
		for i, r := range recent {
			if r.Command != nil && strings.Contains(*r.Command, "commit") && r.Error != nil && strings.Contains(*r.Error, "pre-commit blocked by hooktool") {
				row = &recent[i]
				break
			}
		}
		if row == nil {
			t.Fatalf("no op row carries the hook text: %+v", recent)
		}
		app.Contract(t, "git-exec-hook", "OpsService.Recent#hookFailed", []oplog.Record{*row},
			flowharness.Mask("id", "startedAt", "durationMs", "repoRoot", "taskId"))
	})

	t.Run("a hook longer than the old cap completes", func(t *testing.T) {
		// 1/120 scales the old 2 min cap to 1 s and the 20 min cap to 10 s.
		app.W.DbMcp.ExecTimeCapScale = 1.0 / 120
		t.Cleanup(func() { app.W.DbMcp.ExecTimeCapScale = 0 })
		write(filepath.Join(hooks, "pre-commit"), "#!/usr/bin/env sh\nsleep 3\n")
		stage("c.txt")
		out := f.mustGit(t, "git -C "+path+" commit -m c")
		if strings.Contains(out, "time cap") {
			t.Fatalf("slow hook commit = %s, want no time cap", out)
		}
	})
}
