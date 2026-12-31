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

// roundRobin holds the queues that take turns, one chunk each.
type roundRobin struct {
	queues map[bulkKey]*bulkQueue
	ring   []bulkKey
	next   int
}

func (r *roundRobin) empty() bool { return len(r.ring) == 0 }

func (r *roundRobin) queued(key bulkKey) int {
	if q := r.queues[key]; q != nil {
		return q.bytes
	}
	return 0
}

func (r *roundRobin) add(key bulkKey, m message) {
	q := r.queues[key]
	if q == nil {
		if r.queues == nil {
			r.queues = map[bulkKey]*bulkQueue{}
		}
		q = &bulkQueue{}
		r.queues[key] = q
		r.ring = append(r.ring, key)
	}
	q.msgs = append(q.msgs, m)
	q.bytes += len(m.payload)
}

// take cuts the next chunk; the set must not be empty.
func (r *roundRobin) take() Frame {
	r.next %= len(r.ring)
	key := r.ring[r.next]
	q := r.queues[key]
	m := &q.msgs[0]
	n := min(len(m.payload), MaxChunk)
	f := Frame{Lane: m.lane, ID: m.id, More: n < len(m.payload), Payload: m.payload[:n]}
	m.payload = m.payload[n:]
	q.bytes -= n
	if len(m.payload) == 0 {
		q.msgs = q.msgs[1:]
	}
	if len(q.msgs) == 0 {
		delete(r.queues, key)
		r.ring = append(r.ring[:r.next], r.ring[r.next+1:]...)
	} else {
		r.next++
	}
	return f
}

// Writer owns one end's output. Before each frame it takes from the main queue (control, events,
// host, in order), then one chunk from the bulk queues round-robin.
type Writer struct {
	mu   sync.Mutex
	cond *sync.Cond

	main      []Frame
	mainBytes int
	bulk      roundRobin

	closing bool
	broken  bool
	fail    func(error)
	done    chan struct{}
}

// NewWriter starts writing to out; it calls fail once if out breaks.
func NewWriter(out io.Writer, fail func(error)) *Writer {
	w := &Writer{fail: fail, done: make(chan struct{})}
	w.cond = sync.NewCond(&w.mu)
	go w.run(out)
	return w
}

// Send queues a message in order with everything else in the main queue.
func (w *Writer) Send(lane Lane, id uint64, payload []byte) error {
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

// SendBulk queues a message on lane behind the earlier bulk ones of (queue, id): a stream's close
// goes on the control lane behind the stream's data. With wait set it blocks while that queue is
// full, until abandoned reports true.
func (w *Writer) SendBulk(queue, lane Lane, id uint64, payload []byte, wait bool, abandoned func() bool) error {
	key := bulkKey{queue, id}
	w.mu.Lock()
	defer w.mu.Unlock()
	for wait && w.bulk.queued(key) >= streamQueueBytes && !w.stoppedLocked() && !abandoned() {
		w.cond.Wait()
	}
	if w.stoppedLocked() || (abandoned != nil && abandoned()) {
		return errClosed
	}
	w.bulk.add(key, message{lane: lane, id: id, payload: payload})
	w.cond.Broadcast()
	return nil
}

// Wake re-checks blocked senders after something they wait on changed.
func (w *Writer) Wake() {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.cond.Broadcast()
}

func (w *Writer) stoppedLocked() bool { return w.closing || w.broken }

// Close lets the queues drain, then stops; Done closes when the last frame left.
func (w *Writer) Close() {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.closing = true
	w.cond.Broadcast()
}

// Done closes once the writer stopped.
func (w *Writer) Done() <-chan struct{} { return w.done }

func (w *Writer) run(out io.Writer) {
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
			w.main, w.bulk = nil, roundRobin{}
			w.cond.Broadcast()
			w.mu.Unlock()
			w.fail(fmt.Errorf("sidecar: write: %w", err))
			return
		}
	}
}

// take blocks for the next frame; false once closing and drained.
func (w *Writer) take() (Frame, bool) {
	w.mu.Lock()
	defer w.mu.Unlock()
	for len(w.main) == 0 && w.bulk.empty() {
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
	return w.bulk.take(), true
}
