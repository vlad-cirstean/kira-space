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

// ErrRepoNotHeld is returned by Conn.Walk when this connection holds no ref on repoID: repo.open
// must precede graph.* calls.
var ErrRepoNotHeld = errors.New("gitsession: repository is not open on this connection")

// ConnID identifies one accepted connection (the stream's minted session id).
type ConnID string

// AutoFetchEvent is the autoFetch.changed payload.
type AutoFetchEvent struct {
	RepoID    string                        `json:"repoId"`
	AutoFetch *gitpreflight.AutoFetchStatus `json:"autoFetch"`
}

// hold is one (connection, repository) pairing: the entry ref and its repo.changed subscription.
type hold struct {
	entry       *RepoEntry
	release     func()
	unsubscribe func()
}

// walkPair is the per-pair walk box with two slots, not a map keyed by range: the review view holds
// one review session.
type walkPair struct {
	graph  *Walk
	review *Walk
}

// Conn is one connection's private session state; Emit comes from bridge (layering) and runs on a
// subscriber's goroutine.
type Conn struct {
	ID       ConnID
	ClientID string
	// ClientLabel is the connection's clamped label, attributing oplog entries to this window.
	ClientLabel string
	// Module is the oplog module this connection's work is attributed to.
	Module string

	// emitMu guards emitFn: ForConn's goroutine starts before GitWindows calls SetEmit. Use SetEmit
	// and Emit only.
	emitMu sync.RWMutex
	emitFn func(method string, payload any)

	// noAutoFetch is set by the native git-graph mount's Conn before serving, so its repo.open
	// never arms auto-fetch.
	noAutoFetch bool

	mu     sync.Mutex
	held   map[string]*hold     // keyed by RepoID
	walks  map[string]*walkPair // keyed by RepoID; allocated by whichever walk is created first
	closed bool                 // set by Close, under mu with the held/walks swap
	// Requests run on their own goroutines, so a repo.open can finish after Close: Open's last
	// critical section releases rather than store an orphan hold.

	// done is the disconnect signal, closed once in Close, so a blocked AskCredential sees it
	// without reaching into bridge.
	done      chan struct{}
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

func NewConn(id ConnID, clientID, clientLabel string, emit func(method string, payload any)) *Conn {
	return &Conn{
		ID: id, ClientID: clientID, ClientLabel: clientLabel, emitFn: emit,
		held: make(map[string]*hold), walks: make(map[string]*walkPair),
		done: make(chan struct{}),
	}
}

// SetEmit installs this connection's Emit function; bridge's GitWindows calls it once (see emitMu).
func (c *Conn) SetEmit(fn func(method string, payload any)) {
	c.emitMu.Lock()
	c.emitFn = fn
	c.emitMu.Unlock()
}

// Emit calls the installed Emit function, or nothing if none yet.
func (c *Conn) Emit(method string, payload any) {
	c.emitMu.RLock()
	fn := c.emitFn
	c.emitMu.RUnlock()
	if fn != nil {
		fn(method, payload)
	}
}

func (c *Conn) Done() <-chan struct{} { return c.done }

// DisableAutoFetch opts this Conn's Opens out of arming auto-fetch; call once after NewConn, before
// dispatch.
func (c *Conn) DisableAutoFetch() { c.noAutoFetch = true }

func (c *Conn) RouteCredentials(fn func(ctx context.Context, req gitaskpass.Request) (string, bool)) {
	c.routeCred = fn
}

// AskCredential is this connection's gitaskpass.Prompter: it hands the prompt to the routed relay,
// ending the wait with ctx or the connection.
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

// Open acquires path's repository, then subscribes; a repeat RepoID releases its ref and returns
// the existing summary (RepoID needs Identify first).
func (c *Conn) Open(ctx context.Context, reg *Registry, gitPath, path string) (gitclient.RepoSummary, error) {
	// A noAutoFetch Conn must not arm a brand-new entry's auto-fetch timer either: AcquireQuiet is
	// Acquire minus that.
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
		// Mark before emitting: a client re-opening on repo.changed must not see a walk unaware
		// refs moved, or the review walk replays a stale store.
		if ev.Kind == string(gitclient.SignalRefsChanged) {
			c.markWalksStale(ev.RepoID)
		}
		c.Emit("repo.changed", ev)
	})
	unsubscribeAutoFetch := entry.autoFetch.changed.Subscribe(func(ch AutoFetchChange) {
		c.Emit("autoFetch.changed", AutoFetchEvent{RepoID: repoID, AutoFetch: ch.AutoFetch})
	})
	unsubscribe := func() {
		unsubscribeRepo()
		unsubscribeAutoFetch()
	}

	c.mu.Lock()
	if c.closed {
		// Close already ran while Open was identifying: a stored hold would leak forever.
		c.mu.Unlock()
		unsubscribe()
		release()
		return entry.Summary, nil
	}
	if existing, ok := c.held[repoID]; ok {
		// Lost a race against a concurrent Open for the same repo: clean up.
		c.mu.Unlock()
		unsubscribe()
		release()
		return existing.entry.Summary, nil
	}
	c.held[repoID] = &hold{entry: entry, release: release, unsubscribe: unsubscribe}
	c.mu.Unlock()
	// Arms auto-fetch for the off-to-on direction, since newRepoEntry reads the interval only at
	// construction; no-op when running or disabled or opted out.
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

// RecordFailure writes one Operations-log record for a failure no running op covers; no-op without
// a hold on repoID.
func (c *Conn) RecordFailure(repoID, kind, message string) {
	if entry, ok := c.alreadyHeld(repoID); ok {
		entry.recordFailure(oplog.WithOrigin(context.Background(), c.Origin()), kind, c.ClientLabel, message)
	}
}

// Entry returns the held RepoEntry for per-repo requests that are not graph.* walks; false before
// repo.open.
func (c *Conn) Entry(repoID string) (*RepoEntry, bool) {
	return c.alreadyHeld(repoID)
}

// CloseRepo releases this connection's hold on repoID, reporting whether one existed; walks are
// disposed first so the refcount never hits zero under one.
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

// Close releases every hold (bridge's disconnect teardown), disposing every walk first.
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

// Walk returns repoID's Walk, created lazily and rebuilt when spec no longer matches; spec.Range
// nil picks the graph slot, else the review slot.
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

	// Swap under c.mu, dispose after unlocking: dispose takes the walk's lock, which a running
	// Stream holds across a page read.
	old := *slot
	w := newWalk(h.entry, gitPath, spec, pageSize, precomputedTotal)
	*slot = w
	c.mu.Unlock()

	if old != nil {
		old.dispose()
	}
	return w, nil
}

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

// WalkFor returns the existing graph walk for repoID, if any, creating none.
func (c *Conn) WalkFor(repoID string) (*Walk, bool) {
	return c.walkForSlot(repoID, func(p *walkPair) *Walk { return p.graph })
}

// ReviewWalkFor returns the existing review walk for repoID, if any, creating none.
func (c *Conn) ReviewWalkFor(repoID string) (*Walk, bool) {
	return c.walkForSlot(repoID, func(p *walkPair) *Walk { return p.review })
}

// markWalksStale marks both slots stale without taking a walk's mu: snapshot under c.mu, MarkStale
// outside.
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
