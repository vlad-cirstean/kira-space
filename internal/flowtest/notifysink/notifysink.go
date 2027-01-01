// Package notifysink is a desknotify.Sink that records what the app posted, for flow tests.
package notifysink

import (
	"sync"

	"github.com/kirathecat/kira-studio/internal/desknotify"
)

// Sink tracks the notifications currently shown, by id, plus every send and removal.
type Sink struct {
	mu    sync.Mutex
	shown map[string]desknotify.Note
	sends []desknotify.Note
}

// New returns an empty Sink.
func New() *Sink { return &Sink{shown: map[string]desknotify.Note{}} }

// Send records a post; a same-id post replaces the shown one.
func (s *Sink) Send(n desknotify.Note) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.shown[n.ID] = n
	s.sends = append(s.sends, n)
	return nil
}

func (s *Sink) Remove(id string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	delete(s.shown, id)
	return nil
}

// Shown is the note currently shown under id.
func (s *Sink) Shown(id string) (desknotify.Note, bool) {
	s.mu.Lock()
	defer s.mu.Unlock()
	n, ok := s.shown[id]
	return n, ok
}

func (s *Sink) Sends() int {
	s.mu.Lock()
	defer s.mu.Unlock()
	return len(s.sends)
}
