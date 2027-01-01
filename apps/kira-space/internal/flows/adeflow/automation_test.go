package adeflow_test

import (
	"os"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/internal/flowtest"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scriptruns"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

// TestAutomationSmartRun runs a smart script on a task branch: the run binds to the task and
// branch worktree. UI half: tests/ui/ade-v2-automations.spec.ts "contract: ...".
func TestAutomationSmartRun(t *testing.T) {
	f := newAutoFixture(t)
	gate := filepath.Join(t.TempDir(), "gate")
	f.app.Scenario(fakeagent.Scenario{Claude: map[string][]fakeagent.Action{
		"*": {{Name: "done", WaitFile: gate}},
	}})
	if _, err := f.app.W.AdeTask.StartBranch(ctx, adewire.StartBranchArgs{BranchID: f.apiBr.ID}); err != nil {
		t.Fatalf("StartBranch: %v", err)
	}
	f.refresh(t)
	rec := f.script(t, scripts.CustomScriptFields{Name: "audit", Kind: scripts.KindSmart, Command: "Audit {branch} on {base} in {worktree} for {task}", UseAdeDir: true})
	args := scriptruns.RunArgs{ScriptID: rec.ID, TaskID: f.task, BranchID: f.apiBr.ID}
	pv := f.preview(t, args)
	if pv.Dir.Mode != scripts.DirModeWorktree || pv.Dir.Path != f.apiBr.Worktree || pv.Dir.Pending {
		t.Fatalf("dir = %+v, want the api worktree", pv.Dir)
	}
	f.app.Contract(t, "ade-automation", "CustomScriptsService.Create", rec)
	f.app.Contract(t, "ade-automation", "ScriptRunsService.Preview", pv, flowtest.Mask("hash"))

	started, err := f.app.W.ScriptRuns.Start(scriptruns.StartArgs{RunArgs: args, Hash: pv.Hash})
	if err != nil {
		t.Fatalf("Start: %v", err)
	}
	running := f.run(t, started.RunID, "running")
	f.app.Contract(t, "ade-automation", "ScriptRunsService.Get#running", running, flowtest.Mask("createdAt", "startedAt", "finishedAt", "hash", "sessionId", "costUsd"))
	if running.Trigger != scriptruns.TriggerADE || running.TaskID != f.task || running.BranchID != f.apiBr.ID || running.Cwd != f.apiBr.Worktree {
		t.Fatalf("run = %+v", running)
	}
	if err := os.WriteFile(gate, nil, 0o600); err != nil {
		t.Fatal(err)
	}
	done := f.run(t, started.RunID, "done")
	f.app.Contract(t, "ade-automation", "ScriptRunsService.Get#done", done, flowtest.Mask("createdAt", "startedAt", "finishedAt", "hash", "sessionId", "costUsd"))
}
