package shell

import (
	"log/slog"
	"sync"
)

// Window is one open window as the registry sees it: a Wails window, or the sidecar's view of one
// the desktop shell owns.
type Window interface {
	// Close runs the window's own close request path (flush handshake included).
	Close()
	// Raise brings the window forward from hidden or minimised.
	Raise()
	SetTitle(title string)
	Bounds() WindowBounds
	Focused() bool
	// Hidden reports not visible or minimised.
	Hidden() bool
}

type windowEntry struct {
	win       Window
	detach    func()
	ephemeral bool
	order     int
	focusSeq  uint64
}

// WindowRegistry is mutex-guarded: creation runs on the menu-click and reopen goroutine,
// beforeFlush on the quit goroutine.
type WindowRegistry struct {
	mu       sync.Mutex
	entries  map[string]windowEntry
	focusN   uint64
	OnChange func()
}

func NewWindowRegistry() *WindowRegistry {
	return &WindowRegistry{entries: map[string]windowEntry{}}
}

// Add registers a newly opened window under key, replacing whatever was registered there before.
func (r *WindowRegistry) Add(key string, order int, win Window, detach func()) {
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

// AddEphemeral registers a window never restored on relaunch, outside Count and RemoveAndCount, so
// it never keeps the last real window open.
func (r *WindowRegistry) AddEphemeral(key string, win Window, detach func()) {
	r.mu.Lock()
	r.entries[key] = windowEntry{win: win, detach: detach, ephemeral: true}
	r.mu.Unlock()
	r.changed()
}

// Close asks key's window to close through its normal WindowClosing hooks; false for an unknown
// key.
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

// DetachAll runs every window's detach once (beforeFlush), so no bounds listener fires into a
// WindowsRepo whose *sql.DB is closed.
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

// Count returns the window count under the mutex RemoveAndCount uses, so concurrent closes cannot
// race the decision.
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

func (r *WindowRegistry) OthersReal(key string) int {
	r.mu.Lock()
	defer r.mu.Unlock()
	n := r.realLocked()
	if e, ok := r.entries[key]; ok && !e.ephemeral {
		n--
	}
	return n
}

// closeDecision: an ephemeral window closes and drops its row; a real one hides, keeping its row,
// only when no other real window remains.
func closeDecision(isEphemeral bool, otherRealWindows int) (hide, deleteRow bool) {
	if isEphemeral {
		return false, true
	}
	return otherRealWindows == 0, otherRealWindows > 0
}

// Focus raises key's window (AdeTaskService.FocusSession's cross-window Open); false for an unknown
// key.
func (r *WindowRegistry) Focus(key string) bool {
	r.mu.Lock()
	e, ok := r.entries[key]
	r.mu.Unlock()
	if !ok || e.win == nil {
		return false
	}
	slog.Info("window raise", "scope", "window", "key", key)
	e.win.Raise()
	return true
}

// Any returns one live window or nil; a dialog falls back to it when no key window resolves.
func (r *WindowRegistry) Any() Window {
	r.mu.Lock()
	defer r.mu.Unlock()
	for _, e := range r.entries {
		return e.win
	}
	return nil
}

// MainKey returns the non-ephemeral window with the lowest stored order, smallest key as tiebreak;
// false when none.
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

// Touch records that key's window just took focus; Geometry ranks it above older ones.
func (r *WindowRegistry) Touch(key string) {
	r.mu.Lock()
	defer r.mu.Unlock()
	if e, ok := r.entries[key]; ok {
		r.focusN++
		e.focusSeq = r.focusN
		r.entries[key] = e
	}
}

// Geometry snapshots every live window for the tab-drop hit-test; a Wails window hops to the main
// thread for its state, so read it outside r.mu.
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
		geoms = append(geoms, WindowGeom{
			Key: l.key, Order: l.e.order, Ephemeral: l.e.ephemeral, FocusSeq: l.e.focusSeq,
			Bounds: l.e.win.Bounds(), Hidden: l.e.win.Hidden(),
		})
	}
	return geoms
}

func (r *WindowRegistry) Has(key string) bool {
	r.mu.Lock()
	defer r.mu.Unlock()
	_, ok := r.entries[key]
	return ok
}

func (r *WindowRegistry) Focused(key string) bool {
	r.mu.Lock()
	e, ok := r.entries[key]
	r.mu.Unlock()
	return ok && e.win != nil && e.win.Focused()
}

// AnyFocused reports whether any window is key; never call it on the main thread (a Wails window
// hops to it); handles are probed outside r.mu.
func (r *WindowRegistry) AnyFocused() bool {
	r.mu.Lock()
	wins := make([]Window, 0, len(r.entries))
	for _, e := range r.entries {
		if e.win != nil {
			wins = append(wins, e.win)
		}
	}
	r.mu.Unlock()
	for _, w := range wins {
		if w.Focused() {
			return true
		}
	}
	return false
}

func (r *WindowRegistry) Keys() []string {
	r.mu.Lock()
	defer r.mu.Unlock()
	keys := make([]string, 0, len(r.entries))
	for k := range r.entries {
		keys = append(keys, k)
	}
	return keys
}

// RemoveAndCount unregisters key (no-op if unknown) and returns the remaining count atomically, so
// only the close that empties the registry keeps its row.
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

// RowDecision unregisters key and reports whether its windows row should be deleted; false for an
// unknown key.
func (r *WindowRegistry) RowDecision(key string) bool {
	eph, remaining, found := r.removeAndCount(key)
	if !found {
		return false
	}
	_, del := closeDecision(eph, remaining)
	return del
}
