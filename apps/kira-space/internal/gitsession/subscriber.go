package gitsession

import (
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
)

// subscriber coalesces per-connection delivery: note() never blocks; one goroutine delivers once
// per signal kind.
type subscriber struct {
	repoID string
	// deliver ends in a connection's emit, which can block behind a wedged socket, so it runs only
	// on this subscriber's goroutine.
	deliver func(Event)

	mu       sync.Mutex
	refs     bool
	worktree bool
	crs      bool

	wake chan struct{}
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

// note is called from the watcher's goroutine and must never block.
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
	default:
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
