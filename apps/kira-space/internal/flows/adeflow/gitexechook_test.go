package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"

	"github.com/kirathecat/kira-studio/internal/flowtest"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/oplog"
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
	write(filepath.Join(tools, "hooktool"), "#!/bin/sh\nif [ -e \"$PWD/.block\" ]; then echo 'pre-push blocked by hooktool' >&2; exit 1; fi\ntouch "+marker+"\n")
	fakesh := filepath.Join(work, "fakesh")
	write(fakesh, "#!/bin/sh\nPATH=\""+tools+":$PATH\"; export PATH\nexec /bin/sh -c \"$4\"\n")
	t.Setenv("SHELL", fakesh)

	app := wireapp.New(t, wireapp.WithLoginShell())
	if strings.Contains(os.Getenv("PATH"), tools) {
		t.Fatal("the process PATH already holds the login tools")
	}
	repo, bare := app.CloneWithMain(filepath.Join(app.Work, "api"))
	api := app.ImportRepo(t, repo.Dir)
	task := createTask(t, app, "Fix login", api.ID)
	f := &gitFixture{app: app, repo: repo, api: api.ID, task: task, sess: grantGit(t, app, "git-session", task.ID, repo.Dir)}
	path := f.addWorktree(t, "feat/hook", "main")

	hooks := filepath.Join(app.Work, "hooks")
	write(filepath.Join(hooks, "pre-push"), "#!/usr/bin/env sh\nexec hooktool\n")
	repo.Git("config", "core.hooksPath", hooks)
	stage := func(name string) {
		t.Helper()
		if err := os.WriteFile(filepath.Join(path, name), []byte(name), 0o644); err != nil {
			t.Fatal(err)
		}
		gitIn(t, path, "add", name)
		gitIn(t, path, "commit", "-m", name)
	}

	t.Run("hook runs with the login shell PATH", func(t *testing.T) {
		stage("a.txt")
		if out, bad := f.git(t, "git -C "+path+" push origin feat/hook"); bad {
			t.Fatalf("push = %s", out)
		}
		if _, err := os.Stat(marker); err != nil {
			t.Fatalf("hook did not run with the login PATH: %v", err)
		}
	})

	t.Run("hook failure is reported", func(t *testing.T) {
		stage("b.txt")
		if err := os.WriteFile(filepath.Join(path, ".block"), nil, 0o644); err != nil {
			t.Fatal(err)
		}
		out, _ := f.git(t, "git -C "+path+" push origin feat/hook")
		if !strings.Contains(out, `"exitCode":1`) && !strings.Contains(out, "pre-push blocked by hooktool") {
			t.Fatalf("blocked push = %s, want a failure", out)
		}
		if !strings.Contains(out, "pre-push blocked by hooktool") {
			t.Fatalf("blocked push output = %s, want the hook text", out)
		}
		if got := bare.Git("log", "--format=%s", "feat/hook"); strings.Contains(got, "b.txt") {
			t.Fatalf("remote log = %q, the blocked push landed", got)
		}
		recent, err := app.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 50})
		if err != nil {
			t.Fatal(err)
		}
		var row *oplog.Record
		for i, r := range recent {
			if r.Command != nil && strings.Contains(*r.Command, "push") && r.Error != nil && strings.Contains(*r.Error, "pre-push blocked by hooktool") {
				row = &recent[i]
				break
			}
		}
		if row == nil {
			t.Fatalf("no op row carries the hook text: %+v", recent)
		}
		// Planning reads depend on cache timing; the push step is the point.
		writes := row.Steps[:0:0]
		for _, st := range row.Steps {
			if !st.ReadOnly {
				writes = append(writes, st)
			}
		}
		row.Steps = writes
		app.Contract(t, "git-exec-hook", "OpsService.Recent#hookFailed", []oplog.Record{*row},
			flowtest.Mask("id", "startedAt", "durationMs", "repoRoot", "taskId"))
	})

	t.Run("a hook longer than the old cap completes", func(t *testing.T) {
		// 1/120 scales the old 2 min cap to 1 s and the 20 min cap to 10 s.
		setTimeCapScale := func(scale float64) {
			t.Helper()
			if err := app.Test.SetExec(ctx, testseam.SetExecArgs{TimeCapScale: &scale}); err != nil {
				t.Fatalf("SetExec: %v", err)
			}
		}
		setTimeCapScale(1.0 / 120)
		t.Cleanup(func() { setTimeCapScale(0) })
		write(filepath.Join(hooks, "pre-push"), "#!/usr/bin/env sh\nsleep 3\n")
		stage("c.txt")
		out, _ := f.git(t, "git -C "+path+" push origin feat/hook")
		if strings.Contains(out, "time cap") {
			t.Fatalf("slow hook push = %s, want no time cap", out)
		}
	})
}
