package gitsession

import (
	"context"
	"errors"
	"sync"
	"sync/atomic"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/catfile"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// ErrRepoTornDown answers requests reaching a RepoEntry after teardown, not a nil-map panic or
// double-close; gitrpc maps it to E_BAD_REQUEST.
var ErrRepoTornDown = errors.New("gitsession: repository entry has been torn down")

// Watcher is the seam RepoEntry needs from a repo watcher.
type Watcher interface {
	Signals() <-chan gitclient.Signal
	Close() error
}

// Event is repo.changed's payload, marshaled as-is by a connection's emit.
type Event struct {
	RepoID string `json:"repoId"`
	Kind   string `json:"kind"` // "refsChanged" | "worktreeChanged" | "changeRequestsChanged"
}

// subscriptionID is unique per Subscribe, unlike ConnID: concurrent Subscribes for one conn must
// not share a slot.
type subscriptionID uint64

// RepoEntry is one repository's shared state, not one viewer's.
type RepoEntry struct {
	Summary gitclient.RepoSummary
	Repo    *gitclient.Repo

	watcher Watcher

	mu sync.Mutex
	// subs is keyed by subscriptionID, not ConnID: a shared key let one unsubscribe close the
	// other's subscriber.
	subs      map[subscriptionID]*subscriber
	nextSubID subscriptionID
	life      context.Context // cancelled first in teardown
	lifeStop  context.CancelFunc
	tornDown  bool // set once under mu by teardown: guards Subscribe/CatFile

	catfileMu sync.Mutex
	catfile   *catfile.Session

	detail     *detailCache
	diff       *diffCache
	refs       *refsCache
	branchList *branchListCache
	// mergeBases caches merge-base for RangeFiles's callers; dropped on refsChanged and
	// invalidateAfterWrite.
	mergeBases *mergeBaseCache
	// meta caches remotes, origin HEAD and config reads for entryMetaTTL.
	meta *entryMeta

	// cacheGen is bumped with every cache drop; a reader writes back only if it is unchanged since
	// capture.
	cacheGen atomic.Uint64

	// headMu guards head/headStale apart from mu: head is touched far more often than subscribers.
	headMu    sync.Mutex
	head      gitclient.HeadState
	headStale bool

	// rangeCount is the one-entry range-count slot, a repository fact shared like detail/diff/refs.
	rangeCount reviewRangeCountSlot

	remoteOp  opSlot
	autoFetch autoFetchState
	// askPass* cache `git config --get core.askPass` for the entry's life.
	askPassMu      sync.Mutex
	askPassChecked bool
	askPassValue   string
	// settings is the server-owned accessor, a plain func so this package imports only gitclient,
	// gitaskpass and stdlib.
	settings func() (protectedBranches []string, autoFetchMinutes int, gitPath string)

	// repoSettingsGet is read through RepoSettings() so a nil closure or storage error falls back
	// to defaults in one place.
	repoSettingsGet func(repoID string) (model.GitRepoSettings, error)

	// review is the review.db handle, shared off the Registry: a review is a fact about repository
	// and person, not window.
	review *gitreview.Store

	// host is the cache-plus-breaker slot; hosts is the process-wide selector, not one per
	// repository.
	host  *hostState
	hosts githost.Selector

	// crSync keeps the persisted change request index in step with the host; nil without a store.
	crSync *crSyncer

	// isOpen is Registry.IsOpen as a closure, so this package imports only gitclient, gitreview and
	// stdlib; call sites check nil.
	isOpen func(repoID string) bool

	// opLog is the app-wide op log; nil turns logging off.
	opLog *oplog.Log

	done chan struct{}
}

// newRepoEntry builds a RepoEntry and starts its pump; skipInitialAutoFetch (AcquireQuiet) affects
// only first construction.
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
		branchList:      newValueCache[[]porcelain.BranchListRow](),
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
	// Seeds hasNonQuietAcquirer: AcquireQuiet does not arm auto-fetch until a real acquirer calls
	// markAcquiredNonQuiet. No lock: e is unreachable yet.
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

// RepoSettings resolves a request's optional empty field, falling back to defaults when
// repoSettingsGet is nil or fails.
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

// pump drains the watcher, fanning each signal out to every subscriber.
func (e *RepoEntry) pump() {
	defer close(e.done)
	for sig := range e.watcher.Signals() {
		e.note(sig)
	}
}

func (e *RepoEntry) note(sig gitclient.Signal) {
	// Drop before the fan-out: a client re-requesting on repo.changed must never see pre-change
	// decoration.
	if sig == gitclient.SignalRefsChanged {
		e.cacheGen.Add(1)
		e.detail.dropAll()
		e.refs.drop()
		e.branchList.drop()
		e.mergeBases.dropAll()
		e.rangeCount.drop()
		e.headMu.Lock()
		e.headStale = true
		e.headMu.Unlock()
		// Host caches turn stale (served while refreshing), host detection is dropped, the breaker
		// stays; the eager re-resolve runs in its own goroutine.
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

// Subscribe registers deliver for every future signal, wrapped in the coalescing subscriber so a
// slow deliver cannot stall others; call the returned unsubscribe once.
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
			// subID is unique to this call, so the identity check never matches a colliding call's
			// entry or one teardown removed.
			present := e.subs[subID] == s
			if present {
				delete(e.subs, subID)
			}
			e.mu.Unlock()
			// Close only a subscriber this call removed: teardown may have closed it, and a second
			// close panics.
			if present {
				s.close()
			}
		})
	}
}

