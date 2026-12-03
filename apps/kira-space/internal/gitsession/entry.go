package gitsession

import (
	"context"
	"errors"
	"sync"
	"sync/atomic"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/catfile"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// ErrRepoTornDown answers requests still reaching a RepoEntry after teardown (Registry.Close ignores refcount),
// instead of a nil-map panic or double-close. gitrpc maps it to E_BAD_REQUEST, like ErrRepoNotHeld.
var ErrRepoTornDown = errors.New("gitsession: repository entry has been torn down")

// Watcher is the minimal seam RepoEntry needs from a repo watcher; gitclient.RepoWatcher satisfies it.
type Watcher interface {
	Signals() <-chan gitclient.Signal
	Close() error
}

// Event is repo.changed's payload, crossed as-is through json.Marshal by a connection's emit.
type Event struct {
	RepoID string `json:"repoId"`
	Kind   string `json:"kind"` // "refsChanged" | "worktreeChanged" | "changeRequestsChanged"
}

// subscriptionID is unique per Subscribe for a RepoEntry's life (nextSubID only increments, under mu), unlike
// ConnID: two concurrent Subscribes for one conn (conn.Open's two-repo.open race) must not share a map slot.
type subscriptionID uint64

// RepoEntry is one repository's shared state: everything true of the repository rather than of one viewer.
type RepoEntry struct {
	Summary gitclient.RepoSummary
	Repo    *gitclient.Repo

	watcher Watcher

	mu sync.Mutex
	// subs is keyed by subscriptionID, not ConnID: two concurrent Subscribes for one conn collided on a shared
	// key, orphaning the first and letting its unsubscribe close the other's subscriber.
	subs      map[subscriptionID]*subscriber
	nextSubID subscriptionID
	life      context.Context // cancelled first in teardown; bounds background passes
	lifeStop  context.CancelFunc
	tornDown  bool // set once, under mu, by teardown(): guards Subscribe/CatFile against a concurrent subscribe or second teardown

	catfileMu sync.Mutex
	catfile   *catfile.Session

	detail *detailCache
	diff   *diffCache
	refs   *refsCache
	// mergeBases caches merge-base for RangeFiles's callers (review.files, review.fileDiff); dropped on
	// refsChanged and by invalidateAfterWrite, like refs.
	mergeBases *mergeBaseCache
	// meta caches remotes, origin HEAD and config reads for entryMetaTTL; invalidateAfterWrite drops it.
	meta *entryMeta

	// cacheGen is bumped by invalidateAfterWrite and note's refsChanged branch alongside every cache drop.
	// A reader captures cacheGeneration() before its work and writes back only if unchanged.
	cacheGen atomic.Uint64

	// headMu guards head/headStale separately from mu: every read/status/preflight spawn touches head far more
	// often than the subscriber set.
	headMu    sync.Mutex
	head      gitclient.HeadState
	headStale bool

	// rangeCount is the one-entry range-count slot (review.go): a repository fact, shared like detail/diff/refs.
	rangeCount reviewRangeCountSlot

	// remoteOp holds the one active remote op (at most 1).
	remoteOp opSlot
	// autoFetch is the per-repository background-fetch timer.
	autoFetch autoFetchState
	// askPass* cache `git config --get core.askPass` for the entry's life, read once on the first remote op.
	askPassMu      sync.Mutex
	askPassChecked bool
	askPassValue   string
	// settings is the server-owned accessor (protected-branch patterns, auto-fetch minutes, gitPath): a plain func
	// so this package imports only gitclient/gitaskpass/stdlib; Registry.Acquire threads it in from Registry.Settings.
	settings func() (protectedBranches []string, autoFetchMinutes int, gitPath string)

	// repoSettingsGet is the per-repo settings accessor from Registry.RepoSettingsGet, read through RepoSettings()
	// so a nil closure or storage error falls back to schema defaults in one place.
	repoSettingsGet func(repoID string) (model.GitRepoSettings, error)

	// review is the review.db handle, shared off the Registry: "I have reviewed X" is a fact about the
	// repository and person, not the window.
	review *gitreview.Store

	// host is the three-cache-plus-breaker slot (changerequests.go); hosts is the process-wide selector from
	// Registry.Hosts: one provider set, not one per repository.
	host  *hostState
	hosts githost.Selector

	// crSync keeps the persisted change request index in step with the host; nil without a store.
	crSync *crSyncer

	// isOpen is the cross-window query from Registry.IsOpen, a closure because this package imports only
	// gitclient/gitreview/stdlib. nil-safe: call sites check before calling.
	isOpen func(repoID string) bool

	// opLog is the app-wide op log; nil turns logging off.
	opLog *oplog.Log

	done chan struct{}
}

// newRepoEntry builds a RepoEntry and starts its pump. skipInitialAutoFetch (Registry.AcquireQuiet, the native
// git-graph mount) affects only first construction; a later ordinary Open still arms via EnsureAutoFetch.
func newRepoEntry(
	summary gitclient.RepoSummary, repo *gitclient.Repo, w Watcher,
	settings func() ([]string, int, string), repoSettingsGet func(string) (model.GitRepoSettings, error),
	review *gitreview.Store, hosts githost.Selector, isOpen func(string) bool,
	skipInitialAutoFetch bool, opLog *oplog.Log, crStore ChangeRequestStore, crCfg CRSyncConfig, crShare *crShared,
) *RepoEntry {
	life, lifeStop := context.WithCancel(oplog.WithOrigin(context.Background(), oplog.Origin{Module: oplog.ModuleGit, Trigger: oplog.TriggerAuto}))
	e := &RepoEntry{
		life:            life,
		lifeStop:        lifeStop,
		Summary:         summary,
		Repo:            repo,
		watcher:         w,
		subs:            make(map[subscriptionID]*subscriber),
		detail:          newDetailCache(),
		diff:            newDiffCache(diffCacheCapBytes),
		refs:            newRefsCache(),
		mergeBases:      newMergeBaseCache(),
		meta:            newEntryMeta(),
		head:            summary.Head,
		settings:        settings,
		repoSettingsGet: repoSettingsGet,
		review:          review,
		host:            newHostState(),
		hosts:           hosts,
		isOpen:          isOpen,
		opLog:           opLog,
		done:            make(chan struct{}),
	}
	// Seeds hasNonQuietAcquirer: Acquire starts eligible for auto-fetch arming, AcquireQuiet does not until a later
	// real acquirer calls markAcquiredNonQuiet. No lock: e is not yet reachable.
	e.autoFetch.everAcquiredNonQuiet = !skipInitialAutoFetch
	if _, minutes, _ := settings(); minutes > 0 && !skipInitialAutoFetch {
		e.startAutoFetch(minutes)
	}
	if crStore != nil {
		e.crSync = newCRSyncer(e, crStore, crCfg, crShare)
		e.crSync.start()
	}
	// Last: pump reads e.crSync, so it must not start before the field is set.
	go e.pump()
	return e
}

// RepoSettings resolves a request's optional empty field. Falls back to schema defaults (never errors or
// panics) when repoSettingsGet is nil or the storage read fails.
func (e *RepoEntry) RepoSettings() model.GitRepoSettings {
	if e.repoSettingsGet == nil {
		return model.DefaultGitRepoSettings()
	}
	s, err := e.repoSettingsGet(e.Summary.RepoID)
	if err != nil {
		return model.DefaultGitRepoSettings()
	}
	return s
}

// pump drains the watcher: one signal in, fanned out to every current subscriber.
func (e *RepoEntry) pump() {
	defer close(e.done)
	for sig := range e.watcher.Signals() {
		e.note(sig)
	}
}

func (e *RepoEntry) note(sig gitclient.Signal) {
	// Drop before the fan-out, as when marking a Walk stale: a client reacting to repo.changed by re-requesting a
	// detail, ref list or head must never be served pre-change decoration.
	if sig == gitclient.SignalRefsChanged {
		// Bumped with the drops below (see cacheGeneration).
		e.cacheGen.Add(1)
		e.detail.dropAll()
		e.refs.drop()
		e.mergeBases.dropAll()
		e.rangeCount.drop()
		e.headMu.Lock()
		e.headStale = true
		e.headMu.Unlock()
		// Host caches turn stale (served while a background refresh runs) and host detection is dropped; the breaker
		// stays. The eager re-resolve pass is scheduled after the mark, in its own goroutine, so it never delays the fan-out.
		e.host.markStale()
		go e.eagerResolveClosedBranches()
		if e.crSync != nil {
			e.crSync.onRefsChanged()
		}
	}
	e.mu.Lock()
	subs := make([]*subscriber, 0, len(e.subs))
	for _, s := range e.subs {
		subs = append(subs, s)
	}
	e.mu.Unlock()
	for _, s := range subs {
		s.note(sig)
	}
}

// Subscribe registers deliver for every future signal, wrapped in the coalescing subscriber so a slow deliver
// cannot stall another subscriber or the watcher. The returned func unsubscribes and stops it; call it once.
func (e *RepoEntry) Subscribe(_ ConnID, deliver func(Event)) func() {
	e.mu.Lock()
	if e.tornDown {
		e.mu.Unlock()
		return func() {}
	}
	e.nextSubID++
	subID := e.nextSubID
	s := newSubscriber(e.Summary.RepoID, deliver)
	e.subs[subID] = s
	e.mu.Unlock()

	var once sync.Once
	return func() {
		once.Do(func() {
			e.mu.Lock()
			// subID is unique to this call, so the identity check matches only this call's entry: never one a colliding
			// call raced in, nor one teardown already removed and closed.
			present := e.subs[subID] == s
			if present {
				delete(e.subs, subID)
			}
			e.mu.Unlock()
			// Close only a subscriber this call removed: teardown may already have closed it, and a second channel close
			// is the double-close this guard avoids.
			if present {
				s.close()
			}
		})
	}
}

// Head returns the live head, re-resolving through ResolveHead if refsChanged marked it stale. Lazy, never
// eager: status.get and RunOp set the head free from their own spawn output (setHead).
func (e *RepoEntry) Head(ctx context.Context) (gitclient.HeadState, error) {
	e.headMu.Lock()
	if !e.headStale {
		h := e.head
		e.headMu.Unlock()
		return h, nil
	}
	e.headMu.Unlock()

	gen := e.cacheGeneration()
	var h gitclient.HeadState
	err := e.Repo.Read(ctx, func(ctx context.Context) error {
		var rerr error
		h, rerr = gitclient.ResolveHead(ctx, e.Repo.Runner(), e.Repo.GitPath(), repoWorkingDir(e.Summary))
		return rerr
	})
	if err != nil {
		return gitclient.HeadState{}, err
	}
	if e.cacheGeneration() == gen {
		e.setHead(h)
	}
	return h, nil
}

// setHead stores a freshly-resolved head (status --branch header or ResolveHead) and clears the stale flag;
// statusAndInProgress and RunOp's read-back get a fresh head free from their own spawn.
func (e *RepoEntry) setHead(h gitclient.HeadState) {
	e.headMu.Lock()
	e.head = h
	e.headStale = false
	e.headMu.Unlock()
}

// cacheGeneration returns the current generation.
func (e *RepoEntry) cacheGeneration() uint64 {
	return e.cacheGen.Load()
}

// invalidateAfterWrite drops what a local write can invalidate without waiting for the debounced watcher: a
// second defence when a watch was lost (EMFILE, ErrEventOverflow). Emits no event and marks no Walk stale.
func (e *RepoEntry) invalidateAfterWrite() {
	// Bumped with the drops below (see cacheGeneration).
	e.cacheGen.Add(1)
	e.detail.dropAll()
	e.refs.drop()
	e.mergeBases.dropAll()
	e.rangeCount.drop()
	e.meta.drop()
	e.headMu.Lock()
	e.headStale = true
	e.headMu.Unlock()
}

// CatFile returns nil once the entry is torn down: a lazy unguarded construction let auto-fetch (or any reader
// racing teardown) start a `cat-file --batch` pair nothing would close. Callers treat nil as ErrRepoTornDown.
func (e *RepoEntry) CatFile() *catfile.Session {
	e.mu.Lock()
	tornDown := e.tornDown
	e.mu.Unlock()
	if tornDown {
		return nil
	}

	e.catfileMu.Lock()
	defer e.catfileMu.Unlock()
	if e.catfile == nil {
		dir := e.Summary.Root
		if e.Summary.IsBare {
			dir = e.Summary.GitDir
		}
		e.catfile = catfile.NewSession(catfile.Deps{
			Runner: e.Repo.Runner(), GitPath: e.Repo.GitPath(), Dir: dir,
		}, 0)
	}
	return e.catfile
}

// detachCatFile forgets the memoised cat-file session and returns it for the caller to Close outside any lock.
func (e *RepoEntry) detachCatFile() *catfile.Session {
	e.catfileMu.Lock()
	defer e.catfileMu.Unlock()
	s := e.catfile
	e.catfile = nil
	return s
}

// closeCatFile closes and forgets the memoised session, if any; it restarts lazily on next use.
func (e *RepoEntry) closeCatFile() {
	if s := e.detachCatFile(); s != nil {
		s.Close()
	}
}

// errIfTornDown is the check a slot claimer runs after claiming: teardown's forceCancel finds
// nothing claimed later, so a claim made after teardown would run uncancellable on a dead entry.
func (e *RepoEntry) errIfTornDown() error {
	e.mu.Lock()
	defer e.mu.Unlock()
	if e.tornDown {
		return ErrRepoTornDown
	}
	return nil
}

// teardown stops the watcher, drains pump, stops subscribers, closes the cat-file session.
func (e *RepoEntry) teardown() {
	e.mu.Lock()
	if e.tornDown {
		e.mu.Unlock()
		return
	}
	e.tornDown = true
	subs := e.subs
	e.subs = make(map[subscriptionID]*subscriber) // never nil: a Subscribe losing the race hits the tornDown check before it writes
	e.mu.Unlock()
	e.lifeStop()

	e.stopAutoFetch()
	if e.crSync != nil {
		e.crSync.stop()
	}
	e.remoteOp.forceCancel()
	_ = e.watcher.Close()
	<-e.done

	e.closeCatFile()

	e.detail.dropAll()
	e.diff.clear()
	e.refs.drop()
	e.mergeBases.dropAll()
	e.rangeCount.drop()

	for _, s := range subs {
		s.close()
	}
}
