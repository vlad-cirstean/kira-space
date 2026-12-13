package client

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"slices"
	"sync"
	"sync/atomic"
	"time"

	"github.com/cenkalti/backoff/v5"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
)

// State of the link to one runner.
type State int

const (
	StateConnecting   State = iota // first dial in progress
	StateConnected                 // handshaken, sessions attached
	StateReconnecting              // link lost, dialing again
	StateOffline                   // OfflineAfter dials failed in a row; still retrying
	StateFailed                    // the runner refused us (version); no retry
	StateClosed                    // Close was called
)

func (s State) String() string {
	return [...]string{"connecting", "connected", "reconnecting", "offline", "failed", "closed"}[s]
}

// Errors a Session ends with.
var (
	ErrSuperseded = errors.New("runner session attached by another client")
	ErrAhead      = errors.New("runner journal is behind the client view")
	ErrClosed     = errors.New("runner client closed")
	ErrNotLinked  = errors.New("runner not connected")
	ErrOpen       = errors.New("runner session already open")
)

// SeqStore persists the highest seq applied per session (the runner_sessions table).
type SeqStore interface {
	LastSeq(session string) (uint64, error)
	SetLastSeq(session string, seq uint64) error
}

// Handler applies one record. It is called in seq order, never twice for one seq, and returns
// before the next record is read. An error ends the session without persisting or acking it.
type Handler interface{ Apply(*proto.Record) error }

// Repainter is a Handler that also takes the records a session already applied, before a restart,
// in order. OpenRepaint feeds them to Repaint; they never reach Apply and never move the cursor.
type Repainter interface{ Repaint(*proto.Record) error }

// HandlerFunc adapts a function to Handler.
type HandlerFunc func(*proto.Record) error

func (f HandlerFunc) Apply(r *proto.Record) error { return f(r) }

// Config configures a Client.
type Config struct {
	Transport transport.Transport
	Store     SeqStore
	Options   Options
	// Backoff makes the redial schedule; nil means exponential 100 ms to 5 s with jitter.
	Backoff func() backoff.BackOff
	// OfflineAfter is how many failed dials in a row turn the state to offline. Default 3.
	OfflineAfter int
	// OnState is called from the client's own goroutine on every state change, in order.
	OnState func(State, error)
	// Intercept sits between frame decode and dispatch on every attach stream: it gets each
	// Record and Detached and returns what the session then applies. Nil passes messages through.
	// The fault suite uses it to reorder and duplicate; the client trusts the link's order, so a
	// record arriving below the applied seq is dropped.
	Intercept func(proto.Message) []proto.Message
	Log       *slog.Logger
}

func (c *Config) defaults() {
	if c.Backoff == nil {
		c.Backoff = func() backoff.BackOff {
			return &backoff.ExponentialBackOff{
				InitialInterval:     100 * time.Millisecond,
				RandomizationFactor: 0.5,
				Multiplier:          2,
				MaxInterval:         5 * time.Second,
			}
		}
	}
	if c.OfflineAfter <= 0 {
		c.OfflineAfter = 3
	}
	if c.Log == nil {
		c.Log = slog.Default()
	}
	userHook := c.Options.OnAsyncError
	c.Options.OnAsyncError = func(e *proto.Error) {
		c.Log.Warn("runner rejected a request", "code", e.Code, "message", e.Message)
		if userHook != nil {
			userHook(e)
		}
	}
}

// Client keeps one runner link alive: it redials with backoff, reattaches every open session from
// its last applied seq, and drops records it already applied.
type Client struct {
	cfg    Config
	ctx    context.Context
	cancel context.CancelFunc
	run    sync.WaitGroup // the connect loop
	pumps  sync.WaitGroup // one per attached session per link

	mu       sync.Mutex
	state    State
	stateErr error
	conn     *Conn
	changed  chan struct{} // closed and replaced on every state change
	sessions map[string]*Session
	owner    string // names this client in Attach, so the runner can tell its stale links apart
	gen      uint64 // links attached so far
	// leaving is set before a StopAll with exit: the daemon closes the link on purpose, and a
	// redial would start a fresh daemon before Close lands.
	leaving atomic.Bool
}

// New starts connecting. It never blocks; watch State or call Wait.
func New(cfg Config) *Client {
	cfg.defaults()
	ctx, cancel := context.WithCancel(context.Background())
	c := &Client{cfg: cfg, ctx: ctx, cancel: cancel, changed: make(chan struct{}), owner: ids.NewID()}
	c.run.Add(1)
	go c.loop()
	return c
}

// State is the current link state and the error behind offline or failed.
func (c *Client) State() (State, error) {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.state, c.stateErr
}

// Close ends the link and every session handle. Agents keep running in the daemon.
func (c *Client) Close() {
	c.cancel()
	c.run.Wait()
}

func (c *Client) setState(s State, err error) {
	c.mu.Lock()
	c.state, c.stateErr = s, err
	close(c.changed)
	c.changed = make(chan struct{})
	c.mu.Unlock()
	c.cfg.Log.Debug("runner state", "transport", c.cfg.Transport.Name(), "state", s.String())
	if c.cfg.OnState != nil {
		c.cfg.OnState(s, err)
	}
}

