package sidecar

import (
	"io"
	"log/slog"
	"sync"

	"github.com/kirathecat/kira-studio/internal/lenframe"
)

// Messages above these end the connection (incoming) or the send (outgoing). An engine data frame
// goes up to 64 MiB, a git graph frame up to the bridge's 32 MiB.
const (
	maxEngineMessage = 64 << 20
	maxGraphMessage  = 32 << 20
	maxJSONMessage   = 64 << 20
	// streamInboxBytes caps what a stream holds unread before it is closed.
	streamInboxBytes = 128 << 20
)

// largeResults are the methods whose result may pass maxJSONMessage. Keep in step with
// kira-backend's `result_limit`.
var largeResults = map[string]int{
	// A body of up to settings' api.maxResponseMb (2048), each byte at most 6 in JSON, plus the
	// rest of the response.
	"HttpService.Send": 6*(2048<<20) + maxJSONMessage,
}

// ResultLimit is the largest result message of a call to method.
func ResultLimit(method string) int {
	if limit, ok := largeResults[method]; ok {
		return limit
	}
	return maxJSONMessage
}

// LaneLimit is the largest message of a lane.
func LaneLimit(lane Lane) int {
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

// Inbox is the unread messages of one stream end.
type Inbox struct {
	mu     sync.Mutex
	cond   *sync.Cond
	queue  [][]byte
	bytes  int
	closed bool
}

func NewInbox() *Inbox {
	b := &Inbox{}
	b.cond = sync.NewCond(&b.mu)
	return b
}

// Deliver queues b without blocking; a closed inbox drops it. False means b does not fit under
// streamInboxBytes, and the caller closes the stream.
func (in *Inbox) Deliver(b []byte) bool {
	in.mu.Lock()
	defer in.mu.Unlock()
	if in.closed {
		return true
	}
	if in.bytes+len(b) > streamInboxBytes {
		return false
	}
	in.queue = append(in.queue, b)
	in.bytes += len(b)
	in.cond.Broadcast()
	return true
}

// Receive returns the next message, io.EOF once the inbox is shut and drained.
func (in *Inbox) Receive() ([]byte, error) {
	in.mu.Lock()
	defer in.mu.Unlock()
	for len(in.queue) == 0 && !in.closed {
		in.cond.Wait()
	}
	if len(in.queue) == 0 {
		return nil, io.EOF
	}
	b := in.queue[0]
	in.queue[0] = nil
	in.queue = in.queue[1:]
	in.bytes -= len(b)
	return b, nil
}

func (in *Inbox) Closed() bool {
	in.mu.Lock()
	defer in.mu.Unlock()
	return in.closed
}

// Shut marks the inbox closed and reports whether it was open.
func (in *Inbox) Shut() bool {
	in.mu.Lock()
	defer in.mu.Unlock()
	open := !in.closed
	in.closed = true
	in.cond.Broadcast()
	return open
}

type stream struct {
	srv  *Server
	name string
	id   uint64
	lane Lane
	in   *Inbox
}

func newStream(srv *Server, name string, id uint64, lane Lane) *stream {
	return &stream{srv: srv, name: name, id: id, lane: lane, in: NewInbox()}
}

// Send blocks while the stream's queue holds streamQueueBytes.
func (s *stream) Send(frame []byte) error {
	if len(frame) > LaneLimit(s.lane) {
		return lenframe.ErrTooLarge
	}
	data := append([]byte(nil), frame...)
	return s.srv.out.SendBulk(s.lane, s.lane, s.id, data, true, s.in.Closed)
}

// Receive returns the next message, io.EOF once the stream closed and drained.
func (s *stream) Receive() ([]byte, error) { return s.in.Receive() }

// deliver never blocks: the reader must not stall behind one slow plane.
func (s *stream) deliver(b []byte) {
	if !s.in.Deliver(b) {
		slog.Error("stream inbox overflow, closing it", "scope", "sidecar", "stream", s.name, "bytes", len(b))
		_ = s.Close()
	}
}

// shut marks the stream closed and reports whether it was open.
func (s *stream) shut() bool {
	open := s.in.Shut()
	s.srv.out.Wake()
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
