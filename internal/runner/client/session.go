package client

import (
	"context"
	"errors"
	"fmt"
	"sync"

	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// ackEvery bounds how many applied records pass between acks while the stream keeps delivering.
const ackEvery = 64

// Session is one runner session the client keeps attached. Records reach its Handler once each,
// in seq order, across link drops and client restarts.
type Session struct {
	c  *Client
	id string
	h  Handler

	mu   sync.Mutex
	last uint64
	// repaintFrom: the first attach starts at seq 1 and feeds records at or below last to the
	// handler's Repaint, so a desktop with no screen state can paint what the session held.
	repaintFrom bool
	st          *AttachStream
	err         error
	done        chan struct{}
}

// ID is the runner session id.
func (s *Session) ID() string { return s.id }

// Last is the highest seq applied and persisted.
func (s *Session) Last() uint64 {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.last
}

// Done closes when the session ended: exit applied (Err nil), superseded, failed or closed.
func (s *Session) Done() <-chan struct{} { return s.done }

// Err is why the session ended; nil while running or after a clean exit.
func (s *Session) Err() error {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.err
}

// Close stops applying records and detaches. The agent keeps running.
func (s *Session) Close() { s.finish(ErrClosed) }

// Forget deletes the exited session on the runner.
func (s *Session) Forget(ctx context.Context) error { return s.c.Forget(ctx, s.id) }

// Input writes to the agent's terminal or stdin. It fails at once while the link is down.
func (s *Session) Input(data []byte) error {
	return s.c.send(&proto.Input{Session: s.id, Data: data})
}

// CloseInput closes a pipe session's stdin.
func (s *Session) CloseInput() error { return s.c.send(&proto.Input{Session: s.id, EOF: true}) }

// Resize sets a PTY session's window size.
func (s *Session) Resize(cols, rows uint16) error {
	return s.c.send(&proto.Resize{Session: s.id, Cols: cols, Rows: rows})
}

// Signal sends sig to the session's process group.
func (s *Session) Signal(sig int) error { return s.c.send(&proto.Signal{Session: s.id, Sig: sig}) }

// HookReply answers a decision hook record. A reply lost to a drop is not retried: the daemon
// denies at its timeout.
func (s *Session) HookReply(seq uint64, body []byte) error {
	return s.c.send(&proto.HookReply{Session: s.id, Seq: seq, Body: body})
}

// finish ends the session once.
func (s *Session) finish(err error) {
	s.mu.Lock()
	select {
	case <-s.done:
		s.mu.Unlock()
		return
	default:
	}
	s.err = err
	close(s.done)
	st := s.st
	s.mu.Unlock()
	if st != nil {
		_ = st.Close()
	}
	s.c.remove(s)
}

// pump attaches on conn and applies records until the stream ends. A dead link just returns;
// the client starts a new pump on the next link.
func (s *Session) pump(conn *Conn) {
	s.mu.Lock()
	from, repaint := s.last+1, s.repaintFrom
	if repaint {
		from = 1
	}
	s.mu.Unlock()
	st, err := conn.Attach(s.id, from)
	if err != nil {
		return
	}
	defer st.Close()
	s.mu.Lock()
	s.repaintFrom = false // a drop mid-replay resumes from last+1, never repainting twice
	select {
	case <-s.done:
		s.mu.Unlock()
		return
	default:
	}
	s.st = st
	s.mu.Unlock()

	sinceAck := 0
	for {
		m, err := st.Next()
		if err != nil {
			var pe *proto.Error
			if errors.As(err, &pe) { // the runner no longer has the session
				s.finish(err)
			}
			return
		}
		msgs := []proto.Message{m}
		if s.c.cfg.Intercept != nil {
			msgs = s.c.cfg.Intercept(m)
		}
		for _, m := range msgs {
			switch m := m.(type) {
			case *proto.Record:
				if !s.apply(st, m, &sinceAck, repaint) {
					return
				}
			case *proto.Detached:
				s.detached(st, m)
				return
			}
		}
	}
}

// apply runs one record through dedupe, handler, persist, ack, in that order. It returns false
// when the session ended.
func (s *Session) apply(st *AttachStream, r *proto.Record, sinceAck *int, repaint bool) bool {
	s.mu.Lock()
	last := s.last
	s.mu.Unlock()
	if r.Seq <= last {
		if rp, ok := s.h.(Repainter); ok && repaint {
			if err := rp.Repaint(r); err != nil {
				s.finish(fmt.Errorf("repaint seq %d: %w", r.Seq, err))
				return false
			}
		}
		return true // replayed after a reattach
	}
	if err := s.h.Apply(r); err != nil {
		s.finish(fmt.Errorf("apply seq %d: %w", r.Seq, err))
		return false
	}
	if err := s.c.cfg.Store.SetLastSeq(s.id, r.Seq); err != nil {
		s.finish(fmt.Errorf("persist seq %d: %w", r.Seq, err))
		return false
	}
	s.mu.Lock()
	s.last = r.Seq
	s.mu.Unlock()
	*sinceAck++
	if st.Buffered() == 0 || *sinceAck >= ackEvery {
		*sinceAck = 0
		_ = st.Ack(s.id, r.Seq) // a failed write means the link is dying; the next attach resumes
	}
	return true
}

func (s *Session) detached(st *AttachStream, d *proto.Detached) {
	switch d.Reason {
	case proto.DetachExited:
		_ = st.Ack(s.id, s.Last())
		s.finish(nil)
	case proto.DetachSuperseded:
		s.finish(ErrSuperseded)
	case proto.DetachAhead:
		s.finish(ErrAhead)
	default:
		s.finish(fmt.Errorf("runner detached session: %s", d.Reason))
	}
}