// Wait blocks until a live link exists. A failed or closed client returns its error.
func (c *Client) Wait(ctx context.Context) (*Conn, error) {
	for {
		c.mu.Lock()
		conn, st, ch := c.conn, c.state, c.changed
		err := c.stateErr
		c.mu.Unlock()
		switch {
		case st == StateClosed:
			return nil, ErrClosed
		case st == StateFailed:
			return nil, err
		case st == StateConnected && conn != nil:
			select {
			case <-conn.Done():
			default:
				return conn, nil
			}
		}
		select {
		case <-ch:
		case <-ctx.Done():
			return nil, ctx.Err()
		}
	}
}

// live is the current link without waiting.
func (c *Client) live() (*Conn, error) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.conn == nil || c.state != StateConnected {
		return nil, ErrNotLinked
	}
	return c.conn, nil
}

// onLink runs fn on a live link and, when the link dies mid-request, again on the next one.
// Only idempotent requests belong here.
func (c *Client) onLink(ctx context.Context, fn func(*Conn) error) error {
	for {
		conn, err := c.Wait(ctx)
		if err != nil {
			return err
		}
		if err = fn(conn); errors.Is(err, ErrLinkLost) && ctx.Err() == nil {
			continue
		}
		return err
	}
}

// Start spawns a session on the runner. It is idempotent on the id, so a request cut by a link
// drop is sent again on the next link.
func (c *Client) Start(ctx context.Context, spec proto.SpawnSpec) (sp *proto.Spawned, err error) {
	err = c.onLink(ctx, func(conn *Conn) (e error) { sp, e = conn.Start(ctx, spec); return })
	return sp, err
}

// List returns every session the runner holds.
func (c *Client) List(ctx context.Context) (out []proto.SessionInfo, err error) {
	err = c.onLink(ctx, func(conn *Conn) (e error) { out, e = conn.List(ctx); return })
	return out, err
}

// Live lists the sessions whose child still runs.
func (c *Client) Live(ctx context.Context) ([]proto.SessionInfo, error) {
	all, err := c.List(ctx)
	if err != nil {
		return nil, err
	}
	return slices.DeleteFunc(all, func(i proto.SessionInfo) bool { return !i.Running }), nil
}

// StopAll ends every running session on the runner and returns their ids. A request cut by a link
// drop is sent again on the next link: a second call stops nothing new. With exit the daemon
// closes after answering: the request is sent once on the live link, a link lost under it counts
// as done, and the client closes itself, since redialing would start a daemon again.
func (c *Client) StopAll(ctx context.Context, grace time.Duration, exit bool) (ids []string, err error) {
	if !exit {
		err = c.onLink(ctx, func(conn *Conn) (e error) { ids, e = conn.StopAll(ctx, grace, false); return })
		return ids, err
	}
	conn, err := c.live()
	if err != nil {
		return nil, err
	}
	c.leaving.Store(true)
	ids, err = conn.StopAll(ctx, grace, true)
	if err == nil || errors.Is(err, ErrLinkLost) {
		c.Close()
		return ids, nil
	}
	c.leaving.Store(false)
	return ids, err
}

// HookEnv asks where the agent of terminal reaches the daemon's hook endpoint.
func (c *Client) HookEnv(ctx context.Context, terminal string) (env *proto.HookEnvReply, err error) {
	err = c.onLink(ctx, func(conn *Conn) (e error) { env, e = conn.HookEnv(ctx, terminal); return })
	return env, err
}

// Forget deletes an exited session on the runner. A session already gone counts as done, which
// makes a retry after a link drop safe.
func (c *Client) Forget(ctx context.Context, session string) error {
	err := c.onLink(ctx, func(conn *Conn) error { return conn.Forget(ctx, session) })
	var pe *proto.Error
	if errors.As(err, &pe) && pe.Code == proto.CodeNoSession {
		return nil
	}
	return err
}

// Signal sends sig to a session's process group with no attach, so a session this client cannot
// follow can still be stopped. Offline it fails at once.
func (c *Client) Signal(session string, sig int) error {
	return c.send(&proto.Signal{Session: session, Sig: sig})
}

// send writes a fire-and-forget message; offline it fails at once, so typing never queues.
func (c *Client) send(m proto.Message) error {
	conn, err := c.live()
	if err != nil {
		return err
	}
	return conn.Send(m)
}

