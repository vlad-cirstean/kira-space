package shell

import (
	"sync"
	"sync/atomic"
	"time"

	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/wailsapp/wails/v3/pkg/application"
	wailsevents "github.com/wailsapp/wails/v3/pkg/events"
)

// closeFlushTimeout mirrors the quit handshake's own cap (main.go's 2*time.Second) — one
// window's close-flush wait, not open-ended.
const closeFlushTimeout = 2 * time.Second

// CloseFlushCoordinator routes one window's "flush before close" ack
// (LifecycleService.WindowFlushed) back to whichever WindowClosing hook is waiting for it.
// Unlike the quit handshake (the Quitter, which waits for every window at once), at most one
// waiter exists per key at a time — a window can only be in the middle of closing once, since
// AttachCloseFlush's own `flushing` guard makes the hook one-shot per window. sig is the
// Signaller AttachCloseFlush signals the renderer through — the coordinator's own
// job is routing the ack back, so it is the natural owner of the one Signaller it needs to ask
// for one in the first place.
type CloseFlushCoordinator struct {
	sig     Signaller
	mu      sync.Mutex
	waiting map[string]chan struct{}
}

func NewCloseFlushCoordinator(sig Signaller) *CloseFlushCoordinator {
	return &CloseFlushCoordinator{sig: sig, waiting: map[string]chan struct{}{}}
}

// wait registers key as awaiting an ack and returns the channel that closes when one arrives.
// done must be called exactly once, whether the wait ended in an ack or a timeout, so a late or
// duplicate Ack(key) call after that point is a no-op rather than a close on a channel nothing
// still owns.
func (c *CloseFlushCoordinator) wait(key string) (ack <-chan struct{}, done func()) {
	ch := make(chan struct{})
	c.mu.Lock()
	c.waiting[key] = ch
	c.mu.Unlock()
	return ch, func() {
		c.mu.Lock()
		defer c.mu.Unlock()
		if c.waiting[key] == ch {
			delete(c.waiting, key)
		}
	}
}

// Ack fires the currently registered waiter for key, if any. A key with no registered waiter —
// already timed out, or an ack that never had a matching wait — is a silent no-op, the same "a
// late ack is not a panic" property Quitter's own Flushed has (quit.go:67-69).
func (c *CloseFlushCoordinator) Ack(key string) {
	c.mu.Lock()
	ch, ok := c.waiting[key]
	if ok {
		delete(c.waiting, key)
	}
	c.mu.Unlock()
	if ok {
		close(ch)
	}
}

