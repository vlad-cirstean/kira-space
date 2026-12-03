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

// ErrRepoNotHeld is returned by Conn.Walk when this connection has no open hold on repoID —
// repo.open must precede any graph.* call, exactly as it must for every other per-repo request.
var ErrRepoNotHeld = errors.New("gitsession: repository is not open on this connection")

// ConnID identifies one accepted connection — the stream's own minted session id, opaque here.
type ConnID string

// autoFetchEvent is autoFetch.changed's wire payload.
type autoFetchEvent struct {
	RepoID    string                        `json:"repoId"`
	AutoFetch *gitpreflight.AutoFetchStatus `json:"autoFetch"`
}

// hold is one (connection, repository) pairing: the ref this connection took on the entry, and the
// subscription that delivers repo.changed to it.
type hold struct {
	entry       *RepoEntry
	release     func()
	unsubscribe func()
}

// walkPair is SPEC's per-(connection, repository) walk box, read literally: "log session, commit
// store, dictionary marks, scroll/paging state, the active review-range walk if any". Two slots,
// never a map keyed by range — SPEC is explicit that the review view holds exactly one review
// session, and reviewing another branch replaces its contents rather than opening a second view.
type walkPair struct {
	graph  *Walk
	review *Walk
}

// Conn is one connection's private session state — SPEC Conn box, minus Walk. Emit is supplied by
// bridge so this package never imports bridge (SPEC layering rule); it is called from a
// subscriber's own goroutine, never from the watcher's.
type Conn struct {
	ID       ConnID
	ClientID string
	// ClientLabel is the connection's own clamped label, attributing oplog entries to this window.
	ClientLabel string
	// Module is the oplog module this connection's work is attributed to (git, vscode or ade).
	Module string

	// emitMu guards emitFn: ForConn's repoSettings.changed goroutine starts before GitWindows calls
	// SetEmit, a data race on a bare field. Use SetEmit and Emit only.
	emitMu sync.RWMutex
	emitFn func(method string, payload any)

	// noAutoFetch is the opt-out set by the native git-graph mount's Conn before serving, so its repo.open
	// never arms auto-fetch (docs/ARCHITECTURE.md "Git graph in the native workspace"). Plain field, set
	// before concurrent Open. RepoEntry is shared, so another connection may still have armed it.
	noAutoFetch bool

	mu     sync.Mutex
	held   map[string]*hold     // RepoID -> hold
	walks  map[string]*walkPair // RepoID -> walkPair (D3), allocated lazily by whichever walk is created first
	closed bool                 // set by Close, inside the same critical section that swaps held/walks (D3) —
	// Requests run on their own goroutines, so a repo.open can, and reproducibly does, complete
	// after Close already ran. Open's final critical section checks this and releases rather than stores a
	// hold on a connection that is already gone (F1) — the hold would otherwise never be released by
	// anyone: Close already swapped in the maps it stored into.

	// done is G7 / own disconnect signal — closed once, in Close, so a blocked credential waiter
	// (AskCredential's own select) can observe this connection going away without ever reaching
	// into the bridge, which this package must stay under (SPEC layering rule).
	done chan struct{}
	// routeCred answers every credential prompt this connection raises (RouteCredentials).
	routeCred func(ctx context.Context, req gitaskpass.Request) (string, bool)
	closeOnce sync.Once
}

// NewConn constructs a Conn with an empty hold set.
// Origin is the op-log attribution for work this connection's user asked for.
func (c *Conn) Origin() oplog.Origin {
	m := c.Module
	if m == "" {
		m = oplog.ModuleApp
	}
	return oplog.Origin{Module: m, Trigger: oplog.TriggerUser, Label: c.ClientLabel}
}

func NewConn(id ConnID, clientID, clientLabel string, emit func(method string, payload any)) *Conn {
	return &Conn{
		ID: id, ClientID: clientID, ClientLabel: clientLabel, emitFn: emit,
		held: make(map[string]*hold), walks: make(map[string]*walkPair),
		done: make(chan struct{}),
	}
}

// SetEmit installs (or replaces) this connection's Emit function — bridge's GitWindows calls this
// once, right after the Conn exists (F9's own doc comment on emitMu).
func (c *Conn) SetEmit(fn func(method string, payload any)) {
	c.emitMu.Lock()
	c.emitFn = fn
	c.emitMu.Unlock()
}

// Emit calls this connection's currently installed Emit function, silently doing nothing if none
// is installed yet — every call site used to repeat that "check for nil, then call" pattern
// itself, directly against the bare field this method replaces.
func (c *Conn) Emit(method string, payload any) {
	c.emitMu.RLock()
	fn := c.emitFn
	c.emitMu.RUnlock()
	if fn != nil {
		fn(method, payload)
	}
}

// Done reports this connection's own disconnect signal — closed exactly once, by Close.
func (c *Conn) Done() <-chan struct{} { return c.done }

// DisableAutoFetch opts this Conn's Opens out of arming auto-fetch. Call once after NewConn, before any
// request dispatch; the go statement per request goroutine gives the happens-before, so no lock.
func (c *Conn) DisableAutoFetch() { c.noAutoFetch = true }

// RouteCredentials sets where every credential prompt this connection raises goes.
func (c *Conn) RouteCredentials(fn func(ctx context.Context, req gitaskpass.Request) (string, bool)) {
	c.routeCred = fn
}

