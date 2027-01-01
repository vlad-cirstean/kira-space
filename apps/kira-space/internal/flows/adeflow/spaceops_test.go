package adeflow_test

import (
	"os"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Backend half of an agent stopping its task's git operation via state operation.cancel (UI:
// tests/ui/operations.spec.ts; contract space-ops-agent-cancel).

func TestAgentCancelsTaskOperation(t *testing.T) {
	flag := holdDir(t)
	f := newBRFixture(t, nil, false)
	releaseHolds(t, flag, "go")
	start := func(taskID, category string) string {
		op, err := f.app.Test.StartOperation(ctx, testseam.StartOperationArgs{
			TaskID: taskID, Category: category, Kind: "fetch", Subject: "origin",
			Trigger: oplog.TriggerMCP, Module: oplog.ModuleADE,
		})
		if err != nil {
			t.Fatal(err)
		}
		return op.OpID
	}
	mine := start(f.task.ID, oplog.CategoryGit)
	other := start("other-task", oplog.CategoryGit)
	session := start(f.task.ID, oplog.CategorySession)

	cancel := func(id string) fakeagent.MCPCall {
		return stateCall("operation.cancel", map[string]any{"opId": id})
	}
	claude(f.app, map[string][]fakeagent.Action{"*": {{
		WaitBefore: flag("go"),
		MCP:        []fakeagent.MCPCall{cancel(mine), cancel(other), cancel(session)},
	}}})
	f.start(t, "feat/api-work")
	doc := stateYAML(t, f.app, f.task.ID, func(d map[string]any) bool {
		ops, _ := d["operations"].([]any)
		return len(ops) > 0
	})
	ops, _ := doc["operations"].([]any)
	if first, _ := ops[0].(map[string]any); len(ops) != 1 || first["opId"] != mine {
		t.Fatalf("state.yaml operations = %v, want only the task's git op %s", ops, mine)
	}
	if err := os.WriteFile(flag("go"), nil, 0o644); err != nil {
		t.Fatal(err)
	}

	byID := map[string]oplog.Record{}
	testx.WaitUntil(t, waitFor, func() bool {
		for _, r := range opsNow(t, f.app) {
			byID[r.ID] = r
		}
		return byID[mine].Status == oplog.StatusCancelled
	})
	if got := byID[mine]; got.Status != oplog.StatusCancelled {
		t.Fatalf("task op = %+v, want cancelled", got)
	}
	for _, id := range []string{other, session} {
		if got := byID[id]; got.Status != oplog.StatusRunning {
			t.Fatalf("op %s = %+v, want it untouched", id, got)
		}
	}
	f.app.Contract(t, "space-ops-agent-cancel", "record#cancelled", byID[mine], opMask)
}
