// Package drainread reads out what an exited child left in a pipe or terminal.
package drainread

import (
	"io"
	"sync"
	"time"
)

// maxBytes bounds what a pump reads after the child exited: more than any pipe or terminal holds,
// so only a process that still writes reaches it.
const maxBytes = 1 << 20

// Reader is a pump's read side. Once the child exited it gets a grace of waiting for bytes, then
// cut ends the reads. Only time blocked in Read counts, never time the pump spends consuming, so
// output the child already wrote is read however slow the consumer is.
type Reader struct {
	r   io.Reader
	cut func()

	mu     sync.Mutex
	exited bool
	left   time.Duration // grace not yet spent waiting
	size   int           // bytes read since the exit
	since  time.Time     // start of the wait in progress; zero outside Read
	timer  *time.Timer   // cuts the wait in progress
}

// New wraps r. cut must end a blocked Read of r; it may run more than once.
func New(r io.Reader, cut func()) *Reader { return &Reader{r: r, cut: cut} }

func (d *Reader) Read(p []byte) (int, error) {
	d.mu.Lock()
	d.arm()
	d.mu.Unlock()
	n, err := d.r.Read(p)
	d.mu.Lock()
	defer d.mu.Unlock()
	if d.timer != nil {
		d.timer.Stop()
		d.timer = nil
		d.left -= time.Since(d.since)
	}
	d.since = time.Time{}
	if d.exited {
		d.size += n
		if d.size > maxBytes {
			d.cut()
		}
	}
	return n, err
}

// arm starts the clock on a wait; d.mu held.
func (d *Reader) arm() {
	d.since = time.Now()
	if d.exited {
		d.timer = time.AfterFunc(d.left, d.cut)
	}
}

// Expire starts the grace: the child exited. A wait already in progress counts from now.
func (d *Reader) Expire(grace time.Duration) {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.exited, d.left = true, grace
	if !d.since.IsZero() {
		d.arm()
	}
}
