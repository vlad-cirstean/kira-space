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
	// unsaved is each page's count of files with unsaved edits; released keys close without asking.
	unsaved  map[string]int
	released map[string]bool
}

func NewCloseFlushCoordinator(sig Signaller) *CloseFlushCoordinator {
	return &CloseFlushCoordinator{
		sig: sig, waiting: map[string]chan struct{}{}, unsaved: map[string]int{}, released: map[string]bool{},
	}
}

// SetUnsaved records how many files key's page holds unsaved; 0 clears it.
func (c *CloseFlushCoordinator) SetUnsaved(key string, n int) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if n <= 0 {
		delete(c.unsaved, key)
		return
	}
	c.unsaved[key] = n
}

// Unsaved sums the unsaved files over every window.
func (c *CloseFlushCoordinator) Unsaved() int {
	c.mu.Lock()
	defer c.mu.Unlock()
	total := 0
	for _, n := range c.unsaved {
		total += n
	}
	return total
}

// Release lets key's next close through without asking, for a close the user already confirmed or
// a programmatic one.
func (c *CloseFlushCoordinator) Release(key string) {
	c.mu.Lock()
	c.released[key] = true
	c.mu.Unlock()
}

// Drop forgets key's count and release when its window closes.
func (c *CloseFlushCoordinator) Drop(key string) {
	c.mu.Lock()
	delete(c.unsaved, key)
	delete(c.released, key)
	c.mu.Unlock()
}

func (c *CloseFlushCoordinator) held(key string) bool {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.unsaved[key] > 0 && !c.released[key]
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

// HoldClose reports whether key must stay open for its unsaved files, signalling its page to ask
// about them when it does.
func (c *CloseFlushCoordinator) HoldClose(key string, quitting bool) bool {
	if quitting || !c.held(key) {
		return false
	}
	c.sig.SignalTo(key, appevent.ChannelWindowCloseHeld)
	return true
}

// CloseGate decides one window's close requests. A close that flushed is one-shot: the close it
// makes itself passes.
type CloseGate struct {
	c        *CloseFlushCoordinator
	key      string
	flushing atomic.Bool
}

func (c *CloseFlushCoordinator) Gate(key string) *CloseGate { return &CloseGate{c: c, key: key} }

// Request handles one close request. held: the window stays, and the page was signalled to ask
// about its unsaved files. Otherwise a nil flush lets the close through; a non-nil flush means the
// close waits for it, off the event thread: it returns once the page flushed (or closeFlushTimeout)
// and reports whether to hide the window instead of closing it (isLastWindow, read now).
func (g *CloseGate) Request(quitting bool, isLastWindow func() bool) (held bool, flush func() (hide bool)) {
	if g.c.HoldClose(g.key, quitting) {
		return true, nil
	}
	if !g.flushing.CompareAndSwap(false, true) {
		return false, nil
	}
	last := isLastWindow()
	ack, done := g.c.wait(g.key)
	g.c.sig.SignalTo(g.key, appevent.ChannelWindowFlushBeforeClose)
	return false, func() bool {
		select {
		case <-ack:
		case <-time.After(closeFlushTimeout):
		}
		done()
		return last
	}
}

// Rearm follows a hide: no close event runs the Drop, so the count and release clear here, or a
// reopened window skips its next prompt.
func (g *CloseGate) Rearm() {
	g.c.Drop(g.key)
	g.flushing.Store(false)
}

// AttachCloseFlush registers the WindowClosing hook that holds a closing window, asks it to flush
// pending tab-state, and closes on the ack or closeFlushTimeout. Close() itself emits
// WindowClosing, so an always-cancel hook calling it loops forever; the gate makes it one-shot.
//
// Closing the last window calls Hide(), not Close(): Wails v3.1.0 does not guarantee the WKWebView
// helpers exit after Close(), and with GetAll() empty the next Dock reopen (main.go's reopenWindow)
// minted a second window and leaked a process per cycle. Hide() never emits WindowClosing, and
// AttachReopen mints a window only when GetAll() is empty. A non-last window still calls Close().
//
// A user close of a window with unsaved files is cancelled and signalled to the page as
// ChannelWindowCloseHeld unless quitting() or released: the page asks, and a Discard releases and
// closes. The quit gate asks for the drafts on a quit.
//
// Known limitation: when quitting closes windows one by one (macOS termination), the hook holds
// each up to closeFlushTimeout on an ack the renderer may be past sending; AppKit sequencing is
// unobservable here (**[needs a Mac]**). Quitting always calls Close().
func AttachCloseFlush(
	win *application.WebviewWindow,
	key string,
	coordinator *CloseFlushCoordinator,
	isLastWindow func() bool,
	quitting func() bool,
) {
	gate := coordinator.Gate(key)
	win.RegisterHook(wailsevents.Common.WindowClosing, func(event *application.WindowEvent) {
		held, flush := gate.Request(quitting(), isLastWindow)
		if held {
			event.Cancel()
			return
		}
		if flush == nil {
			return
		}
		event.Cancel()
		go func() {
			if flush() {
				// Reused, not destroyed — see this function's own doc comment.
				win.Hide()
				// Safe because Hide() never emits WindowClosing: nothing re-enters this closure
				// before Rearm, so no second real close slips past the gate.
				gate.Rearm()
				return
			}
			// Safe on every path into a close, quit handshake included. **[needs a Mac]**: only a
			// packaged build's Activity Monitor shows whether macOS reaps it.
			win.SetURL("about:blank")
			win.Close()
		}()
	})
}
