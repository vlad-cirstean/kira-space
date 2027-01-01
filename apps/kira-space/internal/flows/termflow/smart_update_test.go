package termflow_test

import (
	"os"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scriptruns"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/testx"
)

func finishCall(reason string) fakeagent.MCPCall {
	return fakeagent.MCPCall{Server: agentmcp.ServerName, Tool: "finish_step", Args: map[string]any{"status": "done", "reason": reason}}
}

// startRunnerSmart starts a smart run whose fake agent follows actions and waits until the agent
// started.
func startRunnerSmart(t *testing.T, app *wireapp.App, actions ...fakeagent.Action) scriptruns.Run {
	t.Helper()
	app.Scenario(scenario(actions...))
	rec := newSmart(t, app, "Say hi", nil)
	id, _ := startSmart(t, app, scriptruns.RunArgs{ScriptID: rec.ID})
	testx.WaitUntil(t, waitFor, func() bool {
		files, _ := filepath.Glob(filepath.Join(app.FakeDir, "*.args"))
		return len(files) > 0
	})
	return waitSmart(t, app, id, "running")
}

// A smart script runs on the runner: an app update leaves its agent running, the next start follows
// it and its MCP calls still reach the run. A finish_step made before the update is kept.
func TestSmartScriptSurvivesUpdate(t *testing.T) {
	runMask := flowtest.Mask("createdAt", "startedAt", "finishedAt", "hash", "costUsd")

	t.Run("finish before the update", func(t *testing.T) {
		hold := filepath.Join(t.TempDir(), "hold")
		app := wireapp.New(t, wireapp.WithRunner())
		t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
		run := startRunnerSmart(t, app, fakeagent.Action{MCP: []fakeagent.MCPCall{finishCall("early")}, WaitFile: hold, Name: "nofinish"})
		testx.WaitUntil(t, waitFor, func() bool { return len(held(t, app)) == 1 })
		items := held(t, app)
		if items[0].Kind != proto.TagScript || items[0].Owner != run.ID {
			t.Fatalf("runner holds %+v, want one script owned by run %s", items, run.ID)
		}

		// The finish must land before the update: one in flight when the app quits is lost.
		testx.WaitUntil(t, waitFor, func() bool {
			raw, err := os.ReadFile(filepath.Join(app.FakeDir, "mcp-finish_step-1.json"))
			return err == nil && len(raw) > 0
		})
		app.Update(t, "flow-next")
		if err := os.WriteFile(hold, nil, 0o644); err != nil {
			t.Fatal(err)
		}
		done := waitSmart(t, app, run.ID, "done")
		if o := done.Outcome; o == nil || o.Status != "done" || !o.Reported || o.Source != "agent" || done.SessionID != run.SessionID {
			t.Fatalf("run = %+v, want the finish made before the update with session %s", done, run.SessionID)
		}
		app.Contract(t, "smart-reattach", "ScriptRunsService.Get#done", done, runMask)
		testx.WaitUntil(t, waitFor, func() bool { return len(held(t, app)) == 0 })
	})

	t.Run("finish after the update", func(t *testing.T) {
		hold := filepath.Join(t.TempDir(), "hold")
		app := wireapp.New(t, wireapp.WithRunner())
		t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
		run := startRunnerSmart(t, app, fakeagent.Action{WaitFile: hold, MCPAfter: []fakeagent.MCPCall{finishCall("late")}})

		app.Update(t, "flow-next")
		if err := os.WriteFile(hold, nil, 0o644); err != nil {
			t.Fatal(err)
		}
		done := waitSmart(t, app, run.ID, "done")
		if o := done.Outcome; o == nil || o.Status != "done" || !o.Reported || o.Source != "agent" {
			t.Fatalf("run = %+v, want the finish made through the restored grant", done)
		}
		testx.WaitUntil(t, waitFor, func() bool { return len(held(t, app)) == 0 })
	})

	t.Run("no finish", func(t *testing.T) {
		hold := filepath.Join(t.TempDir(), "hold")
		app := wireapp.New(t, wireapp.WithRunner())
		t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
		run := startRunnerSmart(t, app, fakeagent.Action{WaitFile: hold, Name: "nofinish"})

		app.Update(t, "flow-next")
		if err := os.WriteFile(hold, nil, 0o644); err != nil {
			t.Fatal(err)
		}
		ended := waitSmart(t, app, run.ID, "failed")
		if ended.Outcome == nil || ended.Outcome.Reported || ended.SessionID != run.SessionID {
			t.Fatalf("run = %+v, want an agent that ended without a finish", ended)
		}
	})
}
