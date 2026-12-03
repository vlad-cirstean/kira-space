// Package gitsession owns the session model: Registry (refcounted per-repo RepoEntry state) and Conn (one
// connection's holds and event delivery). Imports no bridge, so internal/layering_test.go covers it without
// exemption. Registry.Review is the one reach beyond gitclient's family.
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

// defaultLingerFor is upstream's HIDDEN_EVICT_MS, applied at refcount zero: the duration and intent
// of SPEC "hidden-eviction grace period" carried over, even though the host-visibility mechanism it
// originally named (setUiVisible) has no wire method here to trigger it.
const defaultLingerFor = 5 * time.Minute

// slot is one entry's bookkeeping the Registry itself owns — refs and lingerTimer are
// deliberately not on RepoEntry ("owned by Registry"), since a RepoEntry has no business tracking
// its own reference count.
type slot struct {
	entry       *RepoEntry
	refs        int
	lingerTimer *time.Timer
}

// Registry is the per-app set of open repositories, keyed by RepoID (the absolute git dir, F16),
// with real refcounted teardown — replacing gitclient.Registry's unconditional evict-on-close
// (F7): the same repository opened from two connections now stays alive until both release it.
type Registry struct {
	runner gitclient.Runner
	// NewWatcher is the watcher construction seam (default gitclient.NewRepoWatcher), exported so tests and
	// the flow harness inject a fake without filesystem or git.
	NewWatcher func(gitclient.RepoSummary) (Watcher, error)
	// LingerFor is the refcount-zero grace period, a field rather than a constant so tests can
	// shrink it to a few milliseconds. Zero means "use defaultLingerFor" — set by NewRegistry.
	LingerFor time.Duration
	// Settings is the server-owned accessor (protected branches, auto-fetch interval), read fresh on every
	// pre-flight, run and tick: a stale protected-branch list is a safety bug. A plain func so this package
	// imports only gitclient and stdlib. gitPath is read fresh too.
	Settings func() (protectedBranches []string, autoFetchMinutes int, gitPath string)

	// RepoSettingsGet/RepoSettingsSet are plain-func closures over the per-repo display settings,
	// defaulting to schema defaults read-only so a hand-built Registry never nil-panics.
	RepoSettingsGet func(repoID string) (model.GitRepoSettings, error)
	RepoSettingsSet func(repoID string, patch model.GitRepoSettingsPatch) (model.GitRepoSettings, error)

	// Review is the seam: review.db's whole surface, defaulted below to a Store over
	// gitreview.DefaultPath(). Construction is free (the file opens lazily, on the first review
	// request) — an instance that never serves one never creates review.db and never starts its
	// reaper.
	Review *gitreview.Store

	// Hosts picks each repository's code host — shared off the Registry exactly like Review above
	// (one process-wide provider set, never one per repository); each RepoEntry gets its own
	// *hostState (the caches/breaker), but every entry shares these providers.
	Hosts githost.Selector

	// CRStore persists each repository's change request index; nil turns the sync off. CRSync tunes
	// it. Set both before the first Acquire.
	CRStore ChangeRequestStore
	CRSync  CRSyncConfig

	// OpLog records user-initiated writes (RunOp, RunRemote with a conn).
	// Nil turns logging off. Set before the first Acquire.
	OpLog *oplog.Log

	pruneOnce sync.Once
	// crShare is built on first use, under mu (Acquire holds it while constructing an entry).
	crShare *crShared

	mu      sync.Mutex
	entries map[string]*slot
}

// NewRegistry constructs a Registry over runner, with the real file-watch watcher and
// defaultLingerFor.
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

// Acquire identifies path (outside any lock — Identify spawns several rev-parse processes, and
// holding a registry-wide lock across them would serialise every window's repo.open), then either
// joins an already-open entry (cancelling its linger, if one is armed) or constructs a new one —
// watcher included — under the lock.
func (reg *Registry) Acquire(ctx context.Context, gitPath, path string) (*RepoEntry, func(), error) {
	return reg.acquire(ctx, gitPath, path, false)
}

// AcquireQuiet is Acquire without arming a brand-new entry's auto-fetch (native git-graph mount). Joining
// an existing entry is unchanged, but it never marks the entry eligible for later arming
// (markAcquiredNonQuiet).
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
		// C14-3: a real (non-quiet) Acquire joining an entry AcquireQuiet built (or one that was
		// already eligible — idempotent either way) makes it eligible for auto-fetch arming from
		// here on, even though this particular call is only a reuse, not a construction.
		if !skipInitialAutoFetch {
			sl.entry.markAcquiredNonQuiet()
		}
		return sl.entry, reg.releaseFunc(summary.RepoID), nil
	}

	w, err := reg.NewWatcher(summary)
	if err != nil {
		return nil, nil, err
	}
	repo := gitclient.NewRepo(summary, reg.runner, gitPath)
	entry := newRepoEntry(
		summary, repo, w, reg.Settings, reg.RepoSettingsGet, reg.Review, reg.Hosts, reg.IsOpen,
		skipInitialAutoFetch, reg.OpLog, reg.CRStore, reg.CRSync, reg.crShared(),
	)
	reg.entries[summary.RepoID] = &slot{entry: entry, refs: 1}
	return entry, reg.releaseFunc(summary.RepoID), nil
}

// crShared is the syncers' shared coordination; the caller holds reg.mu.
func (reg *Registry) crShared() *crShared {
	if reg.crShare == nil {
		reg.crShare = newCRShared()
	}
	return reg.crShare
}

// pruneChangeRequests drops repositories idle past the retention, once per process and before any
// entry's syncer reads sync state: a prune racing a run would let its state write resurrect a
// pruned repository as complete with no rows.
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

// release drops one ref; at zero it closes the entry's cat-file session and arms the linger timer
// rather than tearing down immediately — the watcher and every cache keep running through the
// window, which is the point: a reload that reopens within seconds reuses the entry and its caches
// stay valid rather than silently stale.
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
	// Detached under reg.mu (a re-acquirer then builds a fresh session); closed after unlock
	// because Close can block on an in-flight cat-file request and must not stall other repos.
	sess := sl.entry.detachCatFile()
	reg.mu.Unlock()
	if sess != nil {
		sess.Close()
	}
}

// expire tears an entry down once its linger window has elapsed — re-checking refs == 0 under the
// lock first (step 4), since a re-acquire between the timer firing and this callback taking the
// lock must win.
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

// IsOpen reports whether repoID has a live holding connection (refs > 0); a lingering entry answers false.
// Call it with the target worktree's repoID (each linked worktree is its own RepoEntry), so "open
// elsewhere" never means the asking window.
func (reg *Registry) IsOpen(repoID string) bool {
	reg.mu.Lock()
	defer reg.mu.Unlock()
	sl, ok := reg.entries[repoID]
	return ok && sl.refs > 0
}

// ReconcileAutoFetch calls EnsureAutoFetch on every constructed entry (held or lingering). Conn.Open is its
// only other caller; nothing re-arms when fetch.autoInterval changes for an open repository, and this
// domain package cannot be called from bridge/settings.go (layering_test.go), so main.go's composition
// calls it. After pauseAutoFetch it is the only restart without a fresh repo.open. Safe over every entry:
// quiet-only ones no-op.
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

// Close tears down every entry immediately, linger notwithstanding — for app shutdown, a real
// shutdown rather than a viewer going away for a moment (step 5). Also closes Review — idempotent
// and safe even when review.db was never opened.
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
