package sidecar

import (
	"io"
	"log/slog"
	"sync"

	"github.com/kirathecat/kira-studio/internal/lenframe"
)

// Messages above these end the connection (incoming) or the send (outgoing). Each stream takes what
// the web stream takes: an engine data frame up to Wails' 64 MiB, a git graph frame up to the
// bridge's 32 MiB.
const (
	maxEngineMessage = 64 << 20
	maxGraphMessage  = 32 << 20
	maxJSONMessage   = 64 << 20
	// streamInboxBytes caps what a stream holds unread before it is closed.
	streamInboxBytes = 128 << 20
)

// laneLimit is the largest message of a lane.
func laneLimit(lane Lane) int {
	switch lane {
	case LaneEngine:
		return maxEngineMessage
	case LaneGitGraph:
		return maxGraphMessage
	}
	return maxJSONMessage
}

// Stream is one open byte stream, shaped as the bridge planes' connection.
type Stream interface {
	Send(frame []byte) error
	Receive() ([]byte, error)
}

type stream struct {
	srv  *Server
	name string
	id   uint64
	lane Lane

	mu         sync.Mutex
	cond       *sync.Cond
	inbox      [][]byte
	inboxBytes int
	closed     bool
}

func newStream(srv *Server, name string, id uint64, lane Lane) *stream {
	s := &stream{srv: srv, name: name, id: id, lane: lane}
	s.cond = sync.NewCond(&s.mu)
	return s
}

// Send blocks while the stream's queue holds streamQueueBytes.
func (s *stream) Send(frame []byte) error {
	if len(frame) > laneLimit(s.lane) {
		return lenframe.ErrTooLarge
	}
	data := append([]byte(nil), frame...)
	return s.srv.out.sendBulk(bulkKey{s.lane, s.id}, s.lane, s.id, data, true, s.isClosed)
}

// Receive returns the next message, io.EOF once the stream closed and drained.
func (s *stream) Receive() ([]byte, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	for len(s.inbox) == 0 && !s.closed {
		s.cond.Wait()
	}
	if len(s.inbox) == 0 {
		return nil, io.EOF
	}
	b := s.inbox[0]
	s.inbox[0] = nil
	s.inbox = s.inbox[1:]
	s.inboxBytes -= len(b)
	return b, nil
}

// deliver never blocks: the reader must not stall behind one slow plane.
func (s *stream) deliver(b []byte) {
	s.mu.Lock()
	over := !s.closed && s.inboxBytes+len(b) > streamInboxBytes
	if !s.closed && !over {
		s.inbox = append(s.inbox, b)
		s.inboxBytes += len(b)
		s.cond.Broadcast()
	}
	s.mu.Unlock()
	if over {
		slog.Error("stream inbox overflow, closing it", "scope", "sidecar", "stream", s.name, "bytes", len(b))
		_ = s.Close()
	}
}

func (s *stream) isClosed() bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.closed
}

// shut marks the stream closed and reports whether it was open.
func (s *stream) shut() bool {
	s.mu.Lock()
	open := !s.closed
	s.closed = true
	s.cond.Broadcast()
	s.mu.Unlock()
	s.srv.out.wake()
	return open
}

// Close ends the stream from this side; the close follows the data already queued.
func (s *stream) Close() error {
	if !s.shut() {
		return nil
	}
	s.srv.forgetStream(s)
	return s.srv.sendStreamClose(s)
}
