// Package keepawake composes the two independent keep-awake reasons (the titlebar toggle and the
// agent-aware Settings leaf) onto one OS-level power assertion.
package keepawake

import "sync"

// Reason names one of the two independent, level-shaped sources that can hold the assertion: each
// is re-asserted freely by its owner, so Controller composes them as a set, not a counter.
type Reason string

const (
	// ReasonManual is the titlebar button's own on/off state — app-wide, process-scoped.
	ReasonManual Reason = "manual"
	ReasonAgent  Reason = "agent"
)

// Controller composes independent on/off reasons onto one OS assertion: Acquire runs when the set
// becomes non-empty, Release when it empties, every other Set is a no-op. A set, not a counter,
// since a counter needs every source's calls perfectly paired.
type Controller struct {
	mu      sync.Mutex
	driver  Driver
	reasons map[Reason]struct{}
	held    bool
	lastErr error
}

type lossReporter interface {
	OnLost(func(error))
}

// New wires d into a fresh, unheld Controller. If d implements lossReporter, its callback is
// registered so an unrequested exit reaches reportLost.
func New(d Driver) *Controller {
	c := &Controller{driver: d, reasons: map[Reason]struct{}{}}
	if lr, ok := d.(lossReporter); ok {
		lr.OnLost(c.reportLost)
	}
	return c
}

// Set adds or removes r, then acquires or releases only if want (len(reasons) > 0) differs from
// what the controller records as held, not merely when membership changed, so a self-heal
// (reportLost flipping held to false) is picked up by the next Set for any reason.
func (c *Controller) Set(r Reason, on bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if on {
		c.reasons[r] = struct{}{}
	} else {
		delete(c.reasons, r)
	}
	c.syncLocked()
}

// Rearm releases then re-acquires while held, and does nothing while idle: the machine-resume
// trigger, since a live caffeinate assertion does not reliably survive sleep and wake.
func (c *Controller) Rearm() {
	c.mu.Lock()
	defer c.mu.Unlock()
	if !c.held {
		return
	}
	c.releaseLocked()
	c.acquireLocked()
}

// Held reports whether the assertion is currently believed to be acquired.
func (c *Controller) Held() bool {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.held
}

// The driver never changes after New, so this needs no lock.
func (c *Controller) Supported() bool {
	return c.driver.Supported()
}

// Err returns the last acquire failure, nil once an acquire has succeeded.
func (c *Controller) Err() error {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.lastErr
}

// Close releases the assertion unconditionally on app teardown, regardless of which reasons are
// still set — idempotent, safe to call when nothing is held.
func (c *Controller) Close() {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.held {
		c.releaseLocked()
	}
}

// syncLocked is Set's whole transition logic, factored out so reportLost can reuse it: recompute
// want against the current reason set and act only if it disagrees with held. mu must be held.
func (c *Controller) syncLocked() {
	want := len(c.reasons) > 0
	if want == c.held {
		return
	}
	if want {
		c.acquireLocked()
	} else {
		c.releaseLocked()
	}
}

// reportLost is a driver's reaper's own callback: the assertion process exited without a matching
// Release.
func (c *Controller) reportLost(err error) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.held = false
	c.lastErr = err
}

func (c *Controller) acquireLocked() {
	if err := c.driver.Acquire(); err != nil {
		c.held = false
		c.lastErr = err
		return
	}
	c.held = true
	c.lastErr = nil
}

func (c *Controller) releaseLocked() {
	c.driver.Release()
	c.held = false
	c.lastErr = nil
}