// Head returns the live head, re-resolving if refsChanged marked it stale; lazy, since status.get
// and RunOp set it via setHead.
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

// setHead stores a freshly resolved head and clears the stale flag.
func (e *RepoEntry) setHead(h gitclient.HeadState) {
	e.headMu.Lock()
	e.head = h
	e.headStale = false
	e.headMu.Unlock()
}

func (e *RepoEntry) cacheGeneration() uint64 {
	return e.cacheGen.Load()
}

// invalidateAfterWrite drops what a local write invalidates without waiting for the watcher, a
// second defence if a watch was lost (EMFILE, ErrEventOverflow).
func (e *RepoEntry) invalidateAfterWrite() {
	e.cacheGen.Add(1)
	e.detail.dropAll()
	e.refs.drop()
	e.branchList.drop()
	e.mergeBases.dropAll()
	e.rangeCount.drop()
	e.meta.drop()
	e.headMu.Lock()
	e.headStale = true
	e.headMu.Unlock()
}

// CatFile returns nil once torn down: an unguarded lazy construction let racing readers start a
// `cat-file --batch` pair nothing closes.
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

// detachCatFile forgets the memoised cat-file session and returns it for Close outside any lock.
func (e *RepoEntry) detachCatFile() *catfile.Session {
	e.catfileMu.Lock()
	defer e.catfileMu.Unlock()
	s := e.catfile
	e.catfile = nil
	return s
}

// closeCatFile closes and forgets the memoised session; it restarts lazily.
func (e *RepoEntry) closeCatFile() {
	if s := e.detachCatFile(); s != nil {
		s.Close()
	}
}

// errIfTornDown is a slot claimer's check: a claim after teardown's forceCancel would run
// uncancellable on a dead entry.
func (e *RepoEntry) errIfTornDown() error {
	e.mu.Lock()
	defer e.mu.Unlock()
	if e.tornDown {
		return ErrRepoTornDown
	}
	return nil
}

// teardown stops the watcher, pump and subscribers, and closes the cat-file session.
func (e *RepoEntry) teardown() {
	e.mu.Lock()
	if e.tornDown {
		e.mu.Unlock()
		return
	}
	e.tornDown = true
	subs := e.subs
	e.subs = make(map[subscriptionID]*subscriber) // never nil: a losing Subscribe hits the tornDown check first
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
	e.branchList.drop()
	e.mergeBases.dropAll()
	e.rangeCount.drop()

	for _, s := range subs {
		s.close()
	}
}
