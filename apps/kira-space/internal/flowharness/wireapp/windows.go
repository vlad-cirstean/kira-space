package wireapp

import (
	"database/sql"
	"encoding/json"
	"maps"
	"slices"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/appstorage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/hostcall"
	wirestorage "github.com/kirathecat/kira-studio/internal/appstorage"
	wire "github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
	"github.com/kirathecat/kira-studio/internal/sqlb"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// barrierKey names no window: the backend answers a closing report for it at once, after every
// report sent before.
const barrierKey = "kira-flow-barrier"

// shortcutTimeout bounds how long a press may take to show its window.
const shortcutTimeout = 15 * time.Second

var defaultBounds = appstorage.WindowBounds{Width: 1200, Height: 800}

type window struct {
	kind            hostcall.WindowKind
	bounds          appstorage.WindowBounds
	focused, hidden bool
}

// WindowLog is what the backend asked of the shell, in order. Records stay across restarts.
type WindowLog struct {
	Opened       []appstorage.WindowRecord // normal windows
	OpenedTorn   []appstorage.WindowRecord
	OpenedProof  []appstorage.WindowRecord
	OpenedPopups []string
	OpenedKeyed  []string
	Closed       []string
	Focused      []string // raises
	Titles       map[string]string
}

// WindowManager is the shell's windows: what the backend opened, closed, raised and titled, and
// the reports a user's actions send back. Methods that report return once the backend applied it.
//
// The WindowLog fields are safe to read directly once the call that causes them has returned. To
// wait for something the backend does on its own, poll Log.
type WindowManager struct {
	app *App

	mu   sync.Mutex
	live map[string]*window
	// shown counts the windows opened and raised.
	shown int
	// first is the key of the first window this start opened.
	first string
	WindowLog
}

// Log is a copy of the records, safe at any time.
func (w *WindowManager) Log() WindowLog {
	w.mu.Lock()
	defer w.mu.Unlock()
	return WindowLog{
		Opened: slices.Clone(w.Opened), OpenedTorn: slices.Clone(w.OpenedTorn),
		OpenedProof: slices.Clone(w.OpenedProof), OpenedPopups: slices.Clone(w.OpenedPopups),
		OpenedKeyed: slices.Clone(w.OpenedKeyed), Closed: slices.Clone(w.Closed),
		Focused: slices.Clone(w.Focused), Titles: maps.Clone(w.Titles),
	}
}

func newWindowManager(a *App) *WindowManager {
	return &WindowManager{app: a, live: map[string]*window{}, WindowLog: WindowLog{Titles: map[string]string{}}}
}

// Keys is the windows the shell has, sorted.
func (w *WindowManager) Keys() []string {
	w.mu.Lock()
	defer w.mu.Unlock()
	return slices.Sorted(maps.Keys(w.live))
}

// Live reports whether the shell has key's window.
func (w *WindowManager) Live(key string) bool {
	w.mu.Lock()
	defer w.mu.Unlock()
	return w.live[key] != nil
}

func (w *WindowManager) reset() {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.live, w.first = map[string]*window{}, ""
}

// dropPopups closes what the shell closes when its backend died.
func (w *WindowManager) dropPopups() {
	w.mu.Lock()
	defer w.mu.Unlock()
	maps.DeleteFunc(w.live, func(_ string, v *window) bool { return v.kind == hostcall.WindowPopup })
}

// focusLocked moves the focus to key and returns the reports that say so.
func (w *WindowManager) focusLocked(key string) []hostcall.WindowState {
	var out []hostcall.WindowState
	for k, v := range w.live {
		if k != key && v.focused {
			v.focused = false
			out = append(out, hostcall.WindowState{Event: hostcall.WindowBlurred, Key: k})
		}
	}
	if v := w.live[key]; v != nil {
		v.focused, v.hidden = true, false
	}
	return append(out, hostcall.WindowState{Event: hostcall.WindowFocused, Key: key})
}

// raise records a raise of key and focuses its window; it returns the reports that say so.
func (w *WindowManager) raise(key string) (states []hostcall.WindowState, found bool) {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.Focused = append(w.Focused, key)
	w.shown++
	if w.live[key] == nil {
		return nil, false
	}
	return w.focusLocked(key), true
}

// open answers window.open and returns the reports the shell sends back. A window it already has
// is only reported again, as after a backend restart.
func (w *WindowManager) open(args hostcall.WindowOpenArgs) []hostcall.WindowState {
	key := args.Record.Key
	w.mu.Lock()
	defer w.mu.Unlock()
	w.shown++
	v := w.live[key]
	fresh := v == nil
	if w.first == "" {
		w.first = key
	}
	if fresh {
		v = &window{kind: args.Kind, bounds: defaultBounds}
		if args.Record.Bounds != nil {
			v.bounds = *args.Record.Bounds
		}
		w.live[key] = v
		switch {
		case args.Kind == hostcall.WindowPopup:
			w.OpenedPopups = append(w.OpenedPopups, key)
		case args.Kind == hostcall.WindowKeyed:
			w.OpenedKeyed = append(w.OpenedKeyed, key)
		case args.Kind == hostcall.WindowTorn:
			w.OpenedTorn = append(w.OpenedTorn, args.Record)
		case args.Kind == hostcall.WindowProof:
			w.OpenedProof = append(w.OpenedProof, args.Record)
		default:
			w.Opened = append(w.Opened, args.Record)
		}
	}
	bounds := v.bounds
	states := []hostcall.WindowState{{Event: hostcall.WindowOpened, Key: key, Bounds: &bounds}}
	switch {
	case fresh || v.focused:
		states = append(states, w.focusLocked(key)...)
	case v.hidden:
		states = append(states, hostcall.WindowState{Event: hostcall.WindowHidden, Key: key})
	}
	return states
}

// toWire is s as the protocol client takes it.
func toWire(s hostcall.WindowState) wire.WindowState {
	return wire.WindowState{
		Event: wire.WindowEvent(s.Event), Key: s.Key,
		Bounds: (*wirestorage.WindowBounds)(s.Bounds), Accelerator: s.Accelerator,
	}
}

// report sends states and waits until the backend applied them.
func (w *WindowManager) report(t testing.TB, states ...hostcall.WindowState) {
	t.Helper()
	p := w.app.current()
	if p == nil {
		t.Fatal(ErrNoBackend)
	}
	for _, s := range states {
		p.conn.Window(toWire(s))
	}
	w.app.barrier(p)
}

func (a *App) barrier(p *process) {
	_, answer := p.conn.Window(toWire(hostcall.WindowState{Event: hostcall.WindowClosing, Key: barrierKey}))
	select {
	case <-answer:
	case <-p.conn.Done():
	case <-time.After(callTimeout):
		a.stuck(p, "a window report was not handled")
	}
}

// Focus reports key focused, and the window that had the focus blurred.
func (w *WindowManager) Focus(t testing.TB, key string) {
	t.Helper()
	w.mu.Lock()
	states := w.focusLocked(key)
	w.mu.Unlock()
	w.report(t, states...)
}

// Blur reports key lost the focus, as when another application takes it.
func (w *WindowManager) Blur(t testing.TB, key string) {
	t.Helper()
	w.mu.Lock()
	if v := w.live[key]; v != nil {
		v.focused = false
	}
	w.mu.Unlock()
	w.report(t, hostcall.WindowState{Event: hostcall.WindowBlurred, Key: key})
}

// Move reports new bounds for key.
func (w *WindowManager) Move(t testing.TB, key string, bounds appstorage.WindowBounds) {
	t.Helper()
	w.mu.Lock()
	if v := w.live[key]; v != nil {
		v.bounds = bounds
	}
	w.mu.Unlock()
	w.report(t, hostcall.WindowState{Event: hostcall.WindowMoved, Key: key, Bounds: &bounds})
}

// Show and Hide report key shown or hidden.
func (w *WindowManager) Show(t testing.TB, key string) { t.Helper(); w.setHidden(t, key, false) }

func (w *WindowManager) Hide(t testing.TB, key string) { t.Helper(); w.setHidden(t, key, true) }

func (w *WindowManager) setHidden(t testing.TB, key string, hidden bool) {
	t.Helper()
	event := hostcall.WindowShown
	if hidden {
		event = hostcall.WindowHidden
	}
	w.mu.Lock()
	if v := w.live[key]; v != nil {
		v.hidden = hidden
		v.focused = v.focused && !hidden
	}
	w.mu.Unlock()
	w.report(t, hostcall.WindowState{Event: event, Key: key})
}

// Close is the user closing key's window: the close handshake, applied. It returns what the
// backend answered.
func (w *WindowManager) Close(t testing.TB, key string) hostcall.CloseAction {
	t.Helper()
	p := w.app.current()
	if p == nil {
		t.Fatal(ErrNoBackend)
	}
	action, ok := w.app.closeWindow(p, key)
	if !ok {
		t.Fatalf("close %s: no answer", key)
	}
	w.app.barrier(p)
	return action
}

// Vanish reports key's window closed without the close handshake, and leaves its stored row to the
// backend. It is the only way to have no window: the last window answers a close by hiding.
func (w *WindowManager) Vanish(t testing.TB, key string) {
	t.Helper()
	w.mu.Lock()
	delete(w.live, key)
	w.mu.Unlock()
	w.report(t, hostcall.WindowState{Event: hostcall.WindowClosed, Key: key})
}

// FirstWindow is the key of the window the backend opened at its start.
func (a *App) FirstWindow() string {
	a.WindowMgr.mu.Lock()
	defer a.WindowMgr.mu.Unlock()
	return a.WindowMgr.first
}

// OpenWindow opens a further window as the menu does and returns its key.
func (a *App) OpenWindow(t testing.TB) string {
	t.Helper()
	before := a.WindowMgr.Keys()
	if err := a.W.WindowsSvc.OpenNew(); err != nil {
		t.Fatalf("open window: %v", err)
	}
	var key string
	testx.WaitUntil(a.t, shortcutTimeout, func() bool {
		for _, k := range a.WindowMgr.Keys() {
			if !slices.Contains(before, k) {
				key = k
			}
		}
		return key != ""
	})
	a.barrier(a.current())
	return key
}

// SeedWindows restarts the app with exactly keys as its stored windows, in this order, and returns
// once the backend opened them all. Rows of other windows, and their tabs, are gone.
func (a *App) SeedWindows(keys ...string) {
	a.t.Helper()
	a.RestartAfter(func(db *sql.DB) {
		repo := &wirestorage.WindowRepo{DB: db, Dialect: sqlb.Dialect{}}
		rows, err := repo.List()
		if err != nil {
			a.t.Fatal(err)
		}
		for _, r := range rows {
			if err := repo.Delete(r.Key); err != nil {
				a.t.Fatal(err)
			}
		}
		for i, key := range keys {
			if err := repo.Create(wirestorage.WindowRecord{Key: key, Order: i}); err != nil {
				a.t.Fatal(err)
			}
		}
	})
	testx.WaitUntil(a.t, bootTimeout, func() bool {
		return !slices.ContainsFunc(keys, func(k string) bool { return !a.WindowMgr.Live(k) })
	})
	a.barrier(a.current())
}

// closeWindow sends the closing report and does what the answer says.
func (a *App) closeWindow(p *process, key string) (hostcall.CloseAction, bool) {
	_, answer := p.conn.Window(toWire(hostcall.WindowState{Event: hostcall.WindowClosing, Key: key}))
	var raw json.RawMessage
	var ok bool
	select {
	case raw, ok = <-answer:
	case <-time.After(callTimeout):
		a.stuck(p, "closing "+key+" was not answered")
	}
	var got hostcall.CloseAnswer
	if !ok || json.Unmarshal(raw, &got) != nil {
		return "", false
	}
	w := a.WindowMgr
	w.mu.Lock()
	var then hostcall.WindowEvent
	switch got.Action {
	case hostcall.CloseClose:
		delete(w.live, key)
		then = hostcall.WindowClosed
	case hostcall.CloseHide:
		if v := w.live[key]; v != nil {
			v.hidden, v.focused = true, false
		}
		then = hostcall.WindowHidden
	}
	w.mu.Unlock()
	if then != "" {
		p.conn.Window(toWire(hostcall.WindowState{Event: then, Key: key}))
	}
	return got.Action, true
}

// Os sends an OS event (notification click, files opened, wake, reopen) and waits until the
// backend handled it.
func (a *App) Os(t testing.TB, e hostcall.OsEvent) {
	t.Helper()
	p := a.current()
	if p == nil {
		t.Fatal(ErrNoBackend)
	}
	osEvent := wire.OsEvent{Event: wire.OsEventKind(e.Event), ID: e.ID, Paths: e.Paths}
	if err := p.conn.Os(osEvent); err != nil {
		t.Fatal(err)
	}
	a.barrier(p)
}

// Focus is the window raises the backend made and the focus state they and the test's reports
// left.
type Focus struct{ w *WindowManager }

func (f *Focus) Keys() []string {
	f.w.mu.Lock()
	defer f.w.mu.Unlock()
	return slices.Clone(f.w.Focused)
}

func (f *Focus) Focused(key string) bool {
	f.w.mu.Lock()
	defer f.w.mu.Unlock()
	v := f.w.live[key]
	return v != nil && v.focused
}

func (f *Focus) Focus(key string) bool {
	f.w.app.t.Helper()
	f.w.Focus(f.w.app.t, key)
	return true
}

// Blur takes the focus from every window.
func (f *Focus) Blur() {
	f.w.app.t.Helper()
	for _, key := range f.w.Keys() {
		if f.Focused(key) {
			f.w.Blur(f.w.app.t, key)
		}
	}
}

// Notifications records what the backend showed and cleared.
type Notifications struct {
	mu      sync.Mutex
	shown   []hostcall.Notification
	cleared []string
}

func (n *Notifications) Shown() []hostcall.Notification {
	n.mu.Lock()
	defer n.mu.Unlock()
	return slices.Clone(n.shown)
}

func (n *Notifications) Cleared() []string {
	n.mu.Lock()
	defer n.mu.Unlock()
	return slices.Clone(n.cleared)
}

func (n *Notifications) show(v hostcall.Notification) {
	n.mu.Lock()
	defer n.mu.Unlock()
	n.shown = append(n.shown, v)
}

func (n *Notifications) clear(id string) {
	n.mu.Lock()
	defer n.mu.Unlock()
	n.cleared = append(n.cleared, id)
}

func (w *WindowManager) shownCount() int {
	w.mu.Lock()
	defer w.mu.Unlock()
	return w.shown
}

// fireShortcut is what the shell does when a registered global shortcut is pressed. The backend
// acts on a press on its own, so this waits for the window it opens or raises: the only shortcut
// is the capture one.
func (a *App) fireShortcut(accelerator string) func() {
	return func() {
		p := a.current()
		if p == nil {
			return
		}
		before := a.WindowMgr.shownCount()
		p.conn.Window(toWire(hostcall.WindowState{Event: hostcall.WindowShortcut, Accelerator: accelerator}))
		testx.WaitUntil(a.t, shortcutTimeout, func() bool { return a.WindowMgr.shownCount() > before })
	}
}
