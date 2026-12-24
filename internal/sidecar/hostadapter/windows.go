package hostadapter

import (
	"context"
	"errors"
	"log/slog"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/appstorage"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

// Windows opens windows on the shell and applies what it reports about them: the registry, bounds
// rows, the close handshake and the row decision, as openwindow.go does for Wails windows.
type Windows struct {
	host      Caller
	lifecycle shell.Lifecycle
	startedAt time.Time
	shortcut  func(accelerator string)

	mu    sync.Mutex
	views map[string]*view
}

// WindowsDeps is what Windows needs from the app.
type WindowsDeps struct {
	Host      Caller
	Lifecycle shell.Lifecycle
	StartedAt time.Time
	Shortcut  func(accelerator string)
}

func NewWindows(d WindowsDeps) *Windows {
	return &Windows{
		host: d.Host, lifecycle: d.Lifecycle, startedAt: d.StartedAt, shortcut: d.Shortcut,
		views: map[string]*view{},
	}
}

// view is one shell window as last reported, so no registry read waits on the shell.
type view struct {
	windows   *Windows
	key       string
	ephemeral bool
	gate      *shell.CloseGate
	// moved persists the bounds, debounced; nil for a popup.
	moved  func()
	cancel func()

	mu      sync.Mutex
	bounds  appstorage.WindowBounds
	focused bool
	hidden  bool
	// closers are the close requests waiting on the running flush; nil when none runs.
	closers []func(hostcall.CloseAction)
}

var _ shell.Window = (*view)(nil)

func (v *view) Close() {
	v.windows.windowCall(hostcall.WindowClose, hostcall.WindowKeyArgs{Key: v.key}, v.key)
}

func (v *view) Raise() {
	v.windows.windowCall(hostcall.WindowRaise, hostcall.WindowKeyArgs{Key: v.key}, v.key)
}

func (v *view) SetTitle(title string) {
	v.windows.windowCall(hostcall.WindowSetTitle, hostcall.WindowTitleArgs{Key: v.key, Title: title}, v.key)
}

func (v *view) Bounds() appstorage.WindowBounds {
	v.mu.Lock()
	defer v.mu.Unlock()
	return v.bounds
}

func (v *view) Focused() bool {
	v.mu.Lock()
	defer v.mu.Unlock()
	return v.focused
}

func (v *view) Hidden() bool {
	v.mu.Lock()
	defer v.mu.Unlock()
	return v.hidden
}

func (v *view) set(apply func()) {
	v.mu.Lock()
	defer v.mu.Unlock()
	apply()
}

func (w *Windows) windowCall(method string, args any, key string) {
	var out hostcall.WindowResult
	err := call(w.host, method, args, &out)
	switch {
	case err != nil:
		slog.Warn("window call failed", "scope", "window", "method", method, "key", key, "err", err)
	case !out.Found:
		slog.Warn("shell has no such window", "scope", "window", "method", method, "key", key)
	}
}

// Open registers rec's window, then asks the shell for it. Nil bounds let the shell place it.
func (w *Windows) Open(kind hostcall.WindowKind, rec shell.WindowRecord) {
	popup := kind == hostcall.WindowPopup
	ephemeral := popup || w.lifecycle.IsEphemeral(rec.Key)
	v := &view{windows: w, key: rec.Key, ephemeral: ephemeral, gate: w.lifecycle.CloseFlush.Gate(rec.Key), cancel: func() {}}
	if rec.Bounds != nil {
		v.bounds = *rec.Bounds
	}
	if !popup {
		v.moved, v.cancel = shell.PersistBounds(w.lifecycle.Repo, rec.Key, v.Bounds)
	}

	w.mu.Lock()
	w.views[rec.Key] = v
	w.mu.Unlock()
	if ephemeral {
		w.lifecycle.Windows.AddEphemeral(rec.Key, v, v.cancel)
	} else {
		w.lifecycle.Windows.Add(rec.Key, rec.Order, v, v.cancel)
	}

	err := call(w.host, hostcall.WindowOpen, hostcall.WindowOpenArgs{Kind: kind, Record: rec}, nil)
	switch {
	case errors.Is(err, context.DeadlineExceeded):
		// A slow first window still shows: dropping it would leave a window nobody owns.
		slog.Warn("shell slow to open window", "scope", "window", "key", rec.Key)
	case err != nil:
		slog.Error("open window", "scope", "window", "key", rec.Key, "err", err)
		w.drop(rec.Key)
		w.lifecycle.Windows.RemoveAndCount(rec.Key)
	}
}

func (w *Windows) view(key string) *view {
	w.mu.Lock()
	defer w.mu.Unlock()
	return w.views[key]
}

func (w *Windows) drop(key string) {
	w.mu.Lock()
	defer w.mu.Unlock()
	delete(w.views, key)
}

// Report applies one window report; call it in arrival order. answer replies to a closing report
// and may be called later.
func (w *Windows) Report(state hostcall.WindowState, answer func(value any)) {
	if state.Event == hostcall.WindowShortcut {
		w.shortcut(state.Accelerator)
		return
	}
	v := w.view(state.Key)
	if state.Event == hostcall.WindowClosing {
		w.closing(state.Key, v, answer)
		return
	}
	if v == nil {
		slog.Debug("report for an unknown window", "scope", "window", "key", state.Key, "event", state.Event)
		return
	}
	switch state.Event {
	case hostcall.WindowOpened:
		v.set(func() {
			if state.Bounds != nil {
				v.bounds = *state.Bounds
			}
		})
		slog.Info("did-finish-load", "scope", "startup", "uptimeMs", time.Since(w.startedAt).Milliseconds())
	case hostcall.WindowMoved:
		if state.Bounds == nil {
			return
		}
		v.set(func() { v.bounds = *state.Bounds })
		if v.moved != nil {
			v.moved()
		}
	case hostcall.WindowFocused:
		v.set(func() { v.focused, v.hidden = true, false })
		w.lifecycle.Windows.Touch(v.key)
	case hostcall.WindowBlurred:
		v.set(func() { v.focused = false })
	case hostcall.WindowHidden:
		v.set(func() { v.hidden, v.focused = true, false })
	case hostcall.WindowShown:
		v.set(func() { v.hidden = false })
	case hostcall.WindowClosed:
		v.cancel()
		w.drop(v.key)
		w.lifecycle.Closing(v.key)
	default:
		slog.Warn("unknown window report", "scope", "window", "event", state.Event)
	}
}

// closing runs the flush handshake off the report loop: the page's ack is a call the same
// connection carries.
func (w *Windows) closing(key string, v *view, answer func(value any)) {
	reply := func(a hostcall.CloseAction) { answer(hostcall.CloseAnswer{Action: a}) }
	if v == nil {
		// A window this backend never opened still keeps its edits: the shell reports the count
		// first.
		if w.lifecycle.CloseFlush.HoldClose(key, w.lifecycle.Quitter.Quitting()) {
			reply(hostcall.CloseHeld)
		} else {
			reply(hostcall.CloseClose)
		}
		return
	}
	// A second request from the shell is the user again, not the close the flush ends in: it gets
	// the flush's outcome.
	if v.awaitFlush(reply) {
		return
	}
	held, flush := v.gate.Request(w.lifecycle.Quitter.Quitting(),
		func() bool { return w.lifecycle.HideOnClose(v.key, v.ephemeral) })
	switch {
	case held:
		reply(hostcall.CloseHeld)
	case flush == nil:
		reply(hostcall.CloseClose)
	default:
		v.set(func() { v.closers = []func(hostcall.CloseAction){reply} })
		go func() {
			action := hostcall.CloseClose
			if flush() {
				v.gate.Rearm()
				action = hostcall.CloseHide
			}
			var closers []func(hostcall.CloseAction)
			v.set(func() { closers, v.closers = v.closers, nil })
			for _, closer := range closers {
				closer(action)
			}
		}()
	}
}

// awaitFlush queues reply behind a running flush; false when none runs.
func (v *view) awaitFlush(reply func(hostcall.CloseAction)) bool {
	v.mu.Lock()
	defer v.mu.Unlock()
	if v.closers == nil {
		return false
	}
	v.closers = append(v.closers, reply)
	return true
}