// AskCredential is this connection's own gitaskpass.Prompter implementation: it hands the prompt to
// the routed relay and ends the wait when ctx (the op's own cancellation) or this connection ends.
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

// Open acquires path's repository and subscribes this connection; idempotent per (Conn, RepoID): a repeat
// releases the ref it took and returns the existing summary. RepoID is known only after Identify inside
// Acquire, so acquire then release (identifying under the lock would serialise every Open).
func (c *Conn) Open(ctx context.Context, reg *Registry, gitPath, path string) (gitclient.RepoSummary, error) {
	// C13-10: a noAutoFetch Conn (the native git-graph mount) must never be what arms a BRAND-NEW
	// entry's auto-fetch timer either — AcquireQuiet is Acquire with exactly that one difference.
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
		// Mark before emitting: a client re-opening its stream on repo.changed must not see a walk not yet
		// told refs moved. Marks the graph and review walks; the review walk persists across hide/show and
		// would otherwise replay a stale store.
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
		// This connection's Close already ran (and swapped in the fresh maps below) while this
		// Open was still identifying the repository or subscribing. The repository was identified —
		// the caller gets a correct summary back — but nothing must be stored: storing a hold here
		// would leak it forever.
		c.mu.Unlock()
		unsubscribe()
		release()
		return entry.Summary, nil
	}
	if existing, ok := c.held[repoID]; ok {
		// Lost a race against a concurrent Open for the same repo on this connection (two
		// repo.open requests dispatched on their own goroutines) — clean up the
		// work just done rather than leaking it.
		c.mu.Unlock()
		unsubscribe()
		release()
		return existing.entry.Summary, nil
	}
	c.held[repoID] = &hold{entry: entry, release: release, unsubscribe: unsubscribe}
	c.mu.Unlock()
	// Arms auto-fetch for the off-to-on direction: newRepoEntry sees the interval only at construction.
	// No-op when running or `disabled`, so N windows arm one timer. Skipped for an opted-out Conn (native
	// mount); RepoEntry is shared, so another connection may still arm it.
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

// RecordFailure writes one Operations-log record for a failure no running op covers (a graph load
// that died). It does nothing when this connection does not hold repoID.
func (c *Conn) RecordFailure(repoID, kind, message string) {
	if entry, ok := c.alreadyHeld(repoID); ok {
		entry.recordFailure(oplog.WithOrigin(context.Background(), c.Origin()), kind, c.ClientLabel, message)
	}
}

// Entry returns the held RepoEntry for per-repo requests that are not graph.* walks (commit detail,
// patches, blobs: facts about the repository, not one walk). False under ErrRepoNotHeld's condition:
// repo.open must precede.
func (c *Conn) Entry(repoID string) (*RepoEntry, bool) {
	return c.alreadyHeld(repoID)
}

// CloseRepo releases this connection's hold on repoID, if any, reporting whether one was present —
// the RPC ignores the bool and answers {} either way, preserving repo.close's idempotency. Any
// walk over repoID is disposed (its git log process killed) before the ref is released, so
// the registry's refcount can never reach zero while a walk still holds a process against it.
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

// Close releases every hold this connection has — bridge's disconnect teardown (SPEC: "release
// its RepoEntry refcounts"). Every walk (both slots of every pair) is disposed first, same ordering
// as CloseRepo.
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

// disposePair disposes both slots of pair, whichever are non-nil.
func disposePair(pair *walkPair) {
	if pair.graph != nil {
		pair.graph.dispose()
	}
	if pair.review != nil {
		pair.review.dispose()
	}
}

// Walk returns this connection's Walk for repoID, created lazily and rebuilt (old disposed) when spec no
// longer matches. spec.Range nil selects the graph slot, non-nil the review slot (one walkPair per repo; a
// second review replaces the first). pageSize and precomputedTotal apply only to a freshly built slot.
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

	// Swap the slot under c.mu, dispose the old walk after unlocking: dispose takes the walk's lock, which
	// a running Stream holds across a page read, and holding c.mu would stall every other c.mu user (the
	// subscriber must never block behind a page read).
	old := *slot
	w := newWalk(h.entry, gitPath, spec, pageSize, precomputedTotal)
	*slot = w
	c.mu.Unlock()

	if old != nil {
		old.dispose()
	}
	return w, nil
}

// walkForSlot is WalkFor/ReviewWalkFor's shared body (I2-47): locate repoID's walk pair, then read
// one of its two slots via slot, without creating either.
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

// WalkFor returns this connection's existing GRAPH walk for repoID, if any, without creating one.
func (c *Conn) WalkFor(repoID string) (*Walk, bool) {
	return c.walkForSlot(repoID, func(p *walkPair) *Walk { return p.graph })
}

// ReviewWalkFor returns this connection's existing REVIEW (ranged) walk for repoID, if any,
// without creating one.
func (c *Conn) ReviewWalkFor(repoID string) (*Walk, bool) {
	return c.walkForSlot(repoID, func(p *walkPair) *Walk { return p.review })
}

// markWalksStale marks both slots of the pair stale for the refsChanged subscriber. Never takes a walk's mu
// (must not block behind a page read). pair.graph/review are c.mu-protected: snapshot into locals under
// c.mu, call MarkStale (atomic store) outside.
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
