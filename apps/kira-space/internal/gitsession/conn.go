package gitsession

import (
	"context"
	"errors"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitaskpass"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpreflight"
)

// ErrRepoNotHeld is returned by Conn.Walk when this connection has no open hold on repoID: repo.open must
// precede any graph.* call.
var ErrRepoNotHeld = errors.New("gitsession: repository is not open on this connection")

// ConnID identifies one accepted connection (the stream's minted session id), opaque here.
type ConnID string

// autoFetchEvent is autoFetch.changed's wire payload.
type autoFetchEvent struct {
	RepoID    string                        `json:"repoId"`
	AutoFetch *gitpreflight.AutoFetchStatus `json:"autoFetch"`
}

// hold is one (connection, repository) pairing: the ref this connection took on the entry and its repo.changed
// subscription.
type hold struct {
	entry       *RepoEntry
	release     func()
	unsubscribe func()
}

// walkPair is the per-(connection, repository) walk box. Two slots, never a map keyed by range: the review view
// holds exactly one review session, and reviewing another branch replaces its contents.
type walkPair struct {
	graph  *Walk
	review *Walk
}

// Conn is one connection's private session state. Emit is supplied by bridge so this package never imports it
// (layering rule); it runs on a subscriber's goroutine, never the watcher's.
type Conn struct {
	ID       ConnID
	ClientID string
	// ClientLabel is the connection's clamped label, attributing oplog entries to this window.
	ClientLabel string
	// Module is the oplog module this connection's work is attributed to (git, vscode or ade).
	Module string

	// emitMu guards emitFn: ForConn's repoSettings.changed goroutine starts before GitWindows calls
	// SetEmit, a data race on a bare field. Use SetEmit and Emit only.
	emitMu sync.RWMutex
	emitFn func(method string, payload any)

	// noAutoFetch is the opt-out set by the native git-graph mount's Conn before serving, so its repo.open never arms
	// auto-fetch (docs/ARCHITECTURE.md "Git graph in the native workspace"). Set before concurrent Open; another connection may still arm the shared RepoEntry.
	noAutoFetch bool

	mu     sync.Mutex
	held   map[string]*hold     // keyed by RepoID
	walks  map[string]*walkPair // keyed by RepoID; allocated by whichever walk is created first
	closed bool                 // set by Close, under mu with the held/walks swap
	// Requests run on their own goroutines, so a repo.open can complete after Close ran; Open's final critical
	// section checks closed and releases instead of storing a hold nobody would release.

	// done is the disconnect signal, closed once in Close, so a blocked AskCredential select sees the connection
	// go away without reaching into bridge (this package stays under it).
	done chan struct{}
	// routeCred answers every credential prompt this connection raises (RouteCredentials).
	routeCred func(ctx context.Context, req gitaskpass.Request) (string, bool)
	closeOnce sync.Once
}

// Origin is the op-log attribution for work this connection's user asked for.
func (c *Conn) Origin() oplog.Origin {
	m := c.Module
	if m == "" {
		m = oplog.ModuleApp
	}
	return oplog.Origin{Module: m, Trigger: oplog.TriggerUser, Label: c.ClientLabel}
}

// NewConn constructs a Conn with an empty hold set.
func NewConn(id ConnID, clientID, clientLabel string, emit func(method string, payload any)) *Conn {
	return &Conn{
		ID: id, ClientID: clientID, ClientLabel: clientLabel, emitFn: emit,
		held: make(map[string]*hold), walks: make(map[string]*walkPair),
		done: make(chan struct{}),
	}
}

// SetEmit installs (or replaces) this connection's Emit function; bridge's GitWindows calls it once, right
// after the Conn exists (see emitMu).
func (c *Conn) SetEmit(fn func(method string, payload any)) {
	c.emitMu.Lock()
	c.emitFn = fn
	c.emitMu.Unlock()
}

// Emit calls the installed Emit function, doing nothing if none is installed yet.
func (c *Conn) Emit(method string, payload any) {
	c.emitMu.RLock()
	fn := c.emitFn
	c.emitMu.RUnlock()
	if fn != nil {
		fn(method, payload)
	}
}

// Done reports this connection's disconnect signal, closed exactly once by Close.
func (c *Conn) Done() <-chan struct{} { return c.done }

// DisableAutoFetch opts this Conn's Opens out of arming auto-fetch. Call once after NewConn, before any
// request dispatch; the go statement per request goroutine gives the happens-before, so no lock.
func (c *Conn) DisableAutoFetch() { c.noAutoFetch = true }

