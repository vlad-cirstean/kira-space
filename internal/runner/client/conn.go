// Package client is the desktop side of the runner protocol: one handshaken link (Conn), a
// reconnecting Client that keeps attached sessions applied exactly once and in order, and the
// Launcher that installs and starts the local daemon.
package client

import (
	"bufio"
	"context"
	"errors"
	"fmt"
	"io"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/pack"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
	"github.com/xtaci/smux"
)

// ErrLinkLost ends a request whose link died before the answer arrived.
var ErrLinkLost = errors.New("runner link lost")

// Options set the handshake. Zero Proto and MinProto mean proto.CurrentProto.
type Options struct {
	KiraVersion string
	Proto       uint
	MinProto    uint
	// OnAsyncError receives errors for requests that carry no id (Input, Resize, Signal, Ack,
	// HookReply). Nil drops them.
	OnAsyncError func(*proto.Error)
	// OnPeerStream makes this client the desktop: the runner may open streams to it (reverse pack
	// streams). It gets each stream's first frame and the stream, runs in its own goroutine, and
	// ends the exchange by returning; the stream is closed after. Nil means no desktop role.
	OnPeerStream func(ctx context.Context, first proto.Message, st pack.HalfCloser)
}

// Conn is one handshaken, multiplexed link to a daemon. It dies with its link and is never
// reused: reconnecting means a new Conn.
type Conn struct {
	opts Options
	mux  *smux.Session
	ctl  *smux.Stream
	info *proto.HelloAck

	wmu sync.Mutex // serialises control-stream writes

	// owner and gen name this link in every Attach; the client sets them before any pump runs.
	owner string
	gen   uint64

	peerCtx    context.Context // ends with the link; handed to OnPeerStream
	peerCancel context.CancelFunc

	mu      sync.Mutex
	nextReq uint
	pending map[uint]chan proto.Message
	err     error
	done    chan struct{}
}

// Dial opens a link through t, runs the handshake and opens the control stream. A runner that
// rejects the handshake gives *proto.RejectError.
func Dial(ctx context.Context, t transport.Transport, o Options) (*Conn, error) {
	if o.Proto == 0 {
		o.Proto = proto.CurrentProto
	}
	if o.MinProto == 0 {
		o.MinProto = proto.CurrentProto
	}
	link, err := t.Dial(ctx)
	if err != nil {
		return nil, fmt.Errorf("dial %s: %w", t.Name(), err)
	}
	ack, err := proto.ClientHandshake(ctx, link, proto.Hello{Proto: o.Proto, MinProto: o.MinProto, KiraVersion: o.KiraVersion})
	if err != nil {
		_ = link.Close()
		return nil, err
	}
	mux, err := proto.NewClientSession(link)
	if err != nil {
		_ = link.Close()
		return nil, err
	}
	ctl, err := proto.OpenControl(mux)
	if err != nil {
		_ = mux.Close()
		return nil, err
	}
	c := &Conn{opts: o, mux: mux, ctl: ctl, info: ack, pending: newPending(), done: make(chan struct{})}
	c.peerCtx, c.peerCancel = context.WithCancel(context.Background())
	go c.readLoop()
	if o.OnPeerStream != nil {
		go c.peerLoop()
		if _, err := c.call(ctx, func(req uint) proto.Message {
			return &proto.Serve{Req: req, Role: proto.RoleDesktop}
		}); err != nil {
			c.fail(err)
			return nil, err
		}
	}
	return c, nil
}

// Info is the runner's HelloAck: its version and host.
func (c *Conn) Info() *proto.HelloAck { return c.info }

// Done closes when the link is gone; Err then says why.
func (c *Conn) Done() <-chan struct{} { return c.done }

func (c *Conn) Err() error {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.err
}

// Close ends the link. Agents stay in the daemon.
func (c *Conn) Close() error {
	c.fail(errClosed)
	return nil
}

var errClosed = errors.New("runner conn closed")

