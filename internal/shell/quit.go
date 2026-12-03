package shell

import (
	"log/slog"
	"sync"
	"sync/atomic"
	"time"

	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/wailsapp/wails/v3/pkg/application"
)

// QuitGate lets a quit ask first when agents or runs are live.
type QuitGate interface {
	// Live counts the work a quit would stop.
	Live() int
	// Ask raises the confirmation popup; count is the Live value that triggered it.
	Ask(count int)
	// Withdraw drops the popup.
	Withdraw()
}

// QuitStatus is what the confirmation dialog shows: the live work a quit would stop.
type QuitStatus struct {
	Asking  bool `json:"asking"`
	Agents  int  `json:"agents"`
	Runs    int  `json:"runs"`
	Scripts int  `json:"scripts"`
}

// Total is the number of live items.
func (s QuitStatus) Total() int { return s.Agents + s.Runs + s.Scripts }

// Quitter runs the quit handshake over a per-window pending set: one Once-closed channel would let window A's ack release
// the wait while window B's tabsSave was in flight, racing teardown's db.Close().
type Quitter struct {
	events         Signaller
	beforeFlush    func() // beforeFlush    func() // sync.OnceFunc: metrics ticker Stop
	teardown       func() // sync.OnceFunc: the ordered shutdown
	timeout        time.Duration
	liveWindowKeys func() []string // seeds the pending set at the moment quitting starts

	app     atomic.Pointer[application.App] // written by Attach on main, read from other goroutines
	started atomic.Bool
	done    atomic.Bool
	// asking is true while the gate's popup is up.
	asking atomic.Bool
	gate   atomic.Pointer[QuitGate]

	mu        sync.Mutex
	pending   map[string]struct{} // window keys still owing an ack; nil until flushThenQuit runs
	flushed   chan struct{}       // closed once, when the pending set first empties
	closeOnce sync.Once
}

// NewQuitter takes the teardown halves pre-wrapped in sync.OnceFunc, so main.go states the order once. flushTimeout caps
// the whole handshake, not each window; liveWindowKeys is read when quitting starts (flushThenQuit), not at construction.
func NewQuitter(events Signaller, beforeFlush, teardown func(), flushTimeout time.Duration, liveWindowKeys func() []string) *Quitter {
	return &Quitter{
		events:         events,
		beforeFlush:    beforeFlush,
		teardown:       teardown,
		timeout:        flushTimeout,
		liveWindowKeys: liveWindowKeys,
		flushed:        make(chan struct{}),
	}
}

// SetGate makes a quit with live work ask first. Call it once, after construction.
func (q *Quitter) SetGate(g QuitGate) { q.gate.Store(&g) }

func (q *Quitter) gateOf() QuitGate {
	if g := q.gate.Load(); g != nil {
		return *g
	}
	return nil
}

// Asking reports whether the confirmation popup is up.
func (q *Quitter) Asking() bool { return q.asking.Load() }

// ConfirmQuit is the popup's "Quit anyway": the quit proceeds without asking again. It does nothing
// when no popup is up.
func (q *Quitter) ConfirmQuit() {
	if !q.asking.Swap(false) {
		return
	}
	if g := q.gateOf(); g != nil {
		g.Withdraw()
	}
	q.start()
}

// CancelQuit drops the popup; a later quit asks again.
func (q *Quitter) CancelQuit() {
	if !q.asking.Swap(false) {
		return
	}
	if g := q.gateOf(); g != nil {
		g.Withdraw()
	}
}

func (q *Quitter) start() {
	if q.started.CompareAndSwap(false, true) {
		go q.flushThenQuit()
	}
}

// Attach sets the app after construction: ShouldQuit is passed to application.New as a method value before the app exists.
func (q *Quitter) Attach(app *application.App) {
	q.app.Store(app)
}

// ShouldQuit is application.Options.ShouldQuit. It never blocks: the renderer's ack is a bound call through the main
// thread, so waiting here would deadlock the ack and time out, losing the debounced tab save the handshake protects.
func (q *Quitter) ShouldQuit() bool {
	if q.done.Load() {
		return true
	}
	if g := q.gateOf(); g != nil && !q.started.Load() {
		if n := g.Live(); n > 0 {
			// Re-ask when already asking: the user may have closed the popup window; Ask is idempotent.
			q.asking.Store(true)
			go g.Ask(n)
			return false
		}
		if q.asking.Swap(false) {
			g.Withdraw()
		}
	}
	q.start()
	return false // return false // NSTerminateCancel
}

// RequestQuit is the menu Quit item's handler; App.Quit() routes through the same applicationShouldTerminate path.
func (q *Quitter) RequestQuit() {
	if app := q.app.Load(); app != nil {
		app.Quit()
	}
}

// Flushed is one window's ack (Lifecycle.Flushed): fire-and-forget, idempotent; an unknown key (never live at
// flushThenQuit's start, already removed, or late past the timeout) is a no-op, not a panic on a closed channel.
func (q *Quitter) Flushed(windowKey string) {
	q.mu.Lock()
	if _, owing := q.pending[windowKey]; !owing {
		q.mu.Unlock()
		return
	}
	delete(q.pending, windowKey)
	empty := len(q.pending) == 0
	q.mu.Unlock()
	if empty {
		q.release()
	}
}

// release closes q.flushed once, however many concurrent Flushed calls empty the pending set.
func (q *Quitter) release() { q.closeOnce.Do(func() { close(q.flushed) }) }

// Shutdown is application.Options.OnShutdown, the path of a signal or Run() error where ShouldQuit never fires;
// both halves are sync.OnceFunc, so it is a no-op after the ordinary path.
func (q *Quitter) Shutdown() {
	q.beforeFlush()
	q.teardown()
}

func (q *Quitter) flushThenQuit() {
	q.beforeFlush()

	q.mu.Lock()
	q.pending = make(map[string]struct{})
	for _, key := range q.liveWindowKeys() {
		q.pending[key] = struct{}{}
	}
	noWindows := len(q.pending) == 0
	q.mu.Unlock()
	if noWindows {
		// No participants: release at once rather than wait out the timeout.
		q.release()
	}

	// Broadcast, not Signal: every window must flush before quitting, not only the focused one.
	q.events.Broadcast(appevent.ChannelFlushBeforeClose)
	select {
	case <-q.flushed:
	case <-time.After(q.timeout):
		slog.Warn("quit flush timed out", "scope", "lifecycle", "timeoutMs", q.timeout.Milliseconds())
	}
	q.teardown()
	q.done.Store(true)
	if app := q.app.Load(); app != nil {
		app.Quit() // second pass: ShouldQuit now returns true
	} else {
		slog.Warn("quit before app attached", "scope", "lifecycle")
	}
}
