package keepawake

import "sync"

// State is the titlebar button's own on/off state: app-wide, process-scoped, never persisted across
// relaunch.
type State struct {
	Manual    bool
	Supported bool
	Error     string
}

// Toggle owns the manual keep-awake reason (ReasonManual) on a Controller; each app's titlebar
// button drives it.
type Toggle struct {
	Ctl *Controller

	mu     sync.Mutex
	manual bool
}

// State reads the toggle's current state — never starts or stops anything.
func (t *Toggle) State() State {
	st := State{Supported: t.Ctl.Supported()}
	t.mu.Lock()
	st.Manual = t.manual
	t.mu.Unlock()
	if err := t.Ctl.Err(); err != nil {
		st.Error = err.Error()
	}
	return st
}

// SetManual flips the manual reason and returns the resulting state; the caller broadcasts it over
// its own wire type.
func (t *Toggle) SetManual(on bool) State {
	t.mu.Lock()
	t.manual = on
	t.Ctl.Set(ReasonManual, on) // under t.mu so concurrent toggles cannot reorder the two writes
	t.mu.Unlock()
	return t.State()
}
