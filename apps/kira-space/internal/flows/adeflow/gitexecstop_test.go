package adeflow_test

import (
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// A git exec call that hangs (a slow pre-commit hook) shows as a running exec row; Stop ends its process
// group, the repo lock is free again and the row follows git. Backend only: TestExecStop's UI half covers
// the panel.
func TestGitExecStop(t *testing.T) {
	f := newGitFixture(t)
	wt := f.newWorktree(t)
	f.mustGit(t, "git -C "+f.repo.Dir+" worktree add "+wt+" -b feat/slow")
	if err := os.WriteFile(filepath.Join(wt, "a.txt"), []byte("a\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	f.mustGit(t, "git -C "+wt+" add a.txt")

	pidFile := filepath.Join(t.TempDir(), "hook.pid")
	hook := filepath.Join(gitIn(t, wt, "rev-parse", "--path-format=absolute", "--git-common-dir"), "hooks", "pre-commit")
	if err := os.MkdirAll(filepath.Dir(hook), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(hook, []byte("#!/bin/sh\necho $$ > "+pidFile+"\nsleep 600\n"), 0o755); err != nil {
		t.Fatal(err)
	}

	ch := callTool(f.sess, "exec", map[string]any{"command": "git -C " + wt + " commit -m slow", "intent": "flow test", "effect": "write"})
	var row oplog.Record
	testx.WaitUntil(t, waitFor, func() bool {
		recs, _ := f.app.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 200})
		for _, r := range recs {
			if r.Category == oplog.CategoryExec && r.Kind == "git" && r.Status == oplog.StatusRunning && r.Cancellable {
				row = r
				return true
			}
		}
		return false
	})
	var hookPid int
	testx.WaitUntil(t, waitFor, func() bool {
		b, err := os.ReadFile(pidFile)
		hookPid, _ = strconv.Atoi(strings.TrimSpace(string(b)))
		return err == nil && hookPid > 0
	})

	if err := f.app.W.Ops.Cancel(bridge.OpsCancelArgs{OpID: row.ID}); err != nil {
		t.Fatal(err)
	}
	res := await(t, ch)
	if !res.IsError || !strings.HasPrefix(resultText(res), "exec stopped by user") {
		t.Fatalf("stopped commit = error %v %q", res.IsError, resultText(res))
	}
	testx.WaitUntil(t, waitFor, func() bool {
		return syscall.Kill(hookPid, 0) == syscall.ESRCH && syscall.Kill(-hookPid, 0) == syscall.ESRCH
	})
	testx.WaitUntil(t, waitFor, func() bool {
		recs, _ := f.app.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 200})
		for _, r := range recs {
			if r.ID == row.ID {
				return r.Status == oplog.StatusCancelled && r.Error != nil && *r.Error == "Stopped by user"
			}
		}
		return false
	})

	if err := os.Remove(hook); err != nil {
		t.Fatal(err)
	}
	if out := f.mustGit(t, "git -C "+wt+" status --short"); !strings.Contains(out, "a.txt") {
		t.Fatalf("status = %s, want the staged file still listed", out)
	}
	if got := f.row(t).Name; got != "feat/slow" {
		t.Fatalf("row = %q, want feat/slow", got)
	}
}
