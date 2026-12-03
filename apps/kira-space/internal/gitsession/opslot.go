package gitsession

import (
	"context"
	"sync"
)

// opSlot is remote.go's at-most-one-op box: a mutex-guarded CancelFunc with a kind label and a
// per-phase killable toggle.
type opSlot struct {
	mu       sync.Mutex
	kind     string
	killable bool
	cancel   context.CancelFunc
}

// claim reserves the slot; killable starts false and setKillable(true) enables cancel.
func (s *opSlot) claim(kind string, cancel context.CancelFunc, killable bool) bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.kind != "" {
		return false
	}
	s.kind, s.killable, s.cancel = kind, killable, cancel
	return true
}

func (s *opSlot) setKillable(v bool) {
	s.mu.Lock()
	s.killable = v
	s.mu.Unlock()
}

func (s *opSlot) release() {
	s.mu.Lock()
	s.kind, s.killable, s.cancel = "", false, nil
	s.mu.Unlock()
}

// tryCancel is the cancel executor's entry: false when nothing runs or the phase is not killable.
func (s *opSlot) tryCancel() bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.kind == "" || !s.killable {
		return false
	}
	s.cancel()
	return true
}

// forceCancel is teardown's unconditional cancel, regardless of killable.
func (s *opSlot) forceCancel() {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.cancel != nil {
		s.cancel()
	}
}
