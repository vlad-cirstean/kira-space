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

// CloseFlushCoordinator routes a window's "flush before close" ack (LifecycleService.WindowFlushed)
// to the waiting WindowClosing hook.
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

// Ack fires the waiter registered for key; no waiter (timed out or never waited) is a silent no-op.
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
// tab-state save: it holds the close, asks the window to flush, and closes on the ack or
// closeFlushTimeout. (*WebviewWindow).Close() itself emits WindowClosing, so an always-cancel hook
// that calls Close() loops forever; `flushing` makes it one-shot.
//
// Closing the last window calls Hide(), not Close(): Wails v3.1.0 does not guarantee the WKWebView
// helper
// processes exit after Close(), and with GetAll() empty the next Dock reopen (main.go's
// reopenWindow)
// minted a second window and leaked a process per cycle. Hide() never emits WindowClosing, and
// AttachReopen mints a window only when GetAll() is empty. A non-last window still calls Close().
//
// Known limitation: when quitting closes windows one by one (macOS termination), this hook holds
// each
// up to closeFlushTimeout on an ack the renderer may be past sending; the timeout bounds it, the
// AppKit
// sequencing is unobservable here (**[needs a Mac]**). Quitting always calls Close().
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
				// before this store, so no second real close slips past the CompareAndSwap.
				flushing.Store(false)
				return
			}
			// Safe on every path into a close, quit handshake included. **[needs a Mac]**: whether
			// macOS reaps the process shows only in Activity Monitor on a packaged build.
			win.SetURL("about:blank")
			win.Close()
		}()
	})
}
