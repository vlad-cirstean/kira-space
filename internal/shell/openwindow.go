package shell

import (
	"log/slog"

	"github.com/wailsapp/wails/v3/pkg/application"
	"github.com/wailsapp/wails/v3/pkg/events"

	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/terminal"
)

// WindowRepo is what OpenWindow/OpenNewWindow/ReopenWindows need from an app's own
// *repos.WindowsRepo — WindowStore's own SetBounds (Attach's write) plus List/Create/Delete.
type WindowRepo interface {
	WindowStore
	List() ([]WindowRecord, error)
	Create(rec WindowRecord) error
	Delete(key string) error
}

func ToWindowRecord(key string, order int, bounds *WindowBounds) WindowRecord {
	return WindowRecord{Key: key, Order: order, Bounds: bounds}
}

// Lifecycle is what a window's close runs through, whatever owns the window: Terminal is the
// terminal.Registry, not the Wails-bound TerminalService.
type Lifecycle struct {
	Windows    *WindowRegistry
	CloseFlush *CloseFlushCoordinator
	Quitter    *Quitter
	Terminal   *terminal.Registry
	Repo       WindowRepo
	// Ephemeral reports windows that are never restored on relaunch and never count as the last
	// window. nil = none.
	Ephemeral func(key string) bool
	// BeforeClose runs once per closing window before its terminals close, so a module can hand
	// terminals to another window first. nil = none.
	BeforeClose []func(key string)
	// OnWindowClosing runs once per closing window, after its terminals close — for modules that
	// own window-scoped streams (Docker). nil = none.
	OnWindowClosing []func(key string)
}

// IsEphemeral applies Ephemeral, false without one.
func (l Lifecycle) IsEphemeral(key string) bool { return l.Ephemeral != nil && l.Ephemeral(key) }

// HideOnClose reports whether closing key hides it (the last real window) instead of closing it.
func (l Lifecycle) HideOnClose(key string, ephemeral bool) bool {
	hide, _ := closeDecision(ephemeral, l.Windows.OthersReal(key))
	return hide
}

// Closing runs once a window is closing for good.
func (l Lifecycle) Closing(key string) {
	l.Quitter.Flushed(key)
	for _, fn := range l.BeforeClose {
		fn(key)
	}
	l.Terminal.CloseWindow(key)
	for _, fn := range l.OnWindowClosing {
		fn(key)
	}
	if l.Windows.RowDecision(key) {
		if err := l.Repo.Delete(key); err != nil {
			slog.Warn("delete window row", "scope", "window", "key", key, "err", err)
		}
	}
}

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

// CreateRecord stores a window row for key ordered after every existing one; false when the store
// failed (logged).
func CreateRecord(repo WindowRepo, key string) (WindowRecord, bool) {
	records, err := repo.List()
	if err != nil {
		slog.Error("list windows", "scope", "window", "err", err)
		return WindowRecord{}, false
	}
	order := 0
	for _, r := range records {
		if r.Order >= order {
			order = r.Order + 1
		}
	}
	rec := WindowRecord{Key: key, Order: order}
	if err := repo.Create(rec); err != nil {
		slog.Error("create window", "scope", "window", "err", err)
		return WindowRecord{}, false
	}
	return rec, true
}

// ReopenWindows is the Dock-reopen path (only with zero live windows): bring back the highest-order
// stored workbench, or mint "main" if every row is gone.
func ReopenWindows(d WindowOpenerDeps) {
	if rec, ok := ReopenRecord(d.Repo); ok {
		OpenWindow(d, rec)
	}
}

// ReopenRecord picks the row ReopenWindows brings back, creating one when none is left.
func ReopenRecord(repo WindowRepo) (WindowRecord, bool) {
	records, err := repo.List()
	if err != nil {
		slog.Error("list windows for reopen", "scope", "window", "err", err)
		return WindowRecord{}, false
	}
	if len(records) == 0 {
		rec := WindowRecord{Key: ids.NewID(), Order: 0}
		if err := repo.Create(rec); err != nil {
			slog.Error("create window for reopen", "scope", "window", "err", err)
			return WindowRecord{}, false
		}
		return rec, true
	}
	best := records[0]
	for _, r := range records[1:] {
		if r.Order > best.Order {
			best = r
		}
	}
	return best, true
}
