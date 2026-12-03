package adapters

import (
	"context"
	"errors"
	"sync"
)

// ErrConnSetClosed is Get's own error once CloseAll has run (finding F3): a "not connected" state
// for whatever key was asked for, distinct from a real dial failure.
var ErrConnSetClosed = errors.New("adapters: connection set is closed")

// This file hoists the LRU pool with single-flight dial postgres/mysqlfamily/redis's own client.go
// each implemented verbatim (ported adapter to adapter): one entry per key, capped at Max, evicting
// the least-recently-used non-Primary entry to make room, with concurrent Get calls for the same
// not-yet-open key waiting on one shared dial rather than each starting (and leaking) their own.

// connSetDialInFlight is one in-progress Get dial for a key — done closes once the attempt
// finishes, success or failure. A waiter never reads this dial's own outcome directly: it re-runs
// Get's own loop once done closes, which re-checks the conns map (present if this dial succeeded)
// and otherwise falls through to dialing the key itself.
type connSetDialInFlight struct {
	done chan struct{}
}

// ConnSetOptions configures a ConnSet. Dial and Close are the only dialect-specific pieces —
// everything else (the LRU pool, the single-flight dial) is shared.
type ConnSetOptions[K comparable, C any] struct {
	// Dial opens a fresh entry for key. Called with no lock held — a real network round trip.
	Dial func(ctx context.Context, key K) (C, error)
	// Close releases an entry evicted by Get or returned by CloseAll. Called with no lock held.
	Close func(ctx context.Context, entry C)
	// Max is the most entries ConnSet keeps open at once.
	Max int
	// Primary is the key Get's own eviction never selects as a victim.
	Primary K
}

// ConnSet generalizes client.ts's ClientSet over key and entry type. Not called a pool: a pool cannot say
// which physical connection ran a query, which pg_cancel_backend needs.
type ConnSet[K comparable, C any] struct {
	opts ConnSetOptions[K, C]

	mu sync.Mutex
	// Set once by CloseAll: Get refuses new dials, and an in-flight dial closes its own entry instead of storing it.
	closed  bool
	conns   map[K]C
	lru     []K
	dialing map[K]*connSetDialInFlight
}

// NewConnSet constructs a ConnSet from opts.
func NewConnSet[K comparable, C any](opts ConnSetOptions[K, C]) *ConnSet[K, C] {
	return &ConnSet[K, C]{
		opts:    opts,
		conns:   make(map[K]C),
		dialing: make(map[K]*connSetDialInFlight),
	}
}

// Get returns key's entry, opening one via Dial if none exists yet and evicting the
// least-recently-used non-Primary entry first if the set is full.
func (s *ConnSet[K, C]) Get(ctx context.Context, key K) (C, error) {
	for {
		s.mu.Lock()
		if s.closed {
			s.mu.Unlock()
			var zero C
			return zero, ErrConnSetClosed
		}
		if existing, ok := s.conns[key]; ok {
			s.touchLocked(key)
			s.mu.Unlock()
			return existing, nil
		}
		if inFlight, ok := s.dialing[key]; ok {
			s.mu.Unlock()
			select {
			case <-inFlight.done:
				// Re-check from the top: the finished dial may have been this key's or failed.
				continue
			case <-ctx.Done():
				var zero C
				return zero, ctx.Err()
			}
		}
		// This goroutine is now the one dialing key — every concurrent caller for the same key takes
		// the branch above instead, until waiter.done closes.
		waiter := &connSetDialInFlight{done: make(chan struct{})}
		s.dialing[key] = waiter
		var victim C
		var hasVictim bool
		// In-flight dials count against Max, or concurrent first opens could all pass and exceed it.
		if len(s.conns)+len(s.dialing) > s.opts.Max {
			victim, hasVictim = s.detachLRULocked()
		}
		s.mu.Unlock()

		if hasVictim {
			s.opts.Close(ctx, victim)
		}

		entry, err := s.opts.Dial(ctx, key)

		s.mu.Lock()
		delete(s.dialing, key)
		closedNow := s.closed
		if err == nil && !closedNow {
			s.conns[key] = entry
			s.touchLocked(key)
		}
		s.mu.Unlock()

		close(waiter.done)

		if err == nil && closedNow {
			// CloseAll's snapshot excluded this in-flight entry, so close it here and report not connected.
			s.opts.Close(ctx, entry)
			var zero C
			return zero, ErrConnSetClosed
		}
		return entry, err
	}
}

// Current returns key's live entry without dialing; ok is false when never opened, evicted or closed.
// Callers re-check against it after locking: an LRU eviction Close can race the entry lock.
func (s *ConnSet[K, C]) Current(key K) (entry C, ok bool) {
	s.mu.Lock()
	defer s.mu.Unlock()
	entry, ok = s.conns[key]
	return entry, ok
}

func (s *ConnSet[K, C]) touchLocked(key K) {
	for i, k := range s.lru {
		if k == key {
			s.lru = append(s.lru[:i], s.lru[i+1:]...)
			break
		}
	}
	s.lru = append(s.lru, key)
}

// detachLRULocked removes the least-recently-used non-Primary entry under mu and returns it for the caller
// to Close after unlocking. hasVictim is false when all are Primary.
func (s *ConnSet[K, C]) detachLRULocked() (victim C, hasVictim bool) {
	var victimKey K
	for _, k := range s.lru {
		if k != s.opts.Primary {
			victimKey = k
			hasVictim = true
			break
		}
	}
	if !hasVictim {
		return victim, false
	}
	victim = s.conns[victimKey]
	delete(s.conns, victimKey)
	for i, k := range s.lru {
		if k == victimKey {
			s.lru = append(s.lru[:i], s.lru[i+1:]...)
			break
		}
	}
	return victim, true
}

// Drop removes key's entry when it is still entry and closes it — for an entry found unusable (a
// dead connection) rather than evicted. A no-op when key already maps to something else.
func (s *ConnSet[K, C]) Drop(ctx context.Context, key K, entry C) {
	s.mu.Lock()
	current, ok := s.conns[key]
	if !ok || any(current) != any(entry) {
		s.mu.Unlock()
		return
	}
	delete(s.conns, key)
	for i, k := range s.lru {
		if k == key {
			s.lru = append(s.lru[:i], s.lru[i+1:]...)
			break
		}
	}
	s.mu.Unlock()
	s.opts.Close(ctx, current)
}

// CloseAll closes every open entry, releasing mu before any of them (P2 R2 — see Get's own eviction
// comment: the same reasoning applies to shutdown, not just eviction).
func (s *ConnSet[K, C]) CloseAll(ctx context.Context) {
	s.mu.Lock()
	s.closed = true
	all := make([]C, 0, len(s.conns))
	for _, e := range s.conns {
		all = append(all, e)
	}
	s.conns = make(map[K]C)
	s.lru = nil
	s.mu.Unlock()

	for _, e := range all {
		s.opts.Close(ctx, e)
	}
}
