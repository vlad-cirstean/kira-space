package windowflow_test

import (
	"context"
	"path/filepath"
	"slices"
	"testing"
	"time"

	corewindowsvc "github.com/kirathecat/kira-studio/internal/windowsvc"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/appevent"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/prompts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/windowsvc"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

var ctx = context.Background()

const waitFor = 20 * time.Second

func ensure(t *testing.T, app *wireapp.App, key string) {
	t.Helper()
	if _, err := app.W.WindowsSvc.Ensure(windowsvc.EnsureArgs{WindowKey: key}); err != nil {
		t.Fatalf("Ensure %s: %v", key, err)
	}
}

func openShell(t *testing.T, app *wireapp.App, id, key string) {
	t.Helper()
	if _, err := app.W.Terminal.Open(terminal.OpenArgs{TerminalID: id, WindowKey: key, Cwd: app.Home, Cols: 80, Rows: 24}); err != nil {
		t.Fatalf("Terminal.Open %s in %s: %v", id, key, err)
	}
}

func tabIDs(t *testing.T, app *wireapp.App, key string) []string {
	t.Helper()
	tabs, err := app.W.Tabs.List(bridge.TabsListArgs{WindowKey: key})
	if err != nil {
		t.Fatalf("Tabs.List %s: %v", key, err)
	}
	ids := make([]string, 0, len(tabs))
	for _, tb := range tabs {
		ids = append(ids, tb.ID)
	}
	slices.Sort(ids)
	return ids
}

func TestTwoWindowsIsolation(t *testing.T) {
	app := wireapp.New(t)
	app.SeedWindows("w-a", "w-b")
	for _, key := range []string{"w-a", "w-b"} {
		ensure(t, app, key)
	}
	openShell(t, app, "t-a1", "w-a")
	openShell(t, app, "t-a2", "w-a")
	openShell(t, app, "t-b1", "w-b")
	for id, want := range map[string]string{"t-a1": "w-a", "t-a2": "w-a", "t-b1": "w-b"} {
		if got, ok := windowOf(t, app, id); !ok || got != want {
			t.Fatalf("WindowOf(%s) = %q, %v, want %s", id, got, ok, want)
		}
	}

	save := func(key, id string) {
		t.Helper()
		ws := "ws"
		rec := model.TabRecord{ID: id, Path: "/" + id, Kind: "terminal", State: []byte(`{}`), Active: true, WorkspaceID: &ws}
		if err := app.W.Tabs.Save(bridge.TabsSaveArgs{WindowKey: key, Tabs: []model.TabRecord{rec}}); err != nil {
			t.Fatalf("Tabs.Save %s: %v", key, err)
		}
	}
	save("w-a", "tab-a")
	save("w-b", "tab-b")

	// A close ack for one window, with nothing parked on it, changes nothing for another.
	app.W.Lifecycle.WindowFlushed(bridge.LifecycleWindowFlushedArgs{WindowKey: "w-a"})
	app.W.Lifecycle.WindowFlushed(bridge.LifecycleWindowFlushedArgs{WindowKey: "w-ghost"})

	// Before the close: closing a window forgets its rows.
	if got := tabIDs(t, app, "w-a"); !slices.Equal(got, []string{"tab-a"}) {
		t.Fatalf("w-a tabs = %v", got)
	}
	mark := app.Events.Mark()
	app.WindowMgr.Close(t, "w-a")
	for _, id := range []string{"t-a1", "t-a2"} {
		if _, ok := windowOf(t, app, id); ok {
			t.Fatalf("terminal %s outlived its window", id)
		}
	}
	if got, ok := windowOf(t, app, "t-b1"); !ok || got != "w-b" {
		t.Fatalf("closing w-a touched w-b's terminal: %q, %v", got, ok)
	}
	if got := tabIDs(t, app, "w-b"); !slices.Equal(got, []string{"tab-b"}) {
		t.Fatalf("w-b tabs = %v", got)
	}

	// Settings are app-wide: one broadcast, not addressed to either window.
	on := true
	if _, err := app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{Agent: &model.AgentPatch{KeepAwakeWithAgents: &on}}}); err != nil {
		t.Fatal(err)
	}
	ev := app.Events.WaitAfter(t, mark, appevent.ChannelSettingsChanged, nil, waitFor)
	if ev.Window != "" || ev.Focused {
		t.Fatalf("settings change addressed to %q (focused %v), want a broadcast", ev.Window, ev.Focused)
	}
	app.Restart()
	if got := tabIDs(t, app, "w-b"); !slices.Equal(got, []string{"tab-b"}) {
		t.Fatalf("w-b tabs after restart = %v", got)
	}
}

