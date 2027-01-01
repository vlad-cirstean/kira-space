package adeflow_test

import (
	"database/sql"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/oplog"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Backend half of the ADE rows of the Operations panel; UI half: tests/ui/operations.spec.ts;
// contract space-ops-ade.

const opsScenario = "space-ops-ade"

var opMask = flowtest.Mask("id", "startedAt", "durationMs", "parentId", "taskId", "steps")

func opsNow(t *testing.T, app *wireapp.App) []oplog.Record {
	t.Helper()
	rows, err := app.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 500})
	if err != nil {
		t.Fatal(err)
	}
	return rows
}

func findOp(rows []oplog.Record, category, kind string) (oplog.Record, bool) {
	for _, r := range rows {
		if r.Category == category && r.Kind == kind {
			return r, true
		}
	}
	return oplog.Record{}, false
}

func TestOpsBackgroundDedupe(t *testing.T) {
	f := newTaskFixture(t, []fakeagent.Action{{Name: "done"}})
	if err := os.WriteFile(filepath.Join(f.repo.Dir, ".git", "HEAD"), []byte("garbage\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	for i := 0; i < 3; i++ {
		_, _ = f.app.W.AdeTask.Refresh(ctx, adewire.RefreshArgs{CodeRepoIDs: []string{f.repoID}})
	}
	var failed []oplog.Record
	for _, r := range opsNow(t, f.app) {
		if r.Status == oplog.StatusError && r.Background {
			failed = append(failed, r)
		}
	}
	if len(failed) != 1 || failed[0].Repeat != 3 || failed[0].Error == nil {
		t.Fatalf("background failures = %+v, want one row repeated 3 times", failed)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		var n int
		f.app.ReadDB(func(db *sql.DB) {
			_ = db.QueryRow(`SELECT COUNT(*) FROM op_log WHERE id = ? AND repeat_count = 3`, failed[0].ID).Scan(&n)
		})
		return n == 1
	})
	f.app.Contract(t, opsScenario, "record#repeated", failed[0], opMask, flowtest.Mask("error"), flowtest.Replace(f.repo.Dir, "<repo>"))
}

func TestOpsCheckRefFormat(t *testing.T) {
	f := newTaskFixture(t, []fakeagent.Action{{Name: "done"}})
	br := branchOf(t, board(t, f.app), f.taskID, f.repoID)
	if _, err := f.app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: br.ID, Name: "bad..name"}); err == nil {
		t.Fatal("an invalid branch name was accepted")
	}
	var found []oplog.Record
	for _, r := range opsNow(t, f.app) {
		cmd := ""
		if r.Command != nil {
			cmd = *r.Command
		}
		if strings.Contains(cmd, "check-ref-format") {
			found = append(found, r)
		}
	}
	if len(found) == 0 {
		t.Fatal("no check-ref-format spawn recorded")
	}
	for _, r := range found {
		if r.Status != oplog.StatusOK || r.Module != oplog.ModuleADE {
			t.Errorf("check-ref-format op = %+v, want ok in module ade (an expected non-zero exit)", r)
		}
	}
}

// An MCP state call that makes git work records the git op under the call's own op.
func TestOpsMcpChild(t *testing.T) {
	spawn := stateCall("agent.spawn", map[string]any{"name": "docs-helper", "repo": "docs", "prompt": "go"})
	f := newSupFixture(t, []fakeagent.Action{{MCP: []fakeagent.MCPCall{spawn}}, {WaitFile: filepath.Join(t.TempDir(), "never")}})
	docsRepo, _ := cloneWithMain(f.app, filepath.Join(f.app.Work, "docs"))
	importRepo(t, f.app, docsRepo.Dir)
	wt := branchOf(t, board(t, f.app), f.task.ID, f.repoID).Worktree
	if _, err := tools(t, f.app).LaunchAgent(ctx, f.orch, agentmcp.LaunchAgentArgs{Name: "impl", Worktree: wt, Prompt: "go"}); err != nil {
		t.Fatalf("agent.spawn impl: %v", err)
	}
	reply, errText := stateReply(t, f.app, "mcp-agent.spawn-1.json")
	if errText != "" || replyItem(t, reply)["status"] != "done" {
		t.Fatalf("agent.spawn in docs = %v %q, want done", reply, errText)
	}
	var parent, child oplog.Record
	testx.WaitUntil(t, waitFor, func() bool {
		rows := opsNow(t, f.app)
		p, ok := findOp(rows, oplog.CategoryMCP, "agent.spawn")
		if !ok || p.Status == oplog.StatusRunning {
			return false
		}
		for _, r := range rows {
			if r.Category == oplog.CategoryGit && r.Kind == "worktreeAdd" && r.ParentID == p.ID {
				parent, child = p, r
				return true
			}
		}
		return false
	})
	f.app.Contract(t, opsScenario, "record#mcp", parent, opMask)
	f.app.Contract(t, opsScenario, "record#child", child, opMask)
}
