package notify

import (
	"sync"
	"sync/atomic"
)

// OrderedEmitter guards Emitter[T] against stale snapshots: take NextSeq under the lock, build the
// snapshot, unlock, then Emit(seq, v).
type OrderedEmitter[T any] struct {
	emitter     Emitter[T]
	seq         atomic.Uint64
	lastEmitted atomic.Uint64
	// A subscriber that did call back in would need a mailbox-plus-delivery-goroutine shape
	// instead.
	emitMu sync.Mutex
}

func (e *OrderedEmitter[T]) Subscribe(fn func(T)) (unsubscribe func()) {
	return e.emitter.Subscribe(fn)
}

func (e *OrderedEmitter[T]) NextSeq() uint64 {
	return e.seq.Add(1)
}

// Emit publishes v unless a later seq already went out; emitMu holds check and delivery together,
// so a stale value never delivers last.
func (e *OrderedEmitter[T]) Emit(seq uint64, v T) {
	e.emitMu.Lock()
	defer e.emitMu.Unlock()
	if seq <= e.lastEmitted.Load() {
		return // superseded — a value reflecting this state and more already went out
	}
	e.lastEmitted.Store(seq)
	e.emitter.Emit(v)
}

// PendingQueue is a FIFO of pending, id-keyed entries — dbmcp.ApprovalBroker's queue/byID pair and
// gitcred.Relay's own.
type PendingQueue[R any] struct {
	order []string
	byID  map[string]R
}

func NewPendingQueue[R any]() *PendingQueue[R] {
	return &PendingQueue[R]{byID: map[string]R{}}
}

// Len reports how many entries are queued — dbmcp's maxPendingApprovals/gitcred's maxQueueLen own
// cap check.
func (q *PendingQueue[R]) Len() int { return len(q.order) }

func (q *PendingQueue[R]) Add(id string, entry R) {
	q.byID[id] = entry
	q.order = append(q.order, id)
}

// Remove drops id and returns its entry, reporting presence: a get-and-delete, since no caller
// peeks without removing.
func (q *PendingQueue[R]) Remove(id string) (R, bool) {
	entry, ok := q.byID[id]
	if !ok {
		return entry, false
	}
	delete(q.byID, id)
	for i, oid := range q.order {
		if oid == id {
			q.order = append(q.order[:i], q.order[i+1:]...)
			break
		}
	}
	return entry, true
}

// Snapshot returns every entry in FIFO order as a fresh copy, safe to range over and to Remove from
// mid-iteration.
func (q *PendingQueue[R]) Snapshot() []R {
	out := make([]R, 0, len(q.order))
	for _, id := range q.order {
		out = append(out, q.byID[id])
	}
	return out
}

// Clear empties the queue and returns every entry in FIFO order, for AbandonAll's and Shutdown's
// resolve-everything step.
func (q *PendingQueue[R]) Clear() []R {
	out := q.Snapshot()
	q.order = nil
	q.byID = map[string]R{}
	return out
}
