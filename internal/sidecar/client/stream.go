package client

import (
	"encoding/json"
	"fmt"
	"log/slog"

	"github.com/kirathecat/kira-studio/internal/lenframe"
	"github.com/kirathecat/kira-studio/internal/sidecar"
)

type stream struct {
	conn *Conn
	name string
	id   uint64
	lane sidecar.Lane
	in   *sidecar.Inbox
}

// Open starts the named stream ("engine" or "gitgraph"). Send blocks while the backend stalls,
// Receive returns io.EOF once the stream closed and drained. The returned value is also an
// io.Closer.
func (c *Conn) Open(name string) (sidecar.Stream, error) {
	lane, known := sidecar.StreamLane(name)
	if !known {
		return nil, fmt.Errorf("sidecar client: unknown stream %q", name)
	}
	st := &stream{conn: c, name: name, id: c.ids.Add(1), lane: lane, in: sidecar.NewInbox()}
	c.mu.Lock()
	if c.ended {
		c.mu.Unlock()
		return nil, c.closedError("open " + name)
	}
	c.streams[st.id] = st
	c.mu.Unlock()
	if err := c.send(sidecar.LaneControl, st.id, sidecar.StreamMessage{T: sidecar.TypeOpen, Stream: name}); err != nil {
		return nil, err
	}
	return st, nil
}

func (s *stream) Send(frame []byte) error {
	if len(frame) > sidecar.LaneLimit(s.lane) {
		return lenframe.ErrTooLarge
	}
	data := append([]byte(nil), frame...)
	s.conn.tap(Out, s.lane, s.id, data)
	if err := s.conn.out.SendBulk(s.lane, s.lane, s.id, data, true, s.in.Closed); err != nil {
		return s.conn.closedError("send on " + s.name)
	}
	return nil
}

func (s *stream) Receive() ([]byte, error) { return s.in.Receive() }

// deliver never blocks: the reader must not stall behind one slow stream.
func (s *stream) deliver(b []byte) {
	if !s.in.Deliver(b) {
		slog.Error("sidecar client: stream inbox overflow, closing it", "scope", "sidecar", "stream", s.name, "bytes", len(b))
		_ = s.Close()
	}
}

func (s *stream) shut() bool {
	open := s.in.Shut()
	s.conn.out.Wake()
	return open
}

// Close ends the stream from this side; the close follows the data already queued.
func (s *stream) Close() error {
	if !s.shut() {
		return nil
	}
	c := s.conn
	c.mu.Lock()
	delete(c.streams, s.id)
	c.mu.Unlock()
	b, err := json.Marshal(sidecar.StreamMessage{T: sidecar.TypeClose, Stream: s.name})
	if err != nil {
		return err
	}
	c.tap(Out, sidecar.LaneControl, s.id, b)
	if err := c.out.SendBulk(s.lane, sidecar.LaneControl, s.id, b, false, nil); err != nil {
		return c.closedError("close " + s.name)
	}
	return nil
}
