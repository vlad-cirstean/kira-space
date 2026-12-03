package shell

import (
	"sync"
	"time"
)

// debouncer coalesces trigger bursts into one fn call fired d after the last (window.go resize/move
// persistence).
type debouncer struct {
	mu    sync.Mutex
	timer *time.Timer
	d     time.Duration
}

func newDebouncer(d time.Duration) *debouncer {
	return &debouncer{d: d}
}

// trigger restarts the timer, replacing any pending fn.
func (b *debouncer) trigger(fn func()) {
	b.mu.Lock()
	defer b.mu.Unlock()
	if b.timer != nil {
		b.timer.Stop()
	}
	b.timer = time.AfterFunc(b.d, fn)
}

// cancel drops a pending trigger; safe with none pending.
func (b *debouncer) cancel() {
	b.mu.Lock()
	defer b.mu.Unlock()
	if b.timer != nil {
		b.timer.Stop()
		b.timer = nil
	}
}
