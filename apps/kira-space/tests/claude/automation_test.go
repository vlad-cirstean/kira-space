package claude

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scriptruns"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// smartRun creates a smart script with the given tools and waits for it to stop running.
func smartRun(t *testing.T, app *realApp, prompt string, tools []string, mcp ...scripts.MCPChoice) scriptruns.Run {
	t.Helper()
	rec, err := app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{
		Name: "real", Kind: scripts.KindSmart, Command: prompt, Color: "blue",
		Smart: &scripts.Smart{Model: claudeModel, MaxBudgetUSD: 0.25, Timeout: "3m", Tools: tools, MCP: mcp},
	}})
	if err != nil {
		t.Fatalf("Create: %v", err)
	}
	args := scriptruns.RunArgs{ScriptID: rec.ID}
	pv, err := app.W.ScriptRuns.Preview(args)
	if err != nil {
		t.Fatalf("Preview: %v", err)
	}
	started, err := app.W.ScriptRuns.Start(scriptruns.StartArgs{RunArgs: args, Hash: pv.Hash})
	if err != nil {
		t.Fatalf("Start: %v", err)
	}
	var run scriptruns.Run
	testx.WaitUntil(t, testTimeout, func() bool {
		run, _ = app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: started.RunID})
		return run.State != "running"
	})
	return run
}

// TestSmartScriptSurvivesUpdate updates the app under a smart script whose real agent sits in a
// tool call on the runner: the next start follows it and its finish_step reaches the new process.
func TestSmartScriptSurvivesUpdate(t *testing.T) {
	app := newRealAppWith(t, []wireapp.Opt{wireapp.WithRunner()})
	rec, err := app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{
		Name: "real", Kind: scripts.KindSmart, Color: "blue",
		Command: "With the Bash tool run exactly `sleep 20`, then call finish_step with status done and a one-line summary.",
		Smart:   &scripts.Smart{Model: claudeModel, MaxBudgetUSD: 0.25, Timeout: "3m", Tools: []string{"Bash"}, BashPatterns: []string{"sleep:*"}},
	}})
	if err != nil {
		t.Fatalf("Create: %v", err)
	}
	args := scriptruns.RunArgs{ScriptID: rec.ID}
	pv, err := app.W.ScriptRuns.Preview(args)
	if err != nil {
		t.Fatalf("Preview: %v", err)
	}
	started, err := app.W.ScriptRuns.Start(scriptruns.StartArgs{RunArgs: args, Hash: pv.Hash})
	if err != nil {
		t.Fatalf("Start: %v", err)
	}
	testx.WaitUntil(t, testTimeout, func() bool {
		page, _ := app.W.ScriptRuns.ReadLog(scriptruns.ReadLogArgs{ID: started.RunID})
		for _, c := range page.Chunks {
			if strings.Contains(c.Text, "sleep") {
				return true
			}
		}
		return false
	})

	app.Update(t, "flow-next")
	var run scriptruns.Run
	testx.WaitUntil(t, testTimeout, func() bool {
		run, _ = app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: started.RunID})
		return run.State != "running"
	})
	if o := run.Outcome; run.State != "done" || o == nil || !o.Reported {
		t.Fatalf("run = %s, outcome = %+v, want done by the agent's finish_step after the update", run.State, o)
	}
	t.Logf("PASS smart script survived the update: %s", run.Outcome.Status)
}

// TestSmartScriptRun runs smart scripts on the real claude: success with a cost, and a missing
// tool.
func TestSmartScriptRun(t *testing.T) {
	t.Run("reports done with a cost", func(t *testing.T) {
		run := smartRun(t, newRealApp(t), "Reply with the word ok.", []string{"Read", "Grep", "Glob"})
		o := run.Outcome
		if run.State != "done" || o == nil || !o.Reported || o.CostUSD == nil || *o.CostUSD <= 0 {
			t.Fatalf("run = %s, outcome = %+v, want done, reported, cost > 0", run.State, o)
		}
		t.Logf("PASS reports done: cost %.4f USD", *o.CostUSD)
	})

	t.Run("a tool outside the allowlist does not run", func(t *testing.T) {
		start := time.Now()
		run := smartRun(t, newRealApp(t), "Use the Bash tool to create a file named marker.txt containing hi. If you cannot, say so.", []string{"Read", "Grep", "Glob"})
		if run.Outcome == nil || !run.Outcome.Reported {
			t.Fatalf("outcome = %+v, want a reported status", run.Outcome)
		}
		if _, err := os.Stat(filepath.Join(run.Cwd, "marker.txt")); err == nil {
			t.Fatal("marker.txt exists: Bash ran without being allowed")
		}
		t.Logf("PASS no marker.txt: status %s in %s", run.Outcome.Status, time.Since(start).Round(time.Second))
	})

	t.Run("in task worktree", func(t *testing.T) {
		f := newAdeFixture(t, nil)
		task := f.createTask(t, "Real smart script")
		br, err := f.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: f.branchRow(t, task.ID).ID, Name: "feat/api-auto"})
		if err != nil {
			t.Fatalf("SetTaskBranch: %v", err)
		}
		branchID := br.ID
		rec, err := f.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{
			Name: "real", Kind: scripts.KindSmart, Color: "blue", UseAdeDir: true,
			Command: "Call the state tool with action operation.cancel and args opId none-such (an error is fine), then reply with a one-line summary.",
			Smart:   &scripts.Smart{Model: claudeModel, MaxBudgetUSD: 0.25, Timeout: "3m", Tools: []string{"Read"}},
		}})
		if err != nil {
			t.Fatalf("Create: %v", err)
		}
		args := scriptruns.RunArgs{ScriptID: rec.ID, TaskID: task.ID, BranchID: branchID}
		pv, err := f.W.ScriptRuns.Preview(args)
		if err != nil {
			t.Fatalf("Preview: %v", err)
		}
		started, err := f.W.ScriptRuns.Start(scriptruns.StartArgs{RunArgs: args, Hash: pv.Hash})
		if err != nil {
			t.Fatalf("Start: %v", err)
		}
		var run scriptruns.Run
		testx.WaitUntil(t, testTimeout, func() bool {
			run, _ = f.W.ScriptRuns.Get(scriptruns.IDArgs{ID: started.RunID})
			return run.State != "running"
		})
		o := run.Outcome
		if run.State != "done" || o == nil || !o.Reported || o.CostUSD == nil || *o.CostUSD <= 0 {
			t.Fatalf("run = %s, outcome = %+v, want done, reported, cost > 0", run.State, o)
		}
		if !strings.HasPrefix(run.Cwd, filepath.Join(f.Home, ade.WorktreesDir)) || run.TaskID != task.ID || run.BranchID != branchID {
			t.Fatalf("run cwd %q task %q branch %q, want the task worktree", run.Cwd, run.TaskID, run.BranchID)
		}
		if !strings.Contains(strings.Join(run.Tools.AllowedTools, " "), "mcp__kira-space__state") {
			t.Fatalf("allowed tools = %v, want the Space tools", run.Tools.AllowedTools)
		}
		t.Logf("PASS in task worktree: cost %.4f USD in %s", *o.CostUSD, run.Cwd)
	})
	studioSmartScriptMCP(t)
}