// RouteCredentials sets where every credential prompt this connection raises goes.
func (c *Conn) RouteCredentials(fn func(ctx context.Context, req gitaskpass.Request) (string, bool)) {
	c.routeCred = fn
}

// AskCredential is this connection's gitaskpass.Prompter: it hands the prompt to the routed relay and ends the
// wait when ctx or this connection ends.
func (c *Conn) AskCredential(ctx context.Context, req gitaskpass.Request) (string, bool) {
	if c.routeCred == nil {
		return "", false
	}
	routed, cancel := context.WithCancel(ctx)
	defer cancel()
	go func() {
		select {
		case <-c.done:
			cancel()
		case <-routed.Done():
		}
	}()
	return c.routeCred(routed, req)
}

// Open acquires path's repository and subscribes this connection; a repeat for the same RepoID releases its ref
// and returns the existing summary. Acquire then release: RepoID is known only after Identify, and identifying under the lock would serialise every Open.
func (c *Conn) Open(ctx context.Context, reg *Registry, gitPath, path string) (gitclient.RepoSummary, error) {
	// A noAutoFetch Conn (the native git-graph mount) must not arm a brand-new entry's auto-fetch timer either:
	// AcquireQuiet is Acquire minus that.
	var entry *RepoEntry
	var release func()
	var err error
	if c.noAutoFetch {
		entry, release, err = reg.AcquireQuiet(ctx, gitPath, path)
	} else {
		entry, release, err = reg.Acquire(ctx, gitPath, path)
	}
	if err != nil {
		return gitclient.RepoSummary{}, err
	}
	repoID := entry.Summary.RepoID

	if existing, ok := c.alreadyHeld(repoID); ok {
		release()
		return existing.Summary, nil
	}

	unsubscribeRepo := entry.Subscribe(c.ID, func(ev Event) {
		// Mark before emitting: a client re-opening its stream on repo.changed must not see a walk not yet told refs
		// moved. Marks the graph and review walks; the review walk persists across hide/show and would replay a stale store.
		if ev.Kind == string(gitclient.SignalRefsChanged) {
			c.markWalksStale(ev.RepoID)
		}
		c.Emit("repo.changed", ev)
	})
	unsubscribeAutoFetch := entry.autoFetch.changed.Subscribe(func(ch AutoFetchChange) {
		c.Emit("autoFetch.changed", autoFetchEvent{RepoID: repoID, AutoFetch: ch.AutoFetch})
	})
	unsubscribe := func() {
		unsubscribeRepo()
		unsubscribeAutoFetch()
	}

	c.mu.Lock()
	if c.closed {
		// This connection's Close already ran while Open was identifying or subscribing. The caller still gets a correct
		// summary, but storing a hold now would leak it forever.
		c.mu.Unlock()
		unsubscribe()
		release()
		return entry.Summary, nil
	}
	if existing, ok := c.held[repoID]; ok {
		// Lost a race against a concurrent Open for the same repo (two repo.open requests on their own goroutines):
		// clean up the work just done.
		c.mu.Unlock()
		unsubscribe()
		release()
		return existing.entry.Summary, nil
	}
	c.held[repoID] = &hold{entry: entry, release: release, unsubscribe: unsubscribe}
	c.mu.Unlock()
	// Arms auto-fetch for the off-to-on direction: newRepoEntry sees the interval only at construction. No-op when
	// running or `disabled`, so N windows arm one timer. Skipped for an opted-out Conn; another connection may still arm it.
	if !c.noAutoFetch {
		entry.EnsureAutoFetch()
	}
	return entry.Summary, nil
}

func (c *Conn) alreadyHeld(repoID string) (*RepoEntry, bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	h, ok := c.held[repoID]
	if !ok {
		return nil, false
	}
	return h.entry, true
}

// RecordFailure writes one Operations-log record for a failure no running op covers (a graph load that died);
// no-op when this connection does not hold repoID.
func (c *Conn) RecordFailure(repoID, kind, message string) {
	if entry, ok := c.alreadyHeld(repoID); ok {
		entry.recordFailure(oplog.WithOrigin(context.Background(), c.Origin()), kind, c.ClientLabel, message)
	}
}

// Entry returns the held RepoEntry for per-repo requests that are not graph.* walks (commit detail, patches,
// blobs). False when repo.open has not run (ErrRepoNotHeld's condition).
func (c *Conn) Entry(repoID string) (*RepoEntry, bool) {
	return c.alreadyHeld(repoID)
}

