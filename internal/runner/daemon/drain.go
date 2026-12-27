package daemon

import (
	"io"
	"sync"
	"time"
)

// drainMax bounds what a pump reads after the child exited: more than any pipe or terminal holds,
// so only a process that still writes reaches it.
const drainMax = 1 << 20

// drainReader is a pump's read side. Once the child exited it gets a grace of waiting for bytes,
// then cut ends the reads. Only time blocked in Read counts, never time the pump spends
// journaling, so output the child already wrote is read however slow the disk is.
type drainReader struct {
	r   io.Reader
	cut func()

	mu     sync.Mutex
	exited bool
	left   time.Duration // grace not yet spent waiting
	size   int           // bytes read since the exit
	since  time.Time     // start of the wait in progress; zero outside Read
	timer  *time.Timer   // cuts the wait in progress
}

func (d *drainReader) Read(p []byte) (int, error) {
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
		if d.size > drainMax {
			d.cut()
		}
	}
	return n, err
}

// arm starts the clock on a wait; d.mu held.
func (d *drainReader) arm() {
	d.since = time.Now()
	if d.exited {
		d.timer = time.AfterFunc(d.left, d.cut)
	}
}

// expire starts the grace: the child exited. A wait already in progress counts from now.
func (d *drainReader) expire(grace time.Duration) {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.exited, d.left = true, grace
	if !d.since.IsZero() {
		d.arm()
	}
}
