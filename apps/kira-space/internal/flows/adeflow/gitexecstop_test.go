package adeflow_test

import (
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Backend only: TestExecStop's UI half covers the panel.
func TestGitExecStop(t *testing.T) {
	f := newGateFixture(t)
	wt := f.addWorktree(t, "feat/slow", "main")
	if err := os.WriteFile(filepath.Join(wt, "a.txt"), []byte("a\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	gitIn(t, wt, "add", "a.txt")
	gitIn(t, wt, "commit", "-m", "slow")

	pidFile := filepath.Join(t.TempDir(), "hook.pid")
	hook := filepath.Join(gitIn(t, wt, "rev-parse", "--path-format=absolute", "--git-common-dir"), "hooks", "pre-push")
	if err := os.MkdirAll(filepath.Dir(hook), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(hook, []byte("#!/bin/sh\necho $$ > "+pidFile+"\nsleep 600\n"), 0o755); err != nil {
		t.Fatal(err)
	}

	cmd := "git -C " + wt + " push origin feat/slow"
	c, err := execcmd.ParseGit(strings.Fields(cmd))
	if err != nil {
		t.Fatal(err)
	}
	ch := callTool(f.sess, "exec", map[string]any{"command": cmd, "intent": "flow test", "effect": string(c.Effect)})
	testx.WaitUntil(t, waitFor, func() bool {
		items, _ := f.app.W.ApprovalsSvc.List()
		for _, i := range items {
			if i.Kind == approvals.KindExecRun {
				answerItem(t, f.app, i, true)
				return true
			}
		}
		return false
	})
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
		t.Fatalf("stopped push = error %v %q", res.IsError, resultText(res))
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
	if got := f.bare.Git("branch", "--list", "feat/slow"); got != "" {
		t.Fatalf("remote branches = %q, want the stopped push to leave none", got)
	}
	if got := f.row(t).Name; got != "feat/slow" {
		t.Fatalf("row = %q, want feat/slow", got)
	}
}
