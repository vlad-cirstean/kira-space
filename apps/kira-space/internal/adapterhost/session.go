package adapterhost

import (
	"context"
	"errors"
	"log/slog"
	"sync"
	"sync/atomic"
)

// ErrStreamFull: enqueue found no room. Locally produced or forwarded frames are dropped, not retried (see
// enqueueLocal).
var ErrStreamFull = errors.New("adapterhost: stream sink full")

// StreamSession is the whole of what the router needs from a renderer connection — the same
// method set as bridge.StreamSession (A11's per-consumer-interface discipline; this package must
// not import bridge or Wails, the same rule gives enginehost.Sink).
type StreamSession interface {
	Send(frame []byte) error
	Receive() ([]byte, error)
}

const (
	// sessionQueueFrames/sessionQueueBytes match enginehost/stream.go's own dataQueueFrames/
	// dataQueueBytes (64 frames / 32 MiB) — the router's queue replaces that one as the thing
	// backpressure now bounds.
	sessionQueueFrames = 64
	sessionQueueBytes  = 32 << 20

	// maxDataFrameBytes mirrors Wails' own streamMaxFrameBytes, same as enginehost's own copy of
	// this constant.
	maxDataFrameBytes = 64 << 20

	// sessionMaxInFlightOps caps HandleDataFrameAsync goroutines: a burst of frames would otherwise spawn
	// unbounded driver calls. Same order as sessionQueueFrames.
	sessionMaxInFlightOps = 64
)

// Session: one writer goroutine per renderer connection owns a bounded queue; the single writer keeps
// conn.Send (blocking; TrySend is non-blocking) to one caller.
type Session struct {
	conn StreamSession

	queue       chan []byte
	queuedBytes atomic.Int64
	roomFreed   chan struct{}
	done        chan struct{}
	closeOnce   sync.Once

	// ctx/cancel back each op's context: Close cancels it so a closed session (renderer reload) unblocks
	// running ops. CancelOp's op-addressed path is unaffected.
	ctx    context.Context
	cancel context.CancelFunc

	// inFlight is HandleDataFrameAsync's own concurrency semaphore — see sessionMaxInFlightOps.
	inFlight chan struct{}
}

func newSession(conn StreamSession) *Session {
	ctx, cancel := context.WithCancel(context.Background())
	s := &Session{
		conn:      conn,
		queue:     make(chan []byte, sessionQueueFrames),
		roomFreed: make(chan struct{}, 1),
		done:      make(chan struct{}),
		ctx:       ctx,
		cancel:    cancel,
		inFlight:  make(chan struct{}, sessionMaxInFlightOps),
	}
	go s.writeLoop()
	return s
}

// acquireSlot blocks until an in-flight op slot is free, or the session closes — whichever comes
// first. Returns false in the latter case, in which case there is no slot to release.
func (s *Session) acquireSlot() bool {
	select {
	case s.inFlight <- struct{}{}:
		return true
	case <-s.done:
		return false
	}
}

// releaseSlot must be called exactly once for every acquireSlot call that returned true.
func (s *Session) releaseSlot() {
	<-s.inFlight
}

func (s *Session) writeLoop() {
	for {
		select {
		case frame, ok := <-s.queue:
			if !ok {
				return
			}
			s.queuedBytes.Add(-int64(len(frame)))
			// Non-blocking: enqueueResponse's own wait loop below only ever needs the most recent
			// signal, and a writeLoop that blocked here waiting for a slow waiter to notice would
			// itself become the bottleneck it exists to avoid.
			select {
			case s.roomFreed <- struct{}{}:
			default:
			}
			if err := s.conn.Send(frame); err != nil {
				s.Close()
				// Close the conn too so the renderer sees onclose rather than silent no-answer;
				// *application.StreamConn has Close, the interface stays Wails-free.
				if c, ok := s.conn.(interface{ Close() error }); ok {
					_ = c.Close()
				}
				return
			}
		case <-s.done:
			return
		}
	}
}

// enqueueLocal is HandleDataFrame's own path for an unsolicited event frame this process produced
// itself (a cache:stats push) — not correlated with any renderer-side pending request, so a full
// queue can safely drop it: the next stats-changed notification supersedes it, and nothing is
// left waiting on this one specifically.
func (s *Session) enqueueLocal(frame []byte) {
	if err := s.enqueue(frame); err != nil {
		slog.Warn("adapterhost: dropping an event frame, session queue full", "scope", "adapterhost")
	}
}

// enqueueResponse is the path for a response frame correlated by id with a renderer pending request (port.ts `pending`). Dropping it would leave that request unanswered forever (no client timeout), so it blocks for room until the writer drains or the session closes.
// 
// Room covers both sessionQueueFrames (64) and the sessionQueueBytes (32 MiB) budget. The check mirrors enqueue's: current queuedBytes against the budget, not plus this frame (a frame up to maxDataFrameBytes must pass an empty queue). Parks on roomFreed.
func (s *Session) enqueueResponse(frame []byte) {
	for {
		if s.queuedBytes.Load() < sessionQueueBytes {
			select {
			case s.queue <- frame:
				s.queuedBytes.Add(int64(len(frame)))
				return
			case <-s.done:
				return
			}
		}
		select {
		case <-s.roomFreed:
		case <-s.done:
			return
		}
	}
}

func (s *Session) enqueue(frame []byte) error {
	if len(frame) > maxDataFrameBytes {
		slog.Error("adapterhost: dropping oversized data frame", "scope", "adapterhost",
			"bytes", len(frame), "limit", maxDataFrameBytes)
		return nil
	}
	if s.queuedBytes.Load() >= sessionQueueBytes {
		return ErrStreamFull
	}
	select {
	case s.queue <- frame:
		s.queuedBytes.Add(int64(len(frame)))
		return nil
	default:
		return ErrStreamFull
	}
}

// Close stops this session's writer goroutine and cancels every op still running against it
// (ctx, above). Idempotent.
func (s *Session) Close() {
	s.closeOnce.Do(func() {
		close(s.done)
		s.cancel()
	})
}
