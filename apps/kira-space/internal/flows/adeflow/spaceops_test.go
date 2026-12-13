package adeflow_test

import (
	"os"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Backend half of an agent stopping its task's git operation via state operation.cancel (UI:
// tests/ui/operations.spec.ts; contract space-ops-agent-cancel).

func TestAgentCancelsTaskOperation(t *testing.T) {
	flag := holdDir(t)
	f := newBRFixture(t, nil, false)
	releaseHolds(t, flag, "go")
	log := f.app.W.Ops.Log
	start := func(taskID, category string) *oplog.Op {
		op := log.Start(oplog.WithOrigin(ctx, oplog.Origin{Module: oplog.ModuleADE, Trigger: oplog.TriggerMCP, TaskID: taskID}),
			oplog.Meta{Category: category, Kind: "fetch", Subject: "origin"})
		// The cancel func only signals; Finish takes the log lock the caller holds.
		op.SetCancel(func() bool { go op.Finish(oplog.StatusCancelled, ""); return true })
		return op
	}
	mine := start(f.task.ID, oplog.CategoryGit)
	other := start("other-task", oplog.CategoryGit)
	session := start(f.task.ID, oplog.CategorySession)

	cancel := func(id string) fakeagent.MCPCall {
		return stateCall("operation.cancel", map[string]any{"opId": id})
	}
	claude(f.app, map[string][]fakeagent.Action{"*": {{
		WaitBefore: flag("go"),
		MCP:        []fakeagent.MCPCall{cancel(mine.ID()), cancel(other.ID()), cancel(session.ID())},
	}}})
	f.start(t, "feat/api-work")
	doc := stateYAML(t, f.app, f.task.ID, func(d map[string]any) bool {
		ops, _ := d["operations"].([]any)
		return len(ops) > 0
	})
	ops, _ := doc["operations"].([]any)
	if first, _ := ops[0].(map[string]any); len(ops) != 1 || first["opId"] != mine.ID() {
		t.Fatalf("state.yaml operations = %v, want only the task's git op %s", ops, mine.ID())
	}
	if err := os.WriteFile(flag("go"), nil, 0o644); err != nil {
		t.Fatal(err)
	}

	byID := map[string]oplog.Record{}
	testx.WaitUntil(t, waitFor, func() bool {
		for _, r := range opsNow(t, f.app) {
			byID[r.ID] = r
		}
		return byID[mine.ID()].Status == oplog.StatusCancelled
	})
	if got := byID[mine.ID()]; got.Status != oplog.StatusCancelled {
		t.Fatalf("task op = %+v, want cancelled", got)
	}
	for _, id := range []string{other.ID(), session.ID()} {
		if got := byID[id]; got.Status != oplog.StatusRunning {
			t.Fatalf("op %s = %+v, want it untouched", id, got)
		}
	}
	f.app.Contract(t, "space-ops-agent-cancel", "record#cancelled", byID[mine.ID()], opMask)
}
