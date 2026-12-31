//go:build kiratest

package testbackend

import (
	"sync"
	"time"
)

// offsetClock is a Now-only clock: it stands still from start, or follows real time without one;
// advance moves it either way.
type offsetClock struct {
	start *time.Time

	mu     sync.Mutex
	offset time.Duration
}

func newOffsetClock(start *time.Time) *offsetClock { return &offsetClock{start: start} }

func (c *offsetClock) Now() time.Time {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.start != nil {
		return c.start.Add(c.offset)
	}
	return time.Now().Add(c.offset)
}

func (c *offsetClock) advance(d time.Duration) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.offset += d
}
