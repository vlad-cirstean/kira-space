package termflow_test

import (
	"encoding/base64"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/shell"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/appevent"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/prompts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scriptruns"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// tagScript is the kind the runner gives a script session.
const tagScript = "script"

// runnerScript starts a held terminal script on the runner and returns its run.
func runnerScript(t *testing.T, app *wireapp.App, flag string) scriptruns.Run {
	t.Helper()
	rec := newScript(t, app, scripts.CustomScriptFields{
		Name: "serve", Command: "echo before; while [ ! -e " + flag + " ]; do sleep 0.1; done; echo after",
	})
	startTerminalRun(t, app, "t-serve", scriptruns.RunArgs{ScriptID: rec.ID})
	waitMatch(t, app, 0, "w1", "t-serve", line("before"))
	return runOf(t, app, "t-serve")
}

// A terminal script runs on the runner: an app update leaves it running on the old daemon, the
// next start reattaches its terminal with what it printed, and its end is recorded once. Stop all
// at the quit ends it instead.
func TestScriptSurvivesUpdate(t *testing.T) {
	t.Run("keep running", scriptKeptAcrossUpdate)
	t.Run("stop all", scriptStoppedAtQuit)
}

func scriptKeptAcrossUpdate(t *testing.T) {
	flag := filepath.Join(t.TempDir(), "go")
	app := wireapp.New(t, wireapp.WithRunner())
	t.Cleanup(func() { _ = os.WriteFile(flag, nil, 0o644) })
	run := runnerScript(t, app, flag)

	items := held(t, app)
	if len(items) != 1 || items[0].Kind != tagScript || items[0].Owner != run.ID {
		t.Fatalf("runner holds %+v, want one script owned by run %s", items, run.ID)
	}
	st, err := app.W.Lifecycle.QuitStatus()
	if err != nil {
		t.Fatal(err)
	}
	if st.Scripts != 1 || st.Keepable != 1 {
		t.Fatalf("QuitStatus = %+v, want one script kept by Keep running", st)
	}

	app.Update(t, "flow-next")
	after := runOf(t, app, "t-serve")
	if after.State != "running" || after.Outcome != nil || after.ID != run.ID {
		t.Fatalf("after the update the run = %+v, want the same run still running", after)
	}
	if st, _ := app.W.Lifecycle.QuitStatus(); st.Scripts != 1 {
		t.Fatalf("QuitStatus after the update = %+v, want the reattached script counted", st)
	}

	testx.WaitUntil(t, waitFor, func() bool { return strings.Contains(string(session(t, app, "t-serve").Held), "before") })
	claimed, err := app.W.Terminal.Claim(terminal.AdoptArgs{TerminalID: "t-serve", WindowKey: "w1"})
	if err != nil {
		t.Fatalf("Claim reattached script terminal: %v", err)
	}
	raw, _ := base64.StdEncoding.DecodeString(claimed.Data)
	if !strings.Contains(string(raw), "before") {
		t.Fatalf("claim replayed %q, want the output from before the update", raw)
	}
	app.Contract(t, "script-reattach", "TerminalService.Claim", claimed)

	mark := app.Events.Mark()
	if err := os.WriteFile(flag, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitMatch(t, app, mark, "w1", "t-serve", line("after"))
	done := waitRun(t, app, "t-serve", "done")
	if done.Outcome == nil || done.Outcome.ExitCode == nil || *done.Outcome.ExitCode != 0 {
		t.Fatalf("finished run = %+v, want exit 0", done)
	}
	finished := 0
	for _, ev := range app.Events.Since(mark, bridge.ChannelScriptRunsChanged) {
		var r scriptruns.Run
		ev.Decode(t, &r)
		if r.ID == run.ID && r.State == "done" {
			finished++
		}
	}
	if finished != 1 {
		t.Fatalf("the run was recorded done %d times, want once", finished)
	}
	testx.WaitUntil(t, waitFor, func() bool { return len(held(t, app)) == 0 })
}

// Stop all leaves no script on the runner: the run is ended by the quit and the next start holds no
// session.
func scriptStoppedAtQuit(t *testing.T) {
	flag := filepath.Join(t.TempDir(), "go")
	app := wireapp.New(t, wireapp.WithRunner())
	t.Cleanup(func() { _ = os.WriteFile(flag, nil, 0o644) })
	app.SeedWindows(window)
	run := runnerScript(t, app, flag)

	release := app.HoldFlush()
	defer release()
	app.RequestQuit(t)
	// A backend that asks is still up and stays so; one that allowed the quit is gone.
	var st shell.QuitStatus
	var err error
	testx.WaitUntil(t, wait, func() bool {
		st, err = app.W.Lifecycle.QuitStatus()
		return err != nil || st.Asking
	})
	if err != nil || !st.Asking {
		t.Fatal("ShouldQuit allowed a quit with a script on the runner")
	}
	testx.WaitUntil(t, waitFor, func() bool {
		list, err := app.W.PromptsSvc.List()
		if err != nil {
			t.Fatal(err)
		}
		for _, p := range list {
			if p.Kind == prompts.KindQuit {
				return true
			}
		}
		return false
	})
	mark := app.Events.Mark()
	if err := app.W.Lifecycle.ConfirmQuit(bridge.LifecycleConfirmQuitArgs{Work: bridge.QuitWorkStop}); err != nil {
		t.Fatal(err)
	}
	app.Events.WaitAfter(t, mark, appevent.ChannelFlushBeforeClose, nil, wait)
	app.W.Lifecycle.Flushed(bridge.LifecycleFlushedArgs{WindowKey: window})
	app.WaitExit(t)

	app.Update(t, "flow-next")
	ended := runOf(t, app, "t-serve")
	if ended.ID != run.ID || ended.State == "running" || ended.Outcome == nil || ended.Outcome.Source != "restart" || !strings.Contains(ended.Outcome.Reason, "quit") {
		t.Fatalf("run after Stop all = %+v, want ended by the quit", ended)
	}
	if left := held(t, app); len(left) != 0 {
		t.Fatalf("runner holds %+v after Stop all, want nothing", left)
	}
}
