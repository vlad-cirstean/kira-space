package adeflow_test

import (
	"os"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/scripts"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Contract setup-reattach: tests/ui/ade-v2-setup-reattach.spec.ts reads these.

// setupFixture is a task whose prepare script (a Run script with a saved secret) waits for
// flag("setup") on the runner; the step's agent finishes at once.
func setupFixture(t *testing.T) (*taskFixture, func(string) string) {
	t.Helper()
	flag := holdDir(t)
	f := newTaskFixture(t, []fakeagent.Action{{Name: "done"}}, flowharness.WithRunner())
	releaseHolds(t, flag, "setup")
	tok := secretValue
	normalScript(t, f.app, scripts.CustomScriptFields{
		Name:    "Slow install",
		Command: "echo before\necho \"token=$KIRA_PARAM_TOKEN\"\nwhile [ ! -e " + flag("setup") + " ]; do sleep 0.1; done\necho after\necho \"token=$KIRA_PARAM_TOKEN\"",
		Params:  []scripts.Param{{Name: "token", Type: scripts.ParamText, Secret: true}},
	}, map[string]*string{"token": &tok})
	setPrepareRun(t, f.app, f.repoID, runRef("Slow install", nil))
	br, err := f.app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: branchOf(t, board(t, f.app), f.taskID, f.repoID).ID, Name: "feat/api-setup"})
	if err != nil {
		t.Fatal(err)
	}
	// The launch starts the setup and answers E_PREPARING until it ends.
	if _, err := f.app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID}); err == nil || !strings.Contains(err.Error(), "E_PREPARING") {
		t.Fatalf("StartAdHoc = %v, want E_PREPARING", err)
	}
	waitSetup(t, f, "running")
	testx.WaitUntil(t, waitFor, func() bool { return strings.Contains(logText(t, f.app, "setup", setupBranch(t, f)), "before") })
	return f, flag
}

func setupBranch(t *testing.T, f *taskFixture) string {
	t.Helper()
	return branchOf(t, board(t, f.app), f.taskID, f.repoID).ID
}

// A prepare script runs on the runner: an app update leaves it running, the next start follows it
// with the output it already stored, its end is recorded once and the step waiting on it then
// launches. Stop all at the quit fails it as before.
func TestSetupSurvivesUpdate(t *testing.T) {
	t.Run("keep running", func(t *testing.T) {
		f, flag := setupFixture(t)
		id := setupBranch(t, f)
		held := f.app.W.AgentRunner.Held()
		if len(held) != 1 || held[0].Kind != proto.TagRun || held[0].Owner != "setup-"+id {
			t.Fatalf("runner holds %+v, want the setup session", held)
		}

		f.app.Update(t, "flow-next")
		if br := waitSetup(t, f, "running"); br.ID != id {
			t.Fatalf("setup after the update = %+v, want the same branch still running", br)
		}
		if err := os.WriteFile(flag("setup"), nil, 0o644); err != nil {
			t.Fatal(err)
		}
		br := waitSetup(t, f, "ready")
		out := logText(t, f.app, "setup", br.ID)
		if strings.Count(out, "before") != 1 || strings.Count(out, "after") != 1 || strings.Count(out, "token="+scripts.SecretMask) != 2 || strings.Contains(out, secretValue) {
			t.Fatalf("setup log = %q, want before and after once and the secret masked", out)
		}
		f.app.Contract(t, "setup-reattach", "AdeTaskService.ReadLog#setup-ready", strings.Split(strings.TrimSpace(out), "\n"))
		l, err := f.app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID})
		if err != nil {
			t.Fatalf("StartAdHoc once the setup is ready: %v", err)
		}
		f.app.OpenLaunch(t, l)
		waitSession(t, f.app, l.SessionID, "stopped")
		testx.WaitUntil(t, waitFor, func() bool { return len(f.app.W.AgentRunner.Held()) == 0 })
	})

	t.Run("stop all", func(t *testing.T) {
		f, _ := setupFixture(t)
		f.app.W.Work.SetQuitStops(true)
		f.app.Update(t, "flow-next")
		br := waitSetup(t, f, "failed")
		if !strings.Contains(br.Setup.Note, "closed while it ran") {
			t.Fatalf("setup note = %q, want the restart reason", br.Setup.Note)
		}
		if held := f.app.W.AgentRunner.Held(); len(held) != 0 {
			t.Fatalf("runner holds %+v after Stop all, want nothing", held)
		}
	})
}
