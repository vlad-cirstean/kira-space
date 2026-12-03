package gitsession

import (
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
)

// subscriber coalesces per-connection delivery: note() never blocks or allocates (ORs a flag under a small
// mutex, non-blocking wake) and one goroutine per subscriber delivers at most once per signal kind.
// Coalescing lives in the flags, so a burst never queues N deliveries and a stuck client gets one
// repo.changed when unstuck.
type subscriber struct {
	repoID string
	// deliver ends in a connection's emit, which can itself block on a full send
	// buffer behind a wedged socket — precisely why it only ever runs on this subscriber's own
	// goroutine, never on the watcher's.
	deliver func(Event)

	mu       sync.Mutex
	refs     bool
	worktree bool
	crs      bool

	wake chan struct{} // capacity 1: a pending wake, never more.
	done chan struct{}
}

func newSubscriber(repoID string, deliver func(Event)) *subscriber {
	s := &subscriber{
		repoID:  repoID,
		deliver: deliver,
		wake:    make(chan struct{}, 1),
		done:    make(chan struct{}),
	}
	go s.run()
	return s
}

// note is called from the watcher's own goroutine (RepoEntry.note) — it must never block.
func (s *subscriber) note(sig gitclient.Signal) {
	s.mu.Lock()
	switch sig {
	case gitclient.SignalRefsChanged:
		s.refs = true
	case gitclient.SignalWorktreeChanged:
		s.worktree = true
	case SignalChangeRequestsChanged:
		s.crs = true
	}
	s.mu.Unlock()

	select {
	case s.wake <- struct{}{}:
	default: // already woken; the pending flags just set above will be seen on that wake.
	}
}

func (s *subscriber) run() {
	for {
		select {
		case <-s.wake:
			s.mu.Lock()
			refs, worktree, crs := s.refs, s.worktree, s.crs
			s.refs, s.worktree, s.crs = false, false, false
			s.mu.Unlock()

			// Refs first, matching upstream's own ordering when both fire together.
			if refs {
				s.deliver(Event{RepoID: s.repoID, Kind: string(gitclient.SignalRefsChanged)})
			}
			if worktree {
				s.deliver(Event{RepoID: s.repoID, Kind: string(gitclient.SignalWorktreeChanged)})
			}
			if crs {
				s.deliver(Event{RepoID: s.repoID, Kind: string(SignalChangeRequestsChanged)})
			}
		case <-s.done:
			return
		}
	}
}

func (s *subscriber) close() {
	close(s.done)
}
