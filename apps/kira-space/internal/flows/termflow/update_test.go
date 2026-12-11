package termflow_test

import (
	"encoding/base64"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/prompts"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/scriptruns"
	"github.com/kirathecat/kira-studio/internal/scripts"
	"github.com/kirathecat/kira-studio/internal/terminal"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// runnerScript starts a held terminal script on the runner and returns its run.
func runnerScript(t *testing.T, app *flowharness.App, flag string) scriptruns.Run {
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
	app := flowharness.New(t, flowharness.WithRunner())
	t.Cleanup(func() { _ = os.WriteFile(flag, nil, 0o644) })
	run := runnerScript(t, app, flag)

	held := app.W.AgentRunner.Held()
	if len(held) != 1 || held[0].Kind != proto.TagScript || held[0].Owner != run.ID {
		t.Fatalf("runner holds %+v, want one script owned by run %s", held, run.ID)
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

	testx.WaitUntil(t, waitFor, func() bool { return strings.Contains(string(app.W.TermRegistry.HeldOutput("t-serve")), "before") })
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
		if r, ok := ev.Data.(scriptruns.Run); ok && r.ID == run.ID && r.State == "done" {
			finished++
		}
	}
	if finished != 1 {
		t.Fatalf("the run was recorded done %d times, want once", finished)
	}
	testx.WaitUntil(t, waitFor, func() bool { return len(app.W.AgentRunner.Held()) == 0 })
}

// Stop all leaves no script on the runner: the run is ended by the quit and the next start holds no
// session.
func scriptStoppedAtQuit(t *testing.T) {
	flag := filepath.Join(t.TempDir(), "go")
	app := flowharness.New(t, flowharness.WithRunner())
	t.Cleanup(func() { _ = os.WriteFile(flag, nil, 0o644) })
	app.W.Windows.Add(window, 0, nil, func() {})
	run := runnerScript(t, app, flag)

	if app.W.Quitter.ShouldQuit() {
		t.Fatal("ShouldQuit allowed a quit with a script on the runner")
	}
	testx.WaitUntil(t, waitFor, func() bool {
		for _, p := range app.W.Prompts.List() {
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
	testx.WaitUntil(t, wait, app.W.Quitter.ShouldQuit)

	app.Update(t, "flow-next")
	ended := runOf(t, app, "t-serve")
	if ended.ID != run.ID || ended.State == "running" || ended.Outcome == nil || ended.Outcome.Source != "restart" || !strings.Contains(ended.Outcome.Reason, "quit") {
		t.Fatalf("run after Stop all = %+v, want ended by the quit", ended)
	}
	if held := app.W.AgentRunner.Held(); len(held) != 0 {
		t.Fatalf("runner holds %+v after Stop all, want nothing", held)
	}
}
