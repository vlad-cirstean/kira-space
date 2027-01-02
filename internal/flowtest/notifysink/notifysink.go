// Package notifysink records the notifications the app posted, for flow tests.
package notifysink

import "sync"

// Note is one notification as the app posted it.
type Note struct {
	ID, Title, Body, Thread string
	Data                    map[string]string
}

// Sink tracks the notifications currently shown, by id, plus every send and removal.
type Sink struct {
	mu    sync.Mutex
	shown map[string]Note
	sends []Note
}

// New returns an empty Sink.
func New() *Sink { return &Sink{shown: map[string]Note{}} }

// Send records a post; a same-id post replaces the shown one.
func (s *Sink) Send(n Note) error {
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
func (s *Sink) Shown(id string) (Note, bool) {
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
