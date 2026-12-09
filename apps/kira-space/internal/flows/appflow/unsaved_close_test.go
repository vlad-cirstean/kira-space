package appflow_test

import (
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// TestUnsavedClose is the backend half of the unsaved-files close hold; Contract unsaved-close:
// tests/ui/opened-file-edit.spec.ts asserts the page publishes the same counts and answers a held
// close the same way. The hold's decision inside AttachCloseFlush needs a real Wails window, so
// this flow covers the coordinator seam, the quit gate and CloseDiscarding.
func TestUnsavedClose(t *testing.T) {
	app := flowharness.New(t)
	addWindows(t, app, "w-a", "w-b")
	setUnsaved := func(key string, n int) error {
		return app.W.Lifecycle.SetUnsaved(bridge.LifecycleSetUnsavedArgs{WindowKey: key, Count: n})
	}

	t.Run("bad counts are contract errors", func(t *testing.T) {
		for _, args := range []bridge.LifecycleSetUnsavedArgs{{WindowKey: "w-a", Count: -1}, {WindowKey: "w-a", Count: 100001}, {Count: 1}} {
			if e := testx.AsIpcErr(t, app.W.Lifecycle.SetUnsaved(args)); e.Code != string(ipcerr.CodeContract) {
				t.Errorf("SetUnsaved(%+v) code = %s, want %s", args, e.Code, ipcerr.CodeContract)
			}
		}
	})

	t.Run("quit status sums every window and the gate asks", func(t *testing.T) {
		app.Contract(t, "unsaved-close", "args:LifecycleService.SetUnsaved", bridge.LifecycleSetUnsavedArgs{WindowKey: "w-a", Count: 2})
		if err := setUnsaved("w-a", 2); err != nil {
			t.Fatal(err)
		}
		if err := setUnsaved("w-b", 1); err != nil {
			t.Fatal(err)
		}
		st, err := app.W.Lifecycle.QuitStatus()
		if err != nil || st.Unsaved != 3 || st.Total() != 0 {
			t.Fatalf("QuitStatus = %+v, %v, want unsaved 3 and no live work", st, err)
		}
		if app.W.Quitter.ShouldQuit() {
			t.Fatal("ShouldQuit allowed a quit with unsaved files")
		}
		testx.WaitUntil(t, waitFor, func() bool { return len(quitPrompts(app)) == 1 })
		asking, _ := app.W.Lifecycle.QuitStatus()
		app.Contract(t, "unsaved-close", "LifecycleService.QuitStatus#asking", asking)
		if len(app.Events.Since(0, appevent.ChannelFlushBeforeClose)) != 0 {
			t.Fatal("the flush started before the user confirmed")
		}
		app.W.Lifecycle.CancelQuit()
		testx.WaitUntil(t, waitFor, func() bool { return len(quitPrompts(app)) == 0 })
	})

	t.Run("discarding releases and closes the window", func(t *testing.T) {
		app.WindowMgr.Known["w-a"] = true
		args := bridge.LifecycleWindowArgs{WindowKey: "w-a"}
		app.Contract(t, "unsaved-close", "args:LifecycleService.CloseDiscarding", args)
		if err := app.W.Lifecycle.CloseDiscarding(args); err != nil {
			t.Fatal(err)
		}
		if !slices.Contains(app.WindowMgr.Closed, "w-a") {
			t.Fatalf("closed = %v, want w-a", app.WindowMgr.Closed)
		}
		if e := testx.AsIpcErr(t, app.W.Lifecycle.CloseDiscarding(bridge.LifecycleWindowArgs{})); e.Code != string(ipcerr.CodeContract) {
			t.Fatalf("empty key code = %s, want %s", e.Code, ipcerr.CodeContract)
		}
	})

	t.Run("cleared counts quit without asking", func(t *testing.T) {
		for _, key := range []string{"w-a", "w-b"} {
			if err := setUnsaved(key, 0); err != nil {
				t.Fatal(err)
			}
		}
		if st, _ := app.W.Lifecycle.QuitStatus(); st.Unsaved != 0 {
			t.Fatalf("QuitStatus = %+v, want no unsaved", st)
		}
		if app.W.Quitter.ShouldQuit() {
			t.Fatal("first ShouldQuit allowed the quit before the flush")
		}
		app.Events.Wait(t, appevent.ChannelFlushBeforeClose, nil, waitFor)
		if p := quitPrompts(app); p != nil {
			t.Fatalf("quit prompts = %+v, want none", p)
		}
	})
}
