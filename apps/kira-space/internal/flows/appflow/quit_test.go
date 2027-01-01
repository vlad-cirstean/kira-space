package appflow_test

import (
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/appevent"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scriptruns"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/shell"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

func TestQuitConfirm(t *testing.T) {
	app := wireapp.New(t)
	main := app.FirstWindow()
	hold := filepath.Join(t.TempDir(), "hold")
	claude(app, map[string][]fakeagent.Action{"*": {{WaitFile: hold}, {Name: "done"}}})
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	app.StartAgent(t, "Fix login", rec.ID, "feat/api-quit")
	script, err := app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{
		Name: "ask", Kind: scripts.KindSmart, Command: "Say hi", Color: "blue",
	}})
	if err != nil {
		t.Fatal(err)
	}
	scriptArgs := scriptruns.RunArgs{ScriptID: script.ID}
	preview, err := app.W.ScriptRuns.Preview(scriptArgs)
	if err != nil {
		t.Fatal(err)
	}
	scriptRun, err := app.W.ScriptRuns.Start(scriptruns.StartArgs{RunArgs: scriptArgs, Hash: preview.Hash})
	if err != nil {
		t.Fatal(err)
	}
	status := func() shell.QuitStatus {
		st, err := app.W.Lifecycle.QuitStatus()
		if err != nil {
			t.Fatal(err)
		}
		return st
	}
	testx.WaitUntil(t, waitFor, func() bool { return status().Agents == 1 && status().Scripts == 1 })
	if quitPrompts(t, app) != nil {
		t.Fatal("a quit prompt exists before any quit")
	}

	// Held, so the test alone acknowledges the flush.
	release := app.HoldFlush()
	defer release()
	app.RequestQuit(t)
	if _, err := app.W.Settings.GetAll(); err != nil {
		t.Log(err)
		t.Fatal("ShouldQuit allowed a quit with live work")
	}
	testx.WaitUntil(t, waitFor, func() bool { return len(quitPrompts(t, app)) == 1 })
	if p := quitPrompts(t, app)[0]; p.Target != main {
		t.Fatalf("quit prompt = %+v, want it on the main window", p)
	}
	asking := status()
	if want := (shell.QuitStatus{Asking: true, Agents: 1, Scripts: 1}); asking != want {
		t.Fatalf("QuitStatus = %+v, want %+v", asking, want)
	}
	app.Contract(t, "quit-confirm", "LifecycleService.QuitStatus#asking", asking)
	if len(app.Events.Since(0, appevent.ChannelFlushBeforeClose)) != 0 {
		t.Fatal("the flush started before the user confirmed")
	}

	app.W.Lifecycle.CancelQuit()
	testx.WaitUntil(t, waitFor, func() bool { return len(quitPrompts(t, app)) == 0 })
	if status().Asking {
		t.Fatal("QuitStatus still asking after Cancel")
	}
	if _, err := app.W.Settings.GetAll(); err != nil {
		t.Fatalf("bound calls dead after Cancel: %v", err)
	}
	app.RequestQuit(t)
	if _, err := app.W.Settings.GetAll(); err != nil {
		t.Log(err)
		t.Fatal("ShouldQuit allowed a quit after Cancel")
	}
	testx.WaitUntil(t, waitFor, func() bool { return len(quitPrompts(t, app)) == 1 })

	mark := app.Events.Mark()
	if err := app.W.Lifecycle.ConfirmQuit(bridge.LifecycleConfirmQuitArgs{Work: bridge.QuitWorkStop}); err != nil {
		t.Fatal(err)
	}
	app.Events.WaitAfter(t, mark, appevent.ChannelFlushBeforeClose, nil, waitFor)
	if len(quitPrompts(t, app)) != 0 {
		t.Fatal("the quit prompt outlived Stop all")
	}
	app.W.Lifecycle.Flushed(bridge.LifecycleFlushedArgs{WindowKey: main})
	app.WaitExit(t)

	app.Restart()
	if got, err := app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: scriptRun.RunID}); err != nil || !got.Resumable {
		t.Fatalf("script run after the quit = %+v, %v, want resumable", got, err)
	}
}

// A quit with nothing live raises no prompt.
func TestQuitWithoutLiveWorkAsksNothing(t *testing.T) {
	app := wireapp.New(t)
	release := app.HoldFlush()
	defer release()
	app.RequestQuit(t)
	if _, err := app.W.Settings.GetAll(); err != nil {
		t.Log(err)
		t.Fatal("first ShouldQuit allowed the quit before the flush")
	}
	app.Events.Wait(t, appevent.ChannelFlushBeforeClose, nil, waitFor)
	if p := quitPrompts(t, app); p != nil {
		t.Fatalf("quit prompts = %+v, want none", p)
	}
	if st, _ := app.W.Lifecycle.QuitStatus(); st.Asking {
		t.Fatalf("QuitStatus = %+v, want not asking", st)
	}
	app.W.Lifecycle.Flushed(bridge.LifecycleFlushedArgs{WindowKey: app.FirstWindow()})
	app.WaitExit(t)
}
