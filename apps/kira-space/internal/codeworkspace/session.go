// Package codeworkspace is the read-only surface over an imported repository: listing, reading, diffs and
// search, validating every path crossing the boundary. Never imports internal/bridge.
package codeworkspace

import (
	"context"
	"errors"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/catfile"
)

// ErrSessionClosed: an operation on a Session after Close. Without it, catfileSession would spawn cat-file
// processes no registry can reach, and BeginSearch would hand out an uncancellable search.
var ErrSessionClosed = errors.New("codeworkspace: session is closed")

// Session is one open repository's read context: root, the app's repo id (code_repos.id, distinct from gitclient's RepoID), the runner/gitPath pair
// every git call needs, and the catfile session a diff view cannot rebuild per request.
type Session struct {
	RepoID  string // code_repos.id — the app's own handle, not gitclient's RepoID.
	Root    string
	Runner  gitclient.Runner
	GitPath string

	mu      sync.Mutex
	catfile *catfile.Session
	closed  bool

	// searchCancel is the one-in-flight-per-workspace state (C7): beginSearch cancels the previous search under the same mutex as every other field.
	searchCancel context.CancelFunc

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

// Open returns repoID's session, reused while Root and GitPath are unchanged (rebuilding two cat-file processes per request is costly).
// A change closes the stale session and builds a fresh one, so a git.path edit applies on the next call.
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

// Peek returns repoID's live session or nil. CancelSearch uses it: stopping a search must not create a session as Open's fallback would,
// nor depend on git being reachable.
func (r *Registry) Peek(repoID string) *Session {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.sessions[repoID]
}

// Close stops repoID's session (if any) and drops the map entry; called by RemoveRepo and CloseWorkspace (state/workspace.ts closeRepoWorkspace).
func (r *Registry) Close(repoID string) {
	r.mu.Lock()
	s, ok := r.sessions[repoID]
	delete(r.sessions, repoID)
	r.mu.Unlock()
	if ok {
		s.Close()
	}
}

// CloseAll stops every open session at process teardown (main.go, beside repositories.Close()).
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

// catfileSession lazily builds this session's catfile.Session (diff.go's HEAD-side reader): a workspace that never opens a diff tab never pays for two extra processes.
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

// Close stops this session's catfile session and cancels any in-flight search. Idempotent. It marks the session closed under the same lock, so a
// later catfileSession or BeginSearch on this *Session (held by a caller that raced Close) fails or self-cancels instead of reviving it.
func (s *Session) Close() {
	s.closeOnce.Do(func() {
		s.mu.Lock()
		s.closed = true
		searchCancel := s.searchCancel
		cf := s.catfile
		s.catfile = nil
		s.searchCancel = nil
		s.mu.Unlock()

		if searchCancel != nil {
			searchCancel()
		}
		if cf != nil {
			cf.Close()
		}
	})
}

// BeginSearch cancels this workspace's previous search and returns the new search's context, rooted at context.Background(): the search outlives
// StartSearch's bound call and only CancelSearch or Close end it. On a closed session the context is already cancelled, so no uncancellable search runs.
func (s *Session) BeginSearch() context.Context {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.searchCancel != nil {
		s.searchCancel()
	}
	ctx, cancel := context.WithCancel(context.Background())
	if s.closed {
		cancel()
		return ctx
	}
	s.searchCancel = cancel
	return ctx
}

// CancelSearch stops this workspace's in-flight search, if any. It takes no search id: CancelSearch(workspace id) always means stop whatever this panel runs.
func (s *Session) CancelSearch() {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.searchCancel != nil {
		s.searchCancel()
		s.searchCancel = nil
	}
}