// CloseRepo releases this connection's hold on repoID, reporting whether one existed (repo.close stays
// idempotent). Walks over repoID are disposed (git log killed) before the ref is released, so the refcount never reaches zero under a live walk.
func (c *Conn) CloseRepo(repoID string) bool {
	c.mu.Lock()
	h, ok := c.held[repoID]
	if ok {
		delete(c.held, repoID)
	}
	pair, hasWalk := c.walks[repoID]
	if hasWalk {
		delete(c.walks, repoID)
	}
	c.mu.Unlock()

	if hasWalk {
		disposePair(pair)
	}
	if !ok {
		return false
	}
	h.unsubscribe()
	h.release()
	return true
}

// Close releases every hold: bridge's disconnect teardown. Every walk (both slots) is disposed first, as in CloseRepo.
func (c *Conn) Close() {
	c.closeOnce.Do(func() { close(c.done) })

	c.mu.Lock()
	c.closed = true
	holds := c.held
	c.held = make(map[string]*hold)
	walks := c.walks
	c.walks = make(map[string]*walkPair)
	c.mu.Unlock()

	for _, pair := range walks {
		disposePair(pair)
	}
	for _, h := range holds {
		h.unsubscribe()
		h.release()
	}
}

func disposePair(pair *walkPair) {
	if pair.graph != nil {
		pair.graph.dispose()
	}
	if pair.review != nil {
		pair.review.dispose()
	}
}

// Walk returns repoID's Walk, created lazily and rebuilt (old disposed) when spec no longer matches. spec.Range
// nil picks the graph slot, non-nil the review slot. pageSize and precomputedTotal apply only to a fresh slot.
func (c *Conn) Walk(repoID string, gitPath string, spec porcelain.WalkSpec, pageSize int, precomputedTotal *int) (*Walk, error) {
	c.mu.Lock()

	if c.closed {
		c.mu.Unlock()
		return nil, ErrRepoNotHeld
	}
	h, ok := c.held[repoID]
	if !ok {
		c.mu.Unlock()
		return nil, ErrRepoNotHeld
	}

	pair, ok := c.walks[repoID]
	if !ok {
		pair = &walkPair{}
		c.walks[repoID] = pair
	}

	slot := &pair.graph
	if spec.Range != nil {
		slot = &pair.review
	}

	if *slot != nil && (*slot).matchesSpec(spec) {
		w := *slot
		c.mu.Unlock()
		return w, nil
	}

	// Swap under c.mu, dispose after unlocking: dispose takes the walk's lock, which a running Stream holds across a
	// page read, and the subscriber must never block behind it via c.mu.
	old := *slot
	w := newWalk(h.entry, gitPath, spec, pageSize, precomputedTotal)
	*slot = w
	c.mu.Unlock()

	if old != nil {
		old.dispose()
	}
	return w, nil
}

// walkForSlot is WalkFor/ReviewWalkFor's shared body: find repoID's pair, read one slot, create nothing.
func (c *Conn) walkForSlot(repoID string, slot func(*walkPair) *Walk) (*Walk, bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	pair, ok := c.walks[repoID]
	if !ok {
		return nil, false
	}
	if w := slot(pair); w != nil {
		return w, true
	}
	return nil, false
}

// WalkFor returns the existing graph walk for repoID, if any, without creating one.
func (c *Conn) WalkFor(repoID string) (*Walk, bool) {
	return c.walkForSlot(repoID, func(p *walkPair) *Walk { return p.graph })
}

// ReviewWalkFor returns the existing review (ranged) walk for repoID, if any, without creating one.
func (c *Conn) ReviewWalkFor(repoID string) (*Walk, bool) {
	return c.walkForSlot(repoID, func(p *walkPair) *Walk { return p.review })
}

// markWalksStale marks both slots stale for the refsChanged subscriber; never takes a walk's mu (must not block
// behind a page read). pair.graph/review are c.mu-protected: snapshot under c.mu, MarkStale (atomic) outside.
func (c *Conn) markWalksStale(repoID string) {
	c.mu.Lock()
	pair, ok := c.walks[repoID]
	var graph, review *Walk
	if ok {
		graph, review = pair.graph, pair.review
	}
	c.mu.Unlock()
	if !ok {
		return
	}
	if graph != nil {
		graph.MarkStale()
	}
	if review != nil {
		review.MarkStale()
	}
}
