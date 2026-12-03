package adapters

import (
	"context"
	"sync"
)

// QueryTracker tracks in-flight opIDs and their per-engine running-query identity Q.
type QueryTracker[Q comparable] struct {
	mu sync.Mutex
	// inFlight counts RunWithAbortRace goroutines touching a connection, which Disconnect must not
	// close.
	inFlight sync.WaitGroup
	// draining is held for Drain's Wait: Add runs under the lock and is refused meanwhile, as
	// WaitGroup needs.
	draining    bool
	runningByOp map[string]Q
}

// TrackerFor registers q as opID's running query and returns its release, identity-checked against
// stale ones.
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

// PopRunning removes and returns opID's running query in one locked step, beating racing releases.
func (t *QueryTracker[Q]) PopRunning(opID string) (q Q, ok bool) {
	return t.PopRunningWith(opID, nil)
}

// PopRunningWith also runs onPop under the lock, making its pending cancel visible before release.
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

// Drain refuses registrations, waits for releases, clears the map, and reopens; ctx bounds it.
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
