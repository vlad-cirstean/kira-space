package shell

import (
	"log/slog"
	"sync"
	"sync/atomic"
	"time"

	"github.com/kirathecat/kira-studio/internal/appevent"
)

// QuitGate lets a quit ask first when agents or runs are live.
type QuitGate interface {
	Live() int
	Ask(count int)
	// Withdraw drops the popup.
	Withdraw()
}

// QuitStatus is what the confirmation dialog shows: the live work a quit would end (Stop all) or
// leave running (Keep running). Keepable is the part Keep running can leave running.
type QuitStatus struct {
	Asking   bool `json:"asking"`
	Agents   int  `json:"agents"`
	Runs     int  `json:"runs"`
	Scripts  int  `json:"scripts"`
	Other    int  `json:"other"`
	Keepable int  `json:"keepable"`
	// Unsaved counts files with unsaved edits across windows; a quit discards them.
	Unsaved int `json:"unsaved"`
}

// Total counts live work only; Unsaved is separate.
func (s QuitStatus) Total() int { return s.Agents + s.Runs + s.Scripts + s.Other }

// Quitter's handshake uses a per-window pending set: one Once-closed channel would let A's ack
// release the wait while B's tabsSave runs, racing db.Close().
type Quitter struct {
	events         Signaller
	beforeFlush    func() // sync.OnceFunc: metrics ticker Stop
	teardown       func() // sync.OnceFunc: the ordered shutdown
	timeout        time.Duration
	liveWindowKeys func() []string // seeds the pending set when quitting starts

	quit    atomic.Pointer[func()] // written by Attach on main, read from other goroutines
	started atomic.Bool
	done    atomic.Bool
	asking  atomic.Bool
	gate    atomic.Pointer[QuitGate]

	mu        sync.Mutex
	pending   map[string]struct{} // window keys still owing an ack; nil until flushThenQuit
	flushed   chan struct{}       // closed once, when the pending set first empties
	closeOnce sync.Once
}

// NewQuitter takes the teardown halves pre-wrapped in sync.OnceFunc so main.go states the order
// once; flushTimeout caps the whole handshake, not each window.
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

// SetGate makes a quit with live work ask first; call it once, after construction.
func (q *Quitter) SetGate(g QuitGate) { q.gate.Store(&g) }

func (q *Quitter) gateOf() QuitGate {
	if g := q.gate.Load(); g != nil {
		return *g
	}
	return nil
}

// Quitting reports whether a quit is under way, so window closes stop asking.
func (q *Quitter) Quitting() bool { return q.started.Load() }

func (q *Quitter) Asking() bool { return q.asking.Load() }

// ConfirmQuit is the popup's "Stop all" or "Keep running": the quit proceeds without asking
// again; a no-op when no popup is up.
func (q *Quitter) ConfirmQuit() {
	if !q.asking.Swap(false) {
		return
	}
	if g := q.gateOf(); g != nil {
		g.Withdraw()
	}
	q.start()
}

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

// Attach sets what ends the process after construction: ShouldQuit goes to application.New as a
// method value before the app exists. quit asks ShouldQuit again, as App.Quit does.
func (q *Quitter) Attach(quit func()) {
	q.quit.Store(&quit)
}

// ShouldQuit never blocks: the renderer's ack is a bound call through the main thread, so waiting
// would deadlock and lose the debounced tab save.
func (q *Quitter) ShouldQuit() bool {
	if q.done.Load() {
		return true
	}
	if g := q.gateOf(); g != nil && !q.started.Load() {
		if n := g.Live(); n > 0 {
			// Re-ask when already asking: the user may have closed the popup; Ask is idempotent.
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

// RequestQuit is the menu Quit item's handler; App.Quit() routes through the same
// applicationShouldTerminate path.
func (q *Quitter) RequestQuit() {
	if quit := q.quit.Load(); quit != nil {
		(*quit)()
	}
}

// Flushed is one window's ack: idempotent, and an unknown key (removed, timed out or never live) is
// a no-op, not a closed-channel panic.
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

func (q *Quitter) release() { q.closeOnce.Do(func() { close(q.flushed) }) }

// Shutdown is OnShutdown, for a signal or Run() error where ShouldQuit never fires; a no-op after
// the ordinary path.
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
	if quit := q.quit.Load(); quit != nil {
		(*quit)() // second pass: ShouldQuit now returns true
	} else {
		slog.Warn("quit before app attached", "scope", "lifecycle")
	}
}
