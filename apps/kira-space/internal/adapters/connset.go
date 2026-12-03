package adapters

import (
	"context"
	"errors"
	"sync"
)

// ErrConnSetClosed is Get's error once CloseAll has run, distinct from a dial failure.
var ErrConnSetClosed = errors.New("adapters: connection set is closed")

// connSetDialInFlight is one in-progress dial; waiters re-run Get's loop after done closes.
type connSetDialInFlight struct {
	done chan struct{}
}

// ConnSetOptions configures a ConnSet; Dial and Close are its only dialect-specific parts.
type ConnSetOptions[K comparable, C any] struct {
	// Dial opens a fresh entry for key, with no lock held.
	Dial func(ctx context.Context, key K) (C, error)
	// Close releases an entry evicted by Get or returned by CloseAll; no lock held.
	Close func(ctx context.Context, entry C)
	// Max is the most entries ConnSet keeps open at once.
	Max int
	// Primary is the key Get's own eviction never selects as a victim.
	Primary K
}

// ConnSet is a single-flight LRU set, one connection per key; a pool cannot serve
// pg_cancel_backend.
type ConnSet[K comparable, C any] struct {
	opts ConnSetOptions[K, C]

	mu sync.Mutex
	// Set by CloseAll: Get refuses new dials, and in-flight dials close their own entry.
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

// Get returns key's entry, dialing if absent and evicting the least-recently-used non-Primary entry
// when full.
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
		// This goroutine now dials key; concurrent callers for it wait until waiter.done closes.
		waiter := &connSetDialInFlight{done: make(chan struct{})}
		s.dialing[key] = waiter
		var victim C
		var hasVictim bool
		// In-flight dials count against Max, or concurrent first opens could exceed it.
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
			// CloseAll's snapshot excluded this in-flight entry: close it here, report not
			// connected.
			s.opts.Close(ctx, entry)
			var zero C
			return zero, ErrConnSetClosed
		}
		return entry, err
	}
}

// Current returns key's live entry without dialing; ok is false if never opened, evicted or closed.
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

// detachLRULocked removes the LRU non-Primary entry for the caller to Close unlocked.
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

// Drop removes and closes key's entry if it is still entry, for an unusable one.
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

// CloseAll closes every open entry after releasing mu, as eviction does.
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
