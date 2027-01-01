// Package gitsession owns the session model: Registry (refcounted per-repo RepoEntry state) and
// Conn
// (one connection's holds and events). Imports no bridge.
// gitclient.
package gitsession

import (
	"context"
	"log/slog"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost/github"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost/providers"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

const defaultLingerFor = 5 * time.Minute

// slot is Registry bookkeeping (refs, lingerTimer), kept off RepoEntry.
type slot struct {
	entry       *RepoEntry
	refs        int
	lingerTimer *time.Timer
}

// Registry holds open repositories keyed by RepoID, refcounted across connections.
type Registry struct {
	runner gitclient.Runner
	// NewWatcher is the watcher seam; tests inject a fake without filesystem or git.
	NewWatcher func(gitclient.RepoSummary) (Watcher, error)
	// LingerFor is the refcount-zero grace period, a field so tests can shrink it; zero means
	// defaultLingerFor.
	LingerFor time.Duration
	// Settings is the server-owned accessor, read fresh each time: a stale protected-branch list is
	// a safety bug.
	Settings func() (protectedBranches []string, autoFetchMinutes int, gitPath string)

	// RepoSettingsGet and RepoSettingsSet default to schema defaults, so a hand-built Registry
	// never nil-panics.
	RepoSettingsGet func(repoID string) (model.GitRepoSettings, error)
	RepoSettingsSet func(repoID string, patch model.GitRepoSettingsPatch) (model.GitRepoSettings, error)

	// Review is the review.db seam; construction is free, the file opens on the first review
	// request.
	Review *gitreview.Store

	// Hosts picks each repository's code host, shared process-wide like Review.
	Hosts githost.Selector

	// CRStore persists each repository's change request index; nil turns sync off. Set before the
	// first Acquire.
	CRStore ChangeRequestStore
	CRSync  CRSyncConfig

	// OpLog records user-initiated writes; nil turns logging off. Set before the first Acquire.
	OpLog *oplog.Log

	pruneOnce sync.Once
	crShare   *crShared

	mu      sync.Mutex
	entries map[string]*slot
}

func NewRegistry(runner gitclient.Runner) *Registry {
	return &Registry{
		runner:     runner,
		NewWatcher: func(s gitclient.RepoSummary) (Watcher, error) { return gitclient.NewRepoWatcher(s) },
		LingerFor:  defaultLingerFor,
		Settings:   func() ([]string, int, string) { return nil, 0, "" },
		RepoSettingsGet: func(string) (model.GitRepoSettings, error) {
			return model.DefaultGitRepoSettings(), nil
		},
		RepoSettingsSet: func(string, model.GitRepoSettingsPatch) (model.GitRepoSettings, error) {
			return model.DefaultGitRepoSettings(), nil
		},
		Review:  gitreview.NewStore(gitreview.DefaultPath()),
		Hosts:   githost.Selector{Registry: providers.New(github.Options{})},
		entries: make(map[string]*slot),
	}
}

// Acquire identifies path outside any lock (Identify spawns rev-parse processes), then joins or
// constructs an entry under it.
func (reg *Registry) Acquire(ctx context.Context, gitPath, path string) (*RepoEntry, func(), error) {
	return reg.acquire(ctx, gitPath, path, false)
}

// AcquireQuiet is Acquire without arming a new entry's auto-fetch; joining never marks it armable.
func (reg *Registry) AcquireQuiet(ctx context.Context, gitPath, path string) (*RepoEntry, func(), error) {
	return reg.acquire(ctx, gitPath, path, true)
}

func (reg *Registry) acquire(
	ctx context.Context, gitPath, path string, skipInitialAutoFetch bool,
) (*RepoEntry, func(), error) {
	summary, err := gitclient.Identify(ctx, reg.runner, gitPath, path)
	if err != nil {
		return nil, nil, err
	}

	reg.pruneChangeRequests()

	reg.mu.Lock()
	defer reg.mu.Unlock()

	if sl, ok := reg.entries[summary.RepoID]; ok {
		if sl.lingerTimer != nil {
			sl.lingerTimer.Stop()
			sl.lingerTimer = nil
		}
		sl.refs++
		sl.entry.Repo.SetGitPath(gitPath)
		// A real Acquire joining an AcquireQuiet entry makes it eligible for auto-fetch arming.
		if !skipInitialAutoFetch {
			sl.entry.markAcquiredNonQuiet()
		}
		return sl.entry, reg.releaseFunc(summary.RepoID), nil
	}

	w, err := reg.NewWatcher(summary)
	if err != nil {
		return nil, nil, err
	}
	repo := gitclient.NewRepo(summary, gitclient.PinCommonDir(reg.runner, summary.CommonDir), gitPath)
	entry := newRepoEntry(
		summary, repo, w, reg.Settings, reg.RepoSettingsGet, reg.Review, reg.Hosts, reg.IsOpen,
		skipInitialAutoFetch, reg.OpLog, reg.CRStore, reg.CRSync, reg.crShared(),
	)
	reg.entries[summary.RepoID] = &slot{entry: entry, refs: 1}
	return entry, reg.releaseFunc(summary.RepoID), nil
}

func (reg *Registry) crShared() *crShared {
	if reg.crShare == nil {
		reg.crShare = newCRShared()
	}
	return reg.crShare
}

// pruneChangeRequests runs once per process before any syncer reads state: a prune racing a run
// would resurrect a pruned repository.
func (reg *Registry) pruneChangeRequests() {
	if reg.CRStore == nil {
		return
	}
	reg.pruneOnce.Do(func() {
		before := time.Now().Add(-reg.CRSync.withDefaults().IdleRetention).UnixMilli()
		if err := reg.CRStore.PruneIdle(before); err != nil {
			slog.Warn("githost: prune change request index", "scope", "gitsession", "err", err)
		}
	})
}

func (reg *Registry) releaseFunc(repoID string) func() {
	var once sync.Once
	return func() {
		once.Do(func() { reg.release(repoID) })
	}
}

// release drops one ref; at zero it closes the cat-file session and arms the linger timer, so a
// quick reload reuses the entry.
func (reg *Registry) release(repoID string) {
	reg.mu.Lock()

	sl, ok := reg.entries[repoID]
	if !ok {
		reg.mu.Unlock()
		return
	}
	sl.refs--
	if sl.refs > 0 {
		reg.mu.Unlock()
		return
	}
	lingerFor := reg.LingerFor
	if lingerFor <= 0 {
		lingerFor = defaultLingerFor
	}
	sl.lingerTimer = time.AfterFunc(lingerFor, func() { reg.expire(repoID) })
	// Closed after unlock: Close can block on an in-flight cat-file request and must not stall
	// other repos.
	sess := sl.entry.detachCatFile()
	reg.mu.Unlock()
	if sess != nil {
		sess.Close()
	}
}

// expire tears an entry down once its linger elapsed, re-checking refs == 0: a re-acquire racing
// the timer must win.
func (reg *Registry) expire(repoID string) {
	reg.mu.Lock()
	sl, ok := reg.entries[repoID]
	if !ok || sl.refs != 0 {
		reg.mu.Unlock()
		return
	}
	delete(reg.entries, repoID)
	reg.mu.Unlock()

	sl.entry.teardown()
}

// IsOpen reports whether repoID has a live holding connection; pass the worktree's own repoID.
func (reg *Registry) IsOpen(repoID string) bool {
	reg.mu.Lock()
	defer reg.mu.Unlock()
	sl, ok := reg.entries[repoID]
	return ok && sl.refs > 0
}

// Held counts the repositories with a live holding connection.
func (reg *Registry) Held() int {
	reg.mu.Lock()
	defer reg.mu.Unlock()
	n := 0
	for _, sl := range reg.entries {
		if sl.refs > 0 {
			n++
		}
	}
	return n
}

// ReconcileAutoFetch calls EnsureAutoFetch on every entry; main.go composes it when
// fetch.autoInterval changes.
func (reg *Registry) ReconcileAutoFetch() {
	reg.mu.Lock()
	entries := make([]*RepoEntry, 0, len(reg.entries))
	for _, sl := range reg.entries {
		entries = append(entries, sl.entry)
	}
	reg.mu.Unlock()
	for _, e := range entries {
		e.EnsureAutoFetch()
	}
}

// Close tears down every entry immediately (app shutdown), and closes Review; idempotent.
func (reg *Registry) Close() {
	reg.mu.Lock()
	entries := reg.entries
	reg.entries = make(map[string]*slot)
	reg.mu.Unlock()

	for _, sl := range entries {
		if sl.lingerTimer != nil {
			sl.lingerTimer.Stop()
		}
		sl.entry.teardown()
	}

	if reg.Review != nil {
		_ = reg.Review.Close()
	}
}