func TestFocusSessionAcrossWindows(t *testing.T) {
	app := wireapp.New(t, wireapp.WithTrackerGrace(time.Second))
	app.SeedWindows("w-a", "w-b")
	for _, key := range []string{"w-a", "w-b"} {
		ensure(t, app, key)
	}
	app.Scenario(fakeagent.Scenario{Claude: map[string][]fakeagent.Action{"*": {{Name: "sleep"}}}})
	bare := app.NewBare("api-remote")
	seed := app.NewRepo("api-seed")
	seed.Commit("base", map[string]string{"base.txt": "base\n"})
	bare.PushFrom(seed)
	repo := bare.Clone(filepath.Join(app.Work, "api"))
	rec, err := app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: repo.Dir})
	if err != nil {
		t.Fatal(err)
	}
	task, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Fix login", CodeRepoIDs: []string{rec.ID}})
	if err != nil {
		t.Fatal(err)
	}
	b, err := app.W.AdeTask.Board(ctx)
	if err != nil {
		t.Fatal(err)
	}
	var branchID string
	for _, br := range b.Branches {
		if br.TaskID == task.ID {
			branchID = br.ID
		}
	}
	// Starting a branch session needs its worktree, which naming the branch creates.
	named, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: branchID, Name: "feat/api-focus"})
	if err != nil {
		t.Fatal(err)
	}
	branchID = named.ID
	var launch adewire.Launch
	testx.WaitUntil(t, waitFor, func() bool {
		var err error
		launch, err = app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: branchID})
		return err == nil
	})
	if _, err := app.W.Terminal.Open(terminal.OpenArgs{
		TerminalID: launch.TerminalID, Cwd: launch.Cwd, Cols: 100, Rows: 30, WindowKey: "w-a",
		Command: launch.Command, LaunchKind: terminal.LaunchKindAgent,
	}); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		res, _ := app.W.AdeTask.Sessions(ctx)
		for _, s := range res.Sessions {
			if s.ID == launch.SessionID {
				return s.State == "running"
			}
		}
		return false
	})

	mark := app.Events.Mark()
	focused, err := app.W.AdeTask.FocusSession(ctx, adewire.FocusSessionArgs{SessionID: launch.SessionID})
	if err != nil || !focused {
		t.Fatalf("FocusSession = %v, %v", focused, err)
	}
	if got := app.WindowMgr.Log().Focused; len(got) == 0 || got[len(got)-1] != "w-a" {
		t.Fatalf("focused %v, want w-a", got)
	}
	app.Events.WaitAfter(t, mark, adewire.ChannelOpenSession, nil, waitFor)
	for _, ev := range app.Events.Since(mark, adewire.ChannelOpenSession) {
		if ev.Window != "w-a" {
			t.Fatalf("open-session reached %q, want only w-a", ev.Window)
		}
	}

	// A window that closed meanwhile reads as false, never an error.
	app.WindowMgr.Close(t, "w-a")
	if focused, err := app.W.AdeTask.FocusSession(ctx, adewire.FocusSessionArgs{SessionID: launch.SessionID}); err != nil || focused {
		t.Fatalf("FocusSession after its window closed = %v, %v, want false", focused, err)
	}
}

func TestOpenNewWindow(t *testing.T) {
	app := wireapp.New(t)
	before := len(app.WindowMgr.Log().Opened)
	if err := app.W.WindowsSvc.OpenNew(); err != nil {
		t.Fatal(err)
	}
	var key string
	testx.WaitUntil(t, waitFor, func() bool {
		opened := app.WindowMgr.Log().Opened
		if len(opened) > before {
			key = opened[len(opened)-1].Key
		}
		return key != ""
	})
	if got := len(app.WindowMgr.Log().Opened) - before; got != 1 {
		t.Fatalf("OpenNewWindow calls = %d, want 1", got)
	}
	// The page the shell opens registers itself on boot.
	ensure(t, app, key)
	if res, err := app.W.WindowsSvc.Ensure(windowsvc.EnsureArgs{WindowKey: key}); err != nil || res.Mode != "git" {
		t.Fatalf("Ensure of the new window = %+v, %v, want mode git", res, err)
	}
	if err := (&corewindowsvc.Service{}).OpenNew(); err == nil {
		t.Fatal("OpenNew without a shell succeeded")
	}
}

func quitPrompts(t *testing.T, app *wireapp.App) []prompts.Routed {
	t.Helper()
	list, err := app.W.PromptsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	var out []prompts.Routed
	for _, p := range list {
		if p.Kind == prompts.KindQuit {
			out = append(out, p)
		}
	}
	return out
}