// fail records the first error, closes the link and wakes every waiting request.
func (c *Conn) fail(err error) {
	c.mu.Lock()
	if c.err != nil {
		c.mu.Unlock()
		return
	}
	c.err = err
	close(c.done)
	c.mu.Unlock()
	c.peerCancel()
	_ = c.mux.Close()
}

// readLoop routes control-stream replies to waiting requests by id.
func (c *Conn) readLoop() {
	br := bufio.NewReader(c.ctl)
	for {
		m, err := proto.ReadFrame(br)
		var unknown *proto.UnknownTypeError
		if errors.As(err, &unknown) {
			continue
		}
		if err != nil {
			c.fail(fmt.Errorf("%w: %v", ErrLinkLost, err))
			return
		}
		req, ok := replyID(m)
		if !ok {
			continue
		}
		c.mu.Lock()
		ch := c.pending[req]
		delete(c.pending, req)
		c.mu.Unlock()
		switch {
		case ch != nil:
			ch <- m // buffered 1
		case req == 0:
			if e, ok := m.(*proto.Error); ok && c.opts.OnAsyncError != nil {
				c.opts.OnAsyncError(e)
			}
		}
	}
}

// replyID is the request id of a reply message; ok is false for messages that are not replies.
func replyID(m proto.Message) (uint, bool) {
	switch m := m.(type) {
	case *proto.Error:
		return m.ReqID, true
	case *proto.Spawned:
		return m.Req, true
	case *proto.SessionList:
		return m.Req, true
	case *proto.HookEnvReply:
		return m.Req, true
	case *proto.MCPEnvReply:
		return m.Req, true
	case *proto.Forgotten:
		return m.Req, true
	case *proto.DebugInfo:
		return m.Req, true
	case *proto.Served:
		return m.Req, true
	}
	return 0, false
}

func (c *Conn) send(w func() error) error {
	c.wmu.Lock()
	defer c.wmu.Unlock()
	if err := w(); err != nil {
		c.fail(fmt.Errorf("%w: %v", ErrLinkLost, err))
		return ErrLinkLost
	}
	return nil
}

// Send writes a message that has no reply (Input, Resize, Signal, HookReply). A failure on the
// runner side arrives through Options.OnAsyncError.
func (c *Conn) Send(m proto.Message) error {
	return c.send(func() error { return proto.WriteFrame(c.ctl, m) })
}

// call sends the request build makes for a fresh id and waits for its reply. *proto.Error replies
// come back as the error.
func (c *Conn) call(ctx context.Context, build func(req uint) proto.Message) (proto.Message, error) {
	ch := make(chan proto.Message, 1)
	c.mu.Lock()
	if c.err != nil {
		c.mu.Unlock()
		return nil, ErrLinkLost
	}
	c.nextReq++
	req := c.nextReq
	c.pending[req] = ch
	c.mu.Unlock()
	forget := func() {
		c.mu.Lock()
		delete(c.pending, req)
		c.mu.Unlock()
	}
	if err := c.Send(build(req)); err != nil {
		forget()
		return nil, err
	}
	select {
	case m := <-ch:
		if e, ok := m.(*proto.Error); ok {
			return nil, e
		}
		return m, nil
	case <-c.done:
		forget()
		return nil, ErrLinkLost
	case <-ctx.Done():
		forget()
		return nil, ctx.Err()
	}
}

// Start spawns a session; it is idempotent on the session id, so a retry after a link drop never
// starts a second agent.
func (c *Conn) Start(ctx context.Context, spec proto.SpawnSpec) (*proto.Spawned, error) {
	m, err := c.call(ctx, func(req uint) proto.Message { return &proto.Spawn{Req: req, SpawnSpec: spec} })
	if err != nil {
		return nil, err
	}
	return m.(*proto.Spawned), nil
}

// List returns every session the runner holds.
func (c *Conn) List(ctx context.Context) ([]proto.SessionInfo, error) {
	m, err := c.call(ctx, func(req uint) proto.Message { return &proto.List{Req: req} })
	if err != nil {
		return nil, err
	}
	return m.(*proto.SessionList).Sessions, nil
}

