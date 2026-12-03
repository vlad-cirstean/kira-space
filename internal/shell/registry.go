package shell

import (
	"log/slog"
	"sync"

	"github.com/wailsapp/wails/v3/pkg/application"
)

// windowEntry is one open window's live handle plus its shell.Attach cleanup.
type windowEntry struct {
	win       *application.WebviewWindow
	detach    func()
	ephemeral bool
	order     int
	focusSeq  uint64
}

// WindowRegistry is mutex-guarded: window creation runs on the menu-click and reopen goroutine, beforeFlush on the quit goroutine.
type WindowRegistry struct {
	mu      sync.Mutex
	entries map[string]windowEntry
	focusN  uint64
	// OnChange runs outside the lock after every Add, AddEphemeral and removal.
	OnChange func()
}

func NewWindowRegistry() *WindowRegistry {
	return &WindowRegistry{entries: map[string]windowEntry{}}
}

// Add registers a newly opened window under key, replacing whatever was registered there before.
func (r *WindowRegistry) Add(key string, order int, win *application.WebviewWindow, detach func()) {
	r.mu.Lock()
	r.entries[key] = windowEntry{win: win, detach: detach, order: order}
	r.mu.Unlock()
	r.changed()
}

func (r *WindowRegistry) changed() {
	if r.OnChange != nil {
		r.OnChange()
	}
}

// AddEphemeral registers a window never restored on relaunch: it does not count toward Count or RemoveAndCount, so it never
// keeps the last real window open or hides instead of closing.
func (r *WindowRegistry) AddEphemeral(key string, win *application.WebviewWindow, detach func()) {
	r.mu.Lock()
	r.entries[key] = windowEntry{win: win, detach: detach, ephemeral: true}
	r.mu.Unlock()
	r.changed()
}

// Close asks key's window to close through its normal WindowClosing hooks. false for an unknown key.
func (r *WindowRegistry) Close(key string) bool {
	r.mu.Lock()
	e, ok := r.entries[key]
	r.mu.Unlock()
	if !ok {
		return false
	}
	e.win.Close()
	return true
}

// SetTitle retitles key's window. false for an unknown key.
func (r *WindowRegistry) SetTitle(key, title string) bool {
	r.mu.Lock()
	e, ok := r.entries[key]
	r.mu.Unlock()
	if !ok {
		return false
	}
	e.win.SetTitle(title)
	return true
}

// DetachAll runs every registered window's detach once (beforeFlush's job), so no window's bounds listener fires into
// a WindowsRepo whose *sql.DB teardown already closed.
func (r *WindowRegistry) DetachAll() {
	r.mu.Lock()
	detaches := make([]func(), 0, len(r.entries))
	for _, e := range r.entries {
		detaches = append(detaches, e.detach)
	}
	r.mu.Unlock()
	for _, detach := range detaches {
		detach()
	}
}

// Count returns the registered window count, read under the mutex RemoveAndCount uses so concurrent closes cannot race the decision.
func (r *WindowRegistry) Count() int {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.realLocked()
}

func (r *WindowRegistry) realLocked() int {
	n := 0
	for _, e := range r.entries {
		if !e.ephemeral {
			n++
		}
	}
	return n
}

// OthersReal reports how many non-ephemeral windows besides key are registered.
func (r *WindowRegistry) OthersReal(key string) int {
	r.mu.Lock()
	defer r.mu.Unlock()
	n := r.realLocked()
	if e, ok := r.entries[key]; ok && !e.ephemeral {
		n--
	}
	return n
}

// closeDecision: an ephemeral window always closes for real and drops its row. A real window hides
// instead of closing, keeping its row, only when no other real window remains.
func closeDecision(isEphemeral bool, otherRealWindows int) (hide, deleteRow bool) {
	if isEphemeral {
		return false, true
	}
	return otherRealWindows == 0, otherRealWindows > 0
}

// Focus raises key's window (AdeTaskService.FocusSession's cross-window Open); false for an unknown key (closed since the lookup).
func (r *WindowRegistry) Focus(key string) bool {
	r.mu.Lock()
	e, ok := r.entries[key]
	r.mu.Unlock()
	if !ok || e.win == nil {
		return false
	}
	slog.Info("window raise", "scope", "window", "key", key)
	// The App-level unhide does not self-dispatch; AppKit aborts when [NSApp unhide:] runs off the main thread.
	application.InvokeSync(unhideApp)
	e.win.Show()
	e.win.UnMinimise()
	e.win.Focus()
	return true
}

