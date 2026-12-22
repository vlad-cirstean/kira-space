package sidecar

import (
	"errors"
	"fmt"
	"io"
	"sync"
)

const (
	// streamQueueBytes is where a stream's Send blocks, as a full socket does.
	streamQueueBytes = 4 << 20
	// mainQueueBytes bounds control, event and host frames while the peer stalls.
	mainQueueBytes = 16 << 20
)

var errClosed = errors.New("sidecar: connection closed")

// message is one (lane, id) message, or its not yet written rest.
type message struct {
	lane    Lane
	id      uint64
	payload []byte
}

type bulkKey struct {
	lane Lane
	id   uint64
}

type bulkQueue struct {
	msgs  []message
	bytes int
}

// writer owns the output. Before each frame it takes from the main queue (control, events, host, in
// order), then one chunk from the bulk queues round-robin.
type writer struct {
	mu   sync.Mutex
	cond *sync.Cond

	main      []Frame
	mainBytes int
	bulk      map[bulkKey]*bulkQueue
	ring      []bulkKey
	next      int

	closing bool
	broken  bool
	fail    func(error)
	done    chan struct{}
}

// newWriter calls fail once if out breaks.
func newWriter(out io.Writer, fail func(error)) *writer {
	w := &writer{bulk: map[bulkKey]*bulkQueue{}, fail: fail, done: make(chan struct{})}
	w.cond = sync.NewCond(&w.mu)
	go w.run(out)
	return w
}

// send queues a message in order with everything else in the main queue.
func (w *writer) send(lane Lane, id uint64, payload []byte) error {
	w.mu.Lock()
	defer w.mu.Unlock()
	for w.mainBytes >= mainQueueBytes && !w.stoppedLocked() {
		w.cond.Wait()
	}
	if w.stoppedLocked() {
		return errClosed
	}
	for first := true; first || len(payload) > 0; first = false {
		n := min(len(payload), MaxChunk)
		w.main = append(w.main, Frame{Lane: lane, ID: id, More: n < len(payload), Payload: payload[:n]})
		w.mainBytes += n
		payload = payload[n:]
	}
	w.cond.Broadcast()
	return nil
}

// sendBulk queues a message behind key's earlier ones. With wait set it blocks while key's queue is
// full, until abandoned reports true.
func (w *writer) sendBulk(key bulkKey, lane Lane, id uint64, payload []byte, wait bool, abandoned func() bool) error {
	w.mu.Lock()
	defer w.mu.Unlock()
	for wait && w.queuedLocked(key) >= streamQueueBytes && !w.stoppedLocked() && !abandoned() {
		w.cond.Wait()
	}
	if w.stoppedLocked() || (abandoned != nil && abandoned()) {
		return errClosed
	}
	q := w.bulk[key]
	if q == nil {
		q = &bulkQueue{}
		w.bulk[key] = q
		w.ring = append(w.ring, key)
	}
	q.msgs = append(q.msgs, message{lane: lane, id: id, payload: payload})
	q.bytes += len(payload)
	w.cond.Broadcast()
	return nil
}

// wake re-checks blocked senders after something they wait on changed.
func (w *writer) wake() {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.cond.Broadcast()
}

func (w *writer) queuedLocked(key bulkKey) int {
	if q := w.bulk[key]; q != nil {
		return q.bytes
	}
	return 0
}

func (w *writer) stoppedLocked() bool { return w.closing || w.broken }

// close lets the queues drain, then stops; done is closed when the last frame left.
func (w *writer) close() {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.closing = true
	w.cond.Broadcast()
}

func (w *writer) run(out io.Writer) {
	defer close(w.done)
	var buf []byte
	for {
		f, ok := w.take()
		if !ok {
			return
		}
		var err error
		buf, err = AppendFrame(buf[:0], f)
		if err == nil {
			_, err = out.Write(buf)
		}
		if err != nil {
			w.mu.Lock()
			w.broken = true
			w.main, w.bulk, w.ring = nil, map[bulkKey]*bulkQueue{}, nil
			w.cond.Broadcast()
			w.mu.Unlock()
			w.fail(fmt.Errorf("sidecar: write: %w", err))
			return
		}
	}
}

// take blocks for the next frame; false once closing and drained.
func (w *writer) take() (Frame, bool) {
	w.mu.Lock()
	defer w.mu.Unlock()
	for len(w.main) == 0 && len(w.ring) == 0 {
		if w.closing {
			return Frame{}, false
		}
		w.cond.Wait()
	}
	defer w.cond.Broadcast()
	if len(w.main) > 0 {
		f := w.main[0]
		w.main[0] = Frame{}
		w.main = w.main[1:]
		w.mainBytes -= len(f.Payload)
		return f, true
	}
	w.next %= len(w.ring)
	key := w.ring[w.next]
	q := w.bulk[key]
	m := &q.msgs[0]
	n := min(len(m.payload), MaxChunk)
	f := Frame{Lane: m.lane, ID: m.id, More: n < len(m.payload), Payload: m.payload[:n]}
	m.payload = m.payload[n:]
	q.bytes -= n
	if len(m.payload) == 0 {
		q.msgs = q.msgs[1:]
	}
	if len(q.msgs) == 0 {
		delete(w.bulk, key)
		w.ring = append(w.ring[:w.next], w.ring[w.next+1:]...)
	} else {
		w.next++
	}
	return f, true
}
