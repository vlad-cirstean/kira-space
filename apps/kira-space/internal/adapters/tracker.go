package adapters

import (
	"context"
	"sync"
)

// QueryTracker tracks in-flight opIDs and their per-engine running-query identity Q.
type QueryTracker[Q comparable] struct {
	mu sync.Mutex
	// inFlight counts query.go/console.go's own adapters.RunWithAbortRace background goroutines
	// still touching a connection. Disconnect must not close a connection out from under one of
	// these goroutines.
	inFlight sync.WaitGroup
	// draining is set for the duration of Drain's own inFlight.Wait(): sync.WaitGroup requires
	// every Add(1) that could race a Wait() to happen-before it, which TrackerFor's own Add could
	// not guarantee against a concurrent Drain. Add now runs under the same lock this flag is
	// checked under, and a registration attempt made while draining is refused outright (a no-op
	// release) rather than risk that misuse — Disconnect already means no new op should be
	// starting on this connection anyway.
	draining    bool
	runningByOp map[string]Q
}

// TrackerFor registers q as opID's own running query and hands back its release, called once the
// statement settles. The identity check in the release closure is what makes a multi-statement op
// (mutate's insert, console's "Run all") correct: a later query for the same opID must not have its
// own registration erased by an earlier one's stale release.
func (t *QueryTracker[Q]) TrackerFor(opID string) func(q Q) (release func()) {
	return func(q Q) func() {
		t.mu.Lock()
		if t.draining {
			t.mu.Unlock()
			return func() {}
		}
		if t.runningByOp == nil {
			t.runningByOp = make(map[string]Q)
		}
		t.runningByOp[opID] = q
		t.inFlight.Add(1)
		t.mu.Unlock()
		return func() {
			defer t.inFlight.Done()
			t.mu.Lock()
			if t.runningByOp[opID] == q {
				delete(t.runningByOp, opID)
			}
			t.mu.Unlock()
		}
	}
}

// PopRunning returns and removes opID's running query in one locked step, so a racing release cannot delete
// a later registration.
func (t *QueryTracker[Q]) PopRunning(opID string) (q Q, ok bool) {
	return t.PopRunningWith(opID, nil)
}

// PopRunningWith also runs onPop under the lock; a release takes the same lock, so a pending cancel
// registered by onPop is visible before the connection releases.
func (t *QueryTracker[Q]) PopRunningWith(opID string, onPop func(Q)) (q Q, ok bool) {
	t.mu.Lock()
	defer t.mu.Unlock()
	q, ok = t.runningByOp[opID]
	delete(t.runningByOp, opID)
	if ok && onPop != nil {
		onPop(q)
	}
	return q, ok
}

// Snapshot copies all running opIDs without removing them; Disconnect cancels each before Drain.
func (t *QueryTracker[Q]) Snapshot() []string {
	t.mu.Lock()
	defer t.mu.Unlock()
	opIDs := make([]string, 0, len(t.runningByOp))
	for opID := range t.runningByOp {
		opIDs = append(opIDs, opID)
	}
	return opIDs
}

// Drain is Disconnect's own cleanup chain: refuse any new registration (draining), wait for every
// still-in-flight query's own release to run (see inFlight's own doc comment), then clear the map
// and reopen the tracker for a future reconnect on the same adapter instance. Bounded by ctx:
// nothing cancels a running query on its own — Disconnect's own Snapshot-then-cancel step above
// is what makes inFlight.Wait() return promptly in practice. Without a bound here, Disconnect (and
// a reconnect's own call to it) blocked the whole bridge call for as long as the longest
// still-running query, even though the UI already reported "disconnected".
func (t *QueryTracker[Q]) Drain(ctx context.Context) {
	t.mu.Lock()
	t.draining = true
	t.mu.Unlock()

	done := make(chan struct{})
	go func() {
		t.inFlight.Wait()
		t.mu.Lock()
		t.runningByOp = nil
		t.draining = false
		t.mu.Unlock()
		close(done)
	}()

	select {
	case <-done:
	case <-ctx.Done():
	}
}
