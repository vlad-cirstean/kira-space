package shell

import (
	"github.com/wailsapp/wails/v3/pkg/application"
	"github.com/wailsapp/wails/v3/pkg/events"

	"github.com/kirathecat/kira-studio/internal/ids"
)

// WindowOpenerDeps is what OpenWindow, OpenNewWindow and ReopenWindows share.
type WindowOpenerDeps struct {
	Lifecycle
	App        *application.App
	WindowDeps WindowDeps
	Cfg        Config
}

// GetPrimary() reads a cache macOS fills only once its native run loop fires
// ApplicationDidFinishLaunching, strictly after app.Run() is called; OpenWindow tolerates a nil
// screen.
func OpenWindow(d WindowOpenerDeps, rec WindowRecord) {
	var primaryWorkArea *application.Rect
	if screen := d.App.Screen.GetPrimary(); screen != nil {
		primaryWorkArea = &screen.WorkArea
	}
	win := d.App.Window.NewWithOptions(Options(Harden(), rec, primaryWorkArea, d.Cfg))
	detach := Attach(win, d.WindowDeps, rec.Key)
	if rec.Bounds != nil {
		win.OnWindowEvent(events.Common.WindowRuntimeReady, func(*application.WindowEvent) {
			EnsureOnScreen(win, d.App)
		})
	}
	ephemeral := d.IsEphemeral(rec.Key)
	if ephemeral {
		d.Windows.AddEphemeral(rec.Key, WailsWindow{win}, detach)
	} else {
		d.Windows.Add(rec.Key, rec.Order, WailsWindow{win}, detach)
	}
	wireLifecycle(d, win, rec.Key, ephemeral)
}

func wireLifecycle(d WindowOpenerDeps, win *application.WebviewWindow, key string, ephemeral bool) {
	AttachCloseFlush(win, key, d.CloseFlush, func() bool { return d.HideOnClose(key, ephemeral) }, d.Quitter.Quitting)
	win.OnWindowEvent(events.Common.WindowFocus, func(*application.WindowEvent) { d.Windows.Touch(key) })
	win.OnWindowEvent(events.Common.WindowClosing, func(*application.WindowEvent) { d.Closing(key) })
}

// OpenNewWindow is the *New Window* (⇧⌘N) menu command: a fresh workbench, ordered after
// every existing one, cascaded from whichever window is currently focused.
func OpenNewWindow(d WindowOpenerDeps) { OpenNewWindowKeyed(d, ids.NewID()) }

// OpenNewWindowKeyed is OpenNewWindow under a caller-chosen key, so state registered for that key
// beforehand is there before the page boots.
func OpenNewWindowKeyed(d WindowOpenerDeps, key string) {
	rec, ok := CreateRecord(d.Repo, key)
	if !ok {
		return
	}
	rec.Bounds = CascadeFrom(d.App.Window.Current())
	OpenWindow(d, rec)
}

// ReopenWindows is the Dock-reopen path (only with zero live windows): bring back the highest-order
// stored workbench, or mint "main" if every row is gone.
func ReopenWindows(d WindowOpenerDeps) {
	if rec, ok := ReopenRecord(d.Repo); ok {
		OpenWindow(d, rec)
	}
}
