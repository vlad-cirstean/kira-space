package adapterhost

import (
	"testing"
	"time"
)

// fakeConn is a StreamSession that records every frame handed to Send.
type fakeConn struct {
	sent chan []byte
}

func newFakeConn() *fakeConn { return &fakeConn{sent: make(chan []byte, 16)} }

func (c *fakeConn) Send(frame []byte) error {
	c.sent <- frame
	return nil
}
func (c *fakeConn) Receive() ([]byte, error) { select {} }

// enqueue reports ErrStreamFull once both the frame-count and byte bounds are exhausted.
func TestSession_Enqueue_ReportsStreamFullOnceQueueSaturated(t *testing.T) {
	conn := &blockingConn{}
	s := newSession(conn)
	defer s.Close()

	// The writer pulls one frame and blocks forever in blockingConn.Send, so the buffer fills from the
	// rest.
	sawFull := false
	for i := 0; i < sessionQueueFrames*3; i++ {
		if err := s.enqueue([]byte("x")); err != nil {
			sawFull = true
			break
		}
	}
	if !sawFull {
		t.Fatal("expected the queue to report full once saturated")
	}
}

type blockingConn struct{}

func (blockingConn) Send(frame []byte) error  { select {} }
func (blockingConn) Receive() ([]byte, error) { select {} }

// enqueueResponse must never drop a response on a full queue (the pending request has no timeout); it
// blocks, and unblocks on close.
func TestSession_EnqueueResponse_BlocksInsteadOfDroppingUntilRoomOrClose(t *testing.T) {
	conn := &blockingConn{}
	s := newSession(conn)

	// Seed one frame and wait so the writer's one-time pull cannot free a slot under the saturating loop.
	if err := s.enqueue([]byte("seed")); err != nil {
		t.Fatalf("setup: seed enqueue: %v", err)
	}
	time.Sleep(20 * time.Millisecond)

	for i := 0; i < sessionQueueFrames; i++ {
		if err := s.enqueue([]byte("x")); err != nil {
			t.Fatalf("setup: enqueue %d: %v", i, err)
		}
	}
	if err := s.enqueue([]byte("y")); err == nil {
		t.Fatal("setup: expected the queue to already be full")
	}

	done := make(chan struct{})
	go func() {
		s.enqueueResponse([]byte("response"))
		close(done)
	}()

	select {
	case <-done:
		t.Fatal("enqueueResponse returned immediately on a full queue, want it to block for room")
	case <-time.After(50 * time.Millisecond):
	}

	s.Close()
	select {
	case <-done:
	case <-time.After(time.Second):
		t.Fatal("enqueueResponse never returned after the session closed")
	}
}

// enqueueResponse must block at the byte budget (32 MiB), not only the frame budget (64): a few large pages
// hit bytes first, and it only selected on the channel.
func TestSession_EnqueueResponse_BlocksOnByteBudgetEvenWithFrameSlotsFree(t *testing.T) {
	conn := &blockingConn{}
	s := newSession(conn)

	// Seed-then-sleep so the writer's permanent pull cannot free byte budget under this test.
	if err := s.enqueue([]byte("seed")); err != nil {
		t.Fatalf("setup: seed enqueue: %v", err)
	}
	time.Sleep(20 * time.Millisecond)

	// Two 16 MiB frames reach exactly the 32 MiB byte budget while leaving 62 of 64 frame slots
	// free — the frame-count budget alone would wave this straight through.
	half := make([]byte, sessionQueueBytes/2)
	if err := s.enqueue(half); err != nil {
		t.Fatalf("setup: enqueue half 1: %v", err)
	}
	if err := s.enqueue(half); err != nil {
		t.Fatalf("setup: enqueue half 2: %v", err)
	}
	if got := s.queuedBytes.Load(); got != sessionQueueBytes {
		t.Fatalf("setup: queuedBytes = %d, want exactly sessionQueueBytes (%d)", got, sessionQueueBytes)
	}

	done := make(chan struct{})
	go func() {
		s.enqueueResponse([]byte("response"))
		close(done)
	}()

	select {
	case <-done:
		t.Fatal("enqueueResponse returned immediately with the byte budget exhausted but frame slots free")
	case <-time.After(50 * time.Millisecond):
	}

	s.Close()
	select {
	case <-done:
	case <-time.After(time.Second):
		t.Fatal("enqueueResponse never returned after the session closed")
	}
}
