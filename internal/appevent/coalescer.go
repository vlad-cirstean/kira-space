package appevent

import (
	"sync"
	"time"
)

// F is the final extra payload only the terminal flush carries (exit code, call result, search
// stats); it is a Finish parameter, not a field a flush closure reads later, so it is race-free
// without extra locking.
type Coalescer[T, F any] struct {
	interval time.Duration
	maxSize  int
	sizeOf   func(T) int
	flush    func(batch []T, done bool, final F)

	// flushMu orders flushes: taken under mu, held across the flush call after mu drops, so a Push
	// that does not flush never waits on an emit in progress.
	flushMu sync.Mutex
	mu      sync.Mutex
	pending []T
	size    int
	timer   *time.Timer
	done    bool
}

// NewCoalescer builds a Coalescer that flushes when the accumulated size (sizeOf summed since the
// last flush) reaches maxSize, or interval after the first unflushed push, whichever is first.
func NewCoalescer[T, F any](interval time.Duration, maxSize int, sizeOf func(T) int, flush func(batch []T, done bool, final F)) *Coalescer[T, F] {
	return &Coalescer[T, F]{interval: interval, maxSize: maxSize, sizeOf: sizeOf, flush: flush}
}

// Push adds one item, flushing immediately (done=false) once accumulated size crosses maxSize. A
// no-op after Finish.
func (c *Coalescer[T, F]) Push(item T) {
	c.mu.Lock()
	if c.done {
		c.mu.Unlock()
		return
	}
	c.pending = append(c.pending, item)
	c.size += c.sizeOf(item)
	if c.size >= c.maxSize {
		var zero F
		c.flushAndUnlock(false, zero)
		return
	}
	if c.timer == nil {
		c.timer = time.AfterFunc(c.interval, c.onTimer)
	}
	c.mu.Unlock()
}

func (c *Coalescer[T, F]) onTimer() {
	c.mu.Lock()
	if c.done || len(c.pending) == 0 {
		c.mu.Unlock()
		return
	}
	var zero F
	c.flushAndUnlock(false, zero)
}

// Finish is the terminal flush, carrying final — always sent, even with nothing pending, so a
// caller's own "running"/"searching" state can never strand.
func (c *Coalescer[T, F]) Finish(final F) {
	c.mu.Lock()
	if c.done {
		c.mu.Unlock()
		return
	}
	c.done = true
	c.flushAndUnlock(true, final)
}

// flushAndUnlock takes the batch under mu, queues for flushMu, releases mu, then emits. Flushes
// therefore start in the order their batches were taken. Caller holds mu.
func (c *Coalescer[T, F]) flushAndUnlock(done bool, final F) {
	if c.timer != nil {
		c.timer.Stop()
		c.timer = nil
	}
	batch := c.pending
	if batch == nil {
		batch = []T{}
	}
	c.pending = nil
	c.size = 0
	c.flushMu.Lock()
	c.mu.Unlock()
	defer c.flushMu.Unlock()
	c.flush(batch, done, final)
}