// loop is the reconnect state machine: dial with backoff, attach, wait for the link to die,
// repeat. Only this goroutine changes state, except Closed after the loop ends.
func (c *Client) loop() {
	defer c.run.Done()
	first := true
	for {
		conn, err := c.connect(first)
		if err != nil {
			c.drop()
			if c.ctx.Err() != nil {
				c.setState(StateClosed, nil)
				c.endSessions(ErrClosed)
			} else {
				c.setState(StateFailed, err)
				c.endSessions(err)
			}
			return
		}
		first = false
		if c.ctx.Err() != nil {
			// Closed while dialing: an Attach sent now could land after a replacement client's
			// and supersede it.
			_ = conn.Close()
			c.drop()
			c.setState(StateClosed, nil)
			c.endSessions(ErrClosed)
			return
		}
		c.attach(conn)
		select {
		case <-conn.Done():
		case <-c.ctx.Done():
		}
		_ = conn.Close()
		c.drop()
		if c.ctx.Err() != nil || c.leaving.Load() {
			c.setState(StateClosed, nil)
			c.endSessions(ErrClosed)
			return
		}
		c.setState(StateReconnecting, conn.Err())
	}
}

// connect dials until it succeeds. A refused handshake is permanent: retrying cannot help.
func (c *Client) connect(first bool) (*Conn, error) {
	fails := 0
	return backoff.Retry(c.ctx, func() (*Conn, error) {
		conn, err := Dial(c.ctx, c.cfg.Transport, c.cfg.Options)
		if err == nil {
			return conn, nil
		}
		var rej *proto.RejectError
		if errors.As(err, &rej) || errors.Is(err, proto.ErrBadMagic) {
			return nil, backoff.Permanent(err)
		}
		fails++
		c.cfg.Log.Info("runner dial failed", "transport", c.cfg.Transport.Name(), "attempt", fails, "err", err.Error())
		switch {
		case fails >= c.cfg.OfflineAfter:
			c.setStateOnce(StateOffline, err)
		case !first:
			c.setStateOnce(StateReconnecting, err)
		}
		return nil, err
	}, backoff.WithBackOff(c.cfg.Backoff()), backoff.WithMaxElapsedTime(0))
}

// setStateOnce skips a repeat of the current state.
func (c *Client) setStateOnce(s State, err error) {
	c.mu.Lock()
	same := c.state == s
	c.mu.Unlock()
	if !same {
		c.setState(s, err)
	}
}

// attach publishes conn and starts a pump for every open session.
func (c *Client) attach(conn *Conn) {
	c.mu.Lock()
	c.gen++
	conn.owner, conn.gen = c.owner, c.gen
	c.conn = conn
	for _, s := range c.sessions {
		c.startPump(s, conn)
	}
	c.mu.Unlock()
	c.setState(StateConnected, nil)
}

// drop unpublishes the dead link and waits for its pumps. After it returns no pump runs, so a
// session never has two.
func (c *Client) drop() {
	c.mu.Lock()
	c.conn = nil
	c.mu.Unlock()
	c.pumps.Wait()
}

// startPump needs c.mu.
func (c *Client) startPump(s *Session, conn *Conn) {
	c.pumps.Add(1)
	go func() {
		defer c.pumps.Done()
		s.pump(conn)
	}()
}

// Open attaches a session from its stored last seq and applies records through h until it exits,
// is superseded, fails or is closed. It survives link loss: the pump restarts on each new link.
func (c *Client) Open(id string, h Handler) (*Session, error) { return c.open(id, h, false) }

// OpenRepaint is Open whose first attach replays the session's journal from seq 1: records at or
// below the stored last seq go to h.Repaint when h is a Repainter, else are dropped as in Open. A
// drop after that attach resumes from last+1.
func (c *Client) OpenRepaint(id string, h Handler) (*Session, error) { return c.open(id, h, true) }

func (c *Client) open(id string, h Handler, repaint bool) (*Session, error) {
	last, err := c.cfg.Store.LastSeq(id)
	if err != nil {
		return nil, fmt.Errorf("runner session %s: load last seq: %w", id, err)
	}
	s := &Session{c: c, id: id, h: h, last: last, repaintFrom: repaint && last > 0, done: make(chan struct{})}
	c.mu.Lock()
	defer c.mu.Unlock()
	switch {
	case c.state == StateFailed:
		return nil, c.stateErr
	case c.state == StateClosed || c.ctx.Err() != nil:
		return nil, ErrClosed
	}
	if _, dup := c.sessions[id]; dup {
		return nil, fmt.Errorf("%w: %s", ErrOpen, id)
	}
	if c.sessions == nil {
		c.sessions = newSessionMap()
	}
	c.sessions[id] = s
	// attach publishes c.conn and starts pumps under this lock, before the state turns Connected;
	// keying on the state here would leave a session opened in between with no pump.
	if c.conn != nil {
		c.startPump(s, c.conn)
	}
	return s, nil
}

// endSessions finishes every open session: no link will ever serve them again.
func (c *Client) endSessions(err error) {
	c.mu.Lock()
	open := make([]*Session, 0, len(c.sessions))
	for _, s := range c.sessions {
		open = append(open, s)
	}
	c.mu.Unlock()
	for _, s := range open {
		s.finish(err)
	}
}

func (c *Client) remove(s *Session) {
	c.mu.Lock()
	if c.sessions[s.id] == s {
		delete(c.sessions, s.id)
	}
	c.mu.Unlock()
}

func newSessionMap() map[string]*Session { return map[string]*Session{} }
