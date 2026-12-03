package shell

import (
	"sync"
	"sync/atomic"
	"time"

	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/wailsapp/wails/v3/pkg/application"
	wailsevents "github.com/wailsapp/wails/v3/pkg/events"
)

// closeFlushTimeout is one window's close-flush wait, matching the quit handshake's 2s cap.
const closeFlushTimeout = 2 * time.Second

// CloseFlushCoordinator routes one window's "flush before close" ack
// (LifecycleService.WindowFlushed) back to whichever WindowClosing hook is waiting for it.
type CloseFlushCoordinator struct {
	sig     Signaller
	mu      sync.Mutex
	waiting map[string]chan struct{}
}

func NewCloseFlushCoordinator(sig Signaller) *CloseFlushCoordinator {
	return &CloseFlushCoordinator{sig: sig, waiting: map[string]chan struct{}{}}
}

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

// Ack fires the waiter registered for key, if any; a key with no waiter (timed out, or never waited
// on) is a silent no-op.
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

// AttachCloseFlush registers the WindowClosing hook that flushes a closing window's pending
// tab-state save: it holds the
// close, asks the window to flush, and lets it close on the ack or after closeFlushTimeout.
// (*WebviewWindow).Close() itself emits WindowClosing, so a hook that always cancels then calls
// Close() loops forever.
// `flushing` makes the hook one-shot: the first pass (user close, Dock or menu Close Window)
// cancels and starts the wait;
// the second pass (this goroutine's own win.Close() or Hide()) sees flushing true and lets Wails'
// listener destroy the window.
//
// Closing the last window calls Hide(), not Close(). A real Close() destroys the native window,
// but Wails v3.1.0 does not
// guarantee its WKWebView helper processes (WebContent, GPU, Networking) exit; with GetAll() empty
// the next Dock reopen
// (main.go's reopenWindow) minted a second window and leaked one process per cycle. Hide() never
// emits WindowClosing, the
// process stays, and Wails' default reopen handler shows the hidden window again; AttachReopen
// mints one only when GetAll()
// is empty. A window that is not the last still calls Close(): closing one of several is a
// deliberate "done with this
// workbench".
//
// Known limitation: if quitting closes windows one by one (macOS termination), this hook holds
// each up to closeFlushTimeout
// waiting on an ack the renderer may be past sending. The timeout bounds it; the AppKit sequencing
// cannot be observed here
// (**[needs a Mac]**). Quitting always calls Close() on every window.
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
				win.Hide()
				// Safe because Hide() never emits WindowClosing: nothing re-enters this closure
				// between win.Hide() and this store, so no second real close can slip past the
				// CompareAndSwap.
				flushing.Store(false)
				return
			}
			// Safe on every path into a close, including the quit handshake. **[needs a Mac]**:
			// whether macOS then reaps the process, and how fast, shows only in Activity Monitor on
			// a packaged build.
			win.SetURL("about:blank")
			win.Close()
		}()
	})
}
