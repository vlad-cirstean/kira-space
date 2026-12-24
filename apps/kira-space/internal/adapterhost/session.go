package adapterhost

import (
	"context"
	"errors"
	"log/slog"
	"sync"
	"sync/atomic"
)

// ErrStreamFull: enqueue found no room; local or forwarded frames are dropped, not retried.
var ErrStreamFull = errors.New("adapterhost: stream sink full")

// StreamSession is the router's view of a renderer connection, matching bridge.StreamSession
// without importing bridge or Wails.
type StreamSession interface {
	Send(frame []byte) error
	Receive() ([]byte, error)
}

const (
	// Queue limits (64 frames, 32 MiB) match enginehost/stream.go's.
	sessionQueueFrames = 64
	sessionQueueBytes  = 32 << 20

	// maxDataFrameBytes mirrors Wails' streamMaxFrameBytes.
	maxDataFrameBytes = 64 << 20

	// sessionMaxInFlightOps caps HandleDataFrameAsync goroutines; a frame burst would spawn
	// unbounded driver calls.
	sessionMaxInFlightOps = 64
)

// Session has one writer goroutine per renderer connection owning a bounded queue, so conn.Send has
// one caller.
type Session struct {
	conn StreamSession

	queue       chan []byte
	queuedBytes atomic.Int64
	roomFreed   chan struct{}
	done        chan struct{}
	closeOnce   sync.Once

	// ctx/cancel back each op's context; Close cancels it so a reloaded renderer unblocks ops.
	ctx    context.Context
	cancel context.CancelFunc

	// inFlight is HandleDataFrameAsync's concurrency semaphore (see sessionMaxInFlightOps).
	inFlight chan struct{}

	// strict refuses unknown request fields and answers bad frames (Router.HandleDataFrame).
	strict bool
}

// RequireKnownFields turns the strict decoding on; call it before the first frame.
func (s *Session) RequireKnownFields() { s.strict = true }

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

// acquireSlot blocks for a free slot or close; false means nothing to release.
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
			// Non-blocking: enqueueResponse needs only the latest signal, and a blocking writeLoop
			// would bottleneck.
			select {
			case s.roomFreed <- struct{}{}:
			default:
			}
			if err := s.conn.Send(frame); err != nil {
				s.Close()
				// Close the conn too so the renderer sees onclose rather than silence.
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

// enqueueLocal carries unsolicited cache:stats events; a full queue drops them, the next
// supersedes.
func (s *Session) enqueueLocal(frame []byte) {
	if err := s.enqueue(frame); err != nil {
		slog.Warn("adapterhost: dropping an event frame, session queue full", "scope", "adapterhost")
	}
}

// enqueueResponse blocks until there is room or the session closes: a dropped response strands its
// request.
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

// Close stops this session's writer and cancels every running op (ctx); idempotent.
func (s *Session) Close() {
	s.closeOnce.Do(func() {
		close(s.done)
		s.cancel()
	})
}