// AttachCloseFlush registers the WindowClosing hook that flushes a closing window's pending tab-state save. It holds the
// close, asks this one window to flush, and lets it close once that ack arrives or closeFlushTimeout elapses, whichever
// first.
//
// (*WebviewWindow).Close() is itself w.emit(events.Common.WindowClosing) (webview_window.go:1287-1294), so a hook that
// unconditionally cancels and then calls Close() loops forever. `flushing` makes the hook one-shot: the first pass (the
// user's close, or the Dock/menu Close Window action) cancels and starts the flush wait; the second pass, this goroutine's
// own win.Close()/win.Hide() once the wait ends, sees flushing already true, does not cancel again, and (for Close) lets
// Wails' internal listener destroy the window.
//
// A webview process outlives its window, and duplicates on reopen. Checked against the Wails v3 source (v3.1.0):
//   - webview_window.go's default WindowClosing listener (registered in NewWindow for every window) is the whole native
//     teardown: markAsDestroyed, impl.close, Window.Remove. On macOS, impl.close sets unconditionallyClose, then calls
//     `[NSWindow close]` (webview_window_darwin.go's macosWebviewWindow.close). macosWebviewWindow.destroy() exists but
//     nothing calls it, and *WebviewWindow has no exported Destroy. So closing a window never guarantees its WKWebView's
//     WebContent/GPU/Networking XPC helpers exit: a known limitation of this Wails version that Go code cannot fix (not
//     re-observed on a Mac for v3.1.0). It holds for a real Close() below; the fix changes how often Close() happens.
//   - The duplicates were this app's bug: closing the last window called Close() (a real destroy, orphaning that process),
//     which empties app.Window.GetAll(), so the next Dock-click/menu reopen (main.go's reopenWindow, gated on
//     GetAll()==0) minted a second window and webview. Every close/reopen cycle on a single-window app leaked one more
//     WebContent process.
//   - Fix: closing the last window calls Hide() instead of Close(). Hide() never emits WindowClosing, so the native window
//     and its webview process stay alive, and Wails' default reopen handler (events_common_darwin.go's setupCommonEvents,
//     registered for every app) shows a hidden window on the next Dock-click:
//     "for _, window := range app.Window.GetAll() { if !window.IsVisible() { window.Show() } }". That reuses the same window,
//     webview and process. main.go's AttachReopen mints a new window only when GetAll() is empty (first launch, or relaunch
//     after Cmd+Q). A window that is not the last still calls Close(): main.go's WindowClosing listener deletes that
//     window's row unless it keeps the app alive, and closing one of several windows is a deliberate "done with this
//     workbench", not backgrounding the app.
//
// Known limitation: if the whole app is quitting at the same moment (Quitter's broadcast flush) and quitting closes windows
// individually as part of macOS termination, this hook holds each of them up to closeFlushTimeout waiting on an ack the
// renderer may already be past sending. The timeout bounds it (an added delay, not a hang), but the actual interaction is
// AppKit termination sequencing this sandbox cannot observe (**[needs a Mac]**). Quitting always calls Close() on every
// window regardless of count (quitter.RequestQuit/App.cleanup); Hide is reached only from a plain window-close.
func AttachCloseFlush(
	win *application.WebviewWindow,
	key string,
	coordinator *CloseFlushCoordinator,
	isLastWindow func() bool,
) {
	var flushing atomic.Bool
	win.RegisterHook(wailsevents.Common.WindowClosing, func(event *application.WindowEvent) {
		if !flushing.CompareAndSwap(false, true) {
			return
		}
		event.Cancel()
		// Decided now, before the flush wait — RemoveAndCount only runs once this hook lets a
		// real Close() through (main.go's own WindowClosing listener, the second pass below), so
		// this window is still counted here regardless of which way the decision goes.
		last := isLastWindow()
		ack, done := coordinator.wait(key)
		coordinator.sig.SignalTo(key, appevent.ChannelWindowFlushBeforeClose)
		go func() {
			select {
			case <-ack:
			case <-time.After(closeFlushTimeout):
			}
			done()
			if last {
				// Reused, not destroyed — see this function's own doc comment.
				// Deliberately does NOT navigate to about:blank first (unlike the Close
				// path below): the whole point of keeping this window alive is instant resume —
				// every open tab, the query text mid-edit, scroll position — on the next
				// Dock-click, which a page unload would throw away for no benefit (nothing here
				// is being reclaimed; the process stays up either way).
				win.Hide()
				// Reset flushing so a later Dock-reshow -> close cycle on this same window
				// re-enters this hook instead of finding it stuck true forever. Safe exactly
				// because Hide() never emits WindowClosing (this function's own doc comment,
				// above) — nothing can re-enter this closure between win.Hide() and this store, so
				// there is no window for a second, real close to slip past the CompareAndSwap
				// while this one is still mid-flight.
				flushing.Store(false)
				return
			}
			// Drop this window's page before the native close — this app's own
			// mitigation for the leak described above, on the one path (not the last window)
			// where the process is being permanently orphaned and there is nothing
			// stronger available. By here the flush ack has arrived or timed out, so nothing in
			// the page still has work to do; navigating away tears down the Vue tree, every
			// SlickGrid and CodeMirror instance, the data-plane stream reader and every timer, so
			// the process is left holding an empty document rather than the whole app heap. Safe
			// on every platform and on every path into a close, including the quit handshake.
			// **[needs a Mac]** whether macOS then reaps the process itself, and how quickly —
			// that is observable only in Activity Monitor against a packaged build.
			win.SetURL("about:blank")
			win.Close()
		}()
	})
}