// Any returns one live window, or nil; attachDialogs falls back to it when app.Window.Current() cannot resolve a key window.
func (r *WindowRegistry) Any() application.Window {
	r.mu.Lock()
	defer r.mu.Unlock()
	for _, e := range r.entries {
		return e.win
	}
	return nil
}

// MainKey returns the key of the main window: the non-ephemeral window with the lowest stored
// order, smallest key as tiebreak. false when none is open.
func (r *WindowRegistry) MainKey() (string, bool) {
	r.mu.Lock()
	defer r.mu.Unlock()
	best, bestOrder, found := "", 0, false
	for k, e := range r.entries {
		if e.ephemeral {
			continue
		}
		if !found || e.order < bestOrder || (e.order == bestOrder && k < best) {
			best, bestOrder, found = k, e.order, true
		}
	}
	return best, found
}

// Touch records that key's window just took focus: later Geometry calls rank it above older ones.
func (r *WindowRegistry) Touch(key string) {
	r.mu.Lock()
	defer r.mu.Unlock()
	if e, ok := r.entries[key]; ok {
		r.focusN++
		e.focusSeq = r.focusN
		r.entries[key] = e
	}
}

// Geometry snapshots every live window for the tab-drop hit-test. Bounds, IsVisible and
// IsMinimised hop to the main thread, so they run outside r.mu.
func (r *WindowRegistry) Geometry() []WindowGeom {
	type live struct {
		key string
		e   windowEntry
	}
	r.mu.Lock()
	entries := make([]live, 0, len(r.entries))
	for k, e := range r.entries {
		if e.win != nil {
			entries = append(entries, live{k, e})
		}
	}
	r.mu.Unlock()
	geoms := make([]WindowGeom, 0, len(entries))
	for _, l := range entries {
		b := l.e.win.Bounds()
		geoms = append(geoms, WindowGeom{
			Key: l.key, Order: l.e.order, Ephemeral: l.e.ephemeral, FocusSeq: l.e.focusSeq,
			Bounds: WindowBounds{X: float64(b.X), Y: float64(b.Y), Width: float64(b.Width), Height: float64(b.Height)},
			Hidden: !l.e.win.IsVisible() || l.e.win.IsMinimised(),
		})
	}
	return geoms
}

// Has reports whether key is registered, ephemeral or not.
func (r *WindowRegistry) Has(key string) bool {
	r.mu.Lock()
	defer r.mu.Unlock()
	_, ok := r.entries[key]
	return ok
}

// Focused reports whether key's window has focus. false for an unknown key or a nil window.
func (r *WindowRegistry) Focused(key string) bool {
	r.mu.Lock()
	e, ok := r.entries[key]
	r.mu.Unlock()
	return ok && e.win != nil && e.win.IsFocused()
}

// AnyFocused reports whether any registered window is the key window. IsFocused hops to the main
// thread, so never call this on it, and handles are probed outside r.mu.
func (r *WindowRegistry) AnyFocused() bool {
	r.mu.Lock()
	wins := make([]*application.WebviewWindow, 0, len(r.entries))
	for _, e := range r.entries {
		if e.win != nil {
			wins = append(wins, e.win)
		}
	}
	r.mu.Unlock()
	for _, w := range wins {
		if w.IsFocused() {
			return true
		}
	}
	return false
}

// Keys returns every registered window's key: Quitter's LiveWindowKeys seam, read when quitting starts, not at construction.
func (r *WindowRegistry) Keys() []string {
	r.mu.Lock()
	defer r.mu.Unlock()
	keys := make([]string, 0, len(r.entries))
	for k := range r.entries {
		keys = append(keys, k)
	}
	return keys
}

// RemoveAndCount unregisters key (a no-op if unknown, e.g. a duplicate close) and runs its detach, then returns the remaining
// count atomically, so concurrent closes cannot race the decision. Only the close that empties the registry keeps its `windows` row.
func (r *WindowRegistry) RemoveAndCount(key string) (remaining int) {
	_, remaining, _ = r.removeAndCount(key)
	return remaining
}

func (r *WindowRegistry) removeAndCount(key string) (wasEphemeral bool, remaining int, found bool) {
	r.mu.Lock()
	e, ok := r.entries[key]
	if ok {
		delete(r.entries, key)
	}
	remaining = r.realLocked()
	r.mu.Unlock()
	if ok {
		e.detach()
		r.changed()
	}
	return e.ephemeral, remaining, ok
}

// RowDecision unregisters key and reports whether its windows row should be deleted (closeDecision's deleteRow); an unknown key reports false.
func (r *WindowRegistry) RowDecision(key string) bool {
	eph, remaining, found := r.removeAndCount(key)
	if !found {
		return false
	}
	_, del := closeDecision(eph, remaining)
	return del
}
