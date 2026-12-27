// Package codeworkspace is the read-only surface over an imported repository: listing, reading,
// diffs and search, validating every path crossing it.
package codeworkspace

import (
	"context"
	"errors"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/catfile"
)

// ErrSessionClosed marks an operation on a closed Session; without it catfileSession would spawn
// unreachable cat-file processes and BeginSearch an uncancellable search.
var ErrSessionClosed = errors.New("codeworkspace: session is closed")

// Session is one open repository's read context: root, repo id, runner, gitPath and a shared
// catfile session.
type Session struct {
	RepoID  string // the app's handle, not gitclient's RepoID
	Root    string
	Runner  gitclient.Runner
	GitPath string

	mu      sync.Mutex
	catfile *catfile.Session
	closed  bool

	// searchCancel holds the one in-flight search; beginSearch cancels the previous one.
	searchCancel context.CancelFunc
	// findCancel holds the one in-flight name find; BeginFind cancels the previous one.
	findCancel context.CancelFunc

	closeOnce sync.Once
}

// Registry holds one Session per open code_repos.id.
type Registry struct {
	mu       sync.Mutex
	sessions map[string]*Session
}

func NewRegistry() *Registry {
	return &Registry{sessions: map[string]*Session{}}
}

// Open returns repoID's session, reused while Root and GitPath are unchanged; a change closes the
// stale one so a git.path edit applies next call.
func (r *Registry) Open(repoID, root string, runner gitclient.Runner, gitPath string) *Session {
	r.mu.Lock()
	existing, ok := r.sessions[repoID]
	if ok && existing.Root == root && existing.GitPath == gitPath {
		r.mu.Unlock()
		return existing
	}
	s := &Session{RepoID: repoID, Root: root, Runner: runner, GitPath: gitPath}
	r.sessions[repoID] = s
	r.mu.Unlock()

	// Close outside the lock: it waits on an in-flight cat-file read.
	if ok {
		existing.Close()
	}
	return s
}

// Peek returns repoID's live session or nil; CancelSearch uses it so stopping never creates a
// session.
func (r *Registry) Peek(repoID string) *Session {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.sessions[repoID]
}

// Close stops repoID's session and drops its map entry.
func (r *Registry) Close(repoID string) {
	r.mu.Lock()
	s, ok := r.sessions[repoID]
	delete(r.sessions, repoID)
	r.mu.Unlock()
	if ok {
		s.Close()
	}
}

// CloseAll stops every open session at process teardown (app wiring, beside repositories.Close()).
func (r *Registry) CloseAll() {
	r.mu.Lock()
	sessions := make([]*Session, 0, len(r.sessions))
	for _, s := range r.sessions {
		sessions = append(sessions, s)
	}
	r.sessions = map[string]*Session{}
	r.mu.Unlock()
	for _, s := range sessions {
		s.Close()
	}
}

// catfileSession builds this session's catfile.Session lazily; a workspace without a diff tab skips
// two processes.
func (s *Session) catfileSession() (*catfile.Session, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.closed {
		return nil, ErrSessionClosed
	}
	if s.catfile == nil {
		s.catfile = catfile.NewSession(catfile.Deps{Runner: s.Runner, GitPath: s.GitPath, Dir: s.Root}, MaxReadBytes)
	}
	return s.catfile, nil
}

// Close stops the catfile session and any search, idempotently; the closed mark stops racing
// callers reviving it.
func (s *Session) Close() {
	s.closeOnce.Do(func() {
		s.mu.Lock()
		s.closed = true
		searchCancel, findCancel := s.searchCancel, s.findCancel
		cf := s.catfile
		s.catfile = nil
		s.searchCancel, s.findCancel = nil, nil
		s.mu.Unlock()

		if searchCancel != nil {
			searchCancel()
		}
		if findCancel != nil {
			findCancel()
		}
		if cf != nil {
			cf.Close()
		}
	})
}

// begin cancels the context held in slot and returns a new one derived from parent, stored in
// slot; a closed session returns it already cancelled.
func (s *Session) begin(slot *context.CancelFunc, parent context.Context) context.Context {
	s.mu.Lock()
	defer s.mu.Unlock()
	if *slot != nil {
		(*slot)()
	}
	ctx, cancel := context.WithCancel(parent)
	if s.closed {
		cancel()
		return ctx
	}
	*slot = cancel
	return ctx
}

// BeginSearch cancels the previous search and returns the new one's context; only CancelSearch or
// Close end it.
func (s *Session) BeginSearch() context.Context {
	return s.begin(&s.searchCancel, context.Background())
}

// BeginFind cancels the previous name find and returns the new one's context, bound to ctx.
func (s *Session) BeginFind(ctx context.Context) context.Context {
	return s.begin(&s.findCancel, ctx)
}

// CancelSearch stops this workspace's in-flight search, if any; it takes no search id.
func (s *Session) CancelSearch() {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.searchCancel != nil {
		s.searchCancel()
		s.searchCancel = nil
	}
}