// StopAll ends every running session (hangup, kill after grace; 0 takes the daemon's default)
// and returns the ids it stopped. With exit the daemon closes after the answer. It runs on its
// own stream, so a stop of several seconds never holds the control stream.
func (c *Conn) StopAll(ctx context.Context, grace time.Duration, exit bool) ([]string, error) {
	m, err := c.roundTrip(ctx, &proto.StopAll{Req: 1, GraceMs: uint32(grace.Milliseconds()), Exit: exit})
	if err != nil {
		return nil, err
	}
	done, ok := m.(*proto.StoppedAll)
	if !ok {
		return nil, fmt.Errorf("runner stop all: unexpected reply %T", m)
	}
	return done.Sessions, nil
}

// HookEnv asks where the agent of terminal reaches the daemon's hook endpoint.
func (c *Conn) HookEnv(ctx context.Context, terminal string) (*proto.HookEnvReply, error) {
	m, err := c.call(ctx, func(req uint) proto.Message { return &proto.HookEnv{Req: req, Terminal: terminal} })
	if err != nil {
		return nil, err
	}
	return m.(*proto.HookEnvReply), nil
}

// Forget deletes an exited session and its journal on the runner.
func (c *Conn) Forget(ctx context.Context, session string) error {
	_, err := c.call(ctx, func(req uint) proto.Message { return &proto.Forget{Req: req, Session: session} })
	return err
}

// Debug reads the daemon's goroutine, descriptor and session counts. The daemon answers only when
// it runs with KIRA_RUNNER_DEBUG=1.
func (c *Conn) Debug(ctx context.Context) (*proto.DebugInfo, error) {
	m, err := c.call(ctx, func(req uint) proto.Message { return &proto.Debug{Req: req} })
	if err != nil {
		return nil, err
	}
	return m.(*proto.DebugInfo), nil
}

// AttachStream is one session's record stream.
type AttachStream struct {
	st  io.ReadWriteCloser
	br  *bufio.Reader
	wmu sync.Mutex
}

// Attach opens a record stream from fromSeq. A second attach for the session supersedes it.
func (c *Conn) Attach(session string, fromSeq uint64) (*AttachStream, error) {
	st, err := c.mux.OpenStream()
	if err != nil {
		c.fail(fmt.Errorf("%w: %v", ErrLinkLost, err))
		return nil, ErrLinkLost
	}
	a := &AttachStream{st: st, br: bufio.NewReader(st)}
	if err := proto.WriteFrame(st, &proto.Attach{Session: session, FromSeq: fromSeq, Owner: c.owner, Gen: c.gen}); err != nil {
		_ = st.Close()
		return nil, fmt.Errorf("%w: %v", ErrLinkLost, err)
	}
	return a, nil
}

// Next returns the next *proto.Record, or the final *proto.Detached. A stream that ends without
// Detached gives an error: the link is gone.
func (a *AttachStream) Next() (proto.Message, error) {
	for {
		m, err := proto.ReadFrame(a.br)
		var unknown *proto.UnknownTypeError
		if errors.As(err, &unknown) {
			continue
		}
		if err != nil {
			return nil, fmt.Errorf("%w: %v", ErrLinkLost, err)
		}
		switch m := m.(type) {
		case *proto.Record, *proto.Detached:
			return m, nil
		case *proto.Error:
			return nil, m
		}
	}
}

// Buffered is how many bytes of the stream are already read: zero means the next Next may block.
func (a *AttachStream) Buffered() int { return a.br.Buffered() }

// Ack tells the runner the highest seq the client applied and persisted.
func (a *AttachStream) Ack(session string, seq uint64) error {
	a.wmu.Lock()
	defer a.wmu.Unlock()
	return proto.WriteFrame(a.st, &proto.Ack{Session: session, Seq: seq})
}

// Close ends the stream, which detaches.
func (a *AttachStream) Close() error { return a.st.Close() }

func newPending() map[uint]chan proto.Message { return map[uint]chan proto.Message{} }
