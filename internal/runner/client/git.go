package client

import (
	"bufio"
	"bytes"
	"context"
	"errors"
	"fmt"
	"io"
	"os"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/pack"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
	"github.com/xtaci/smux"
)

// openFirst opens a stream, writes first and returns the stream with a reader that holds whatever
// follows. A write failure means the link is gone.
func (c *Conn) openFirst(first proto.Message) (*smux.Stream, *bufio.Reader, error) {
	st, err := c.mux.OpenStream()
	if err != nil {
		c.fail(fmt.Errorf("%w: %v", ErrLinkLost, err))
		return nil, nil, ErrLinkLost
	}
	if err := proto.WriteFrame(st, first); err != nil {
		_ = st.Close()
		return nil, nil, fmt.Errorf("%w: %v", ErrLinkLost, err)
	}
	return st, bufio.NewReader(st), nil
}

// GitExec runs `git <spec.Args>` on the runner host and waits for its result. ctx ending closes
// the stream, which the daemon does not treat as a cancel: the git run stops at its own timeout.
func (c *Conn) GitExec(ctx context.Context, spec proto.GitExec) (*proto.GitResult, error) {
	st, br, err := c.openFirst(&spec)
	if err != nil {
		return nil, err
	}
	defer st.Close()
	stop := context.AfterFunc(ctx, func() { _ = st.Close() })
	defer stop()
	m, err := proto.ReadFrame(br)
	if err != nil {
		if ctx.Err() != nil {
			return nil, ctx.Err()
		}
		return nil, fmt.Errorf("%w: %v", ErrLinkLost, err)
	}
	switch m := m.(type) {
	case *proto.GitResult:
		return m, nil
	case *proto.Error:
		return nil, m
	}
	return nil, errors.New("runner sent an unexpected git answer")
}

// RoutedOp asks the runner's daemon for a routed op (push, pull or fetch through the desktop) and
// passes each output line to step until the op ends. A queued op ends with OpDone.Queued. ctx
// ending closes the stream; the daemon keeps the op.
func (c *Conn) RoutedOp(ctx context.Context, op proto.RoutedOp, step func(line string)) (*proto.OpDone, error) {
	st, br, err := c.openFirst(&op)
	if err != nil {
		return nil, err
	}
	defer st.Close()
	defer context.AfterFunc(ctx, func() { _ = st.Close() })()
	for {
		m, err := proto.ReadFrame(br)
		if err != nil {
			if ctx.Err() != nil {
				return nil, ctx.Err()
			}
			return nil, fmt.Errorf("%w: %v", ErrLinkLost, err)
		}
		switch m := m.(type) {
		case *proto.OpStep:
			step(m.Line)
		case *proto.OpDone:
			return m, nil
		case *proto.Error:
			return nil, m
		default:
			return nil, errors.New("runner sent an unexpected op answer")
		}
	}
}

// OpStatus lists the daemon's routed ops, oldest first.
func (c *Conn) OpStatus(ctx context.Context) ([]proto.OpInfo, error) {
	st, br, err := c.openFirst(&proto.OpStatus{})
	if err != nil {
		return nil, err
	}
	defer st.Close()
	defer context.AfterFunc(ctx, func() { _ = st.Close() })()
	m, err := proto.ReadFrame(br)
	if err != nil {
		return nil, fmt.Errorf("%w: %v", ErrLinkLost, err)
	}
	switch m := m.(type) {
	case *proto.OpList:
		return m.Ops, nil
	case *proto.Error:
		return nil, m
	}
	return nil, errors.New("runner sent an unexpected status answer")
}

// PackConn is a raw pack protocol stream to a git service on the runner.
type PackConn struct {
	st *smux.Stream
	br *bufio.Reader
}

func (p *PackConn) Read(b []byte) (int, error)  { return p.br.Read(b) }
func (p *PackConn) Write(b []byte) (int, error) { return p.st.Write(b) }
func (p *PackConn) CloseWrite() error           { return p.st.CloseWrite() }
func (p *PackConn) Close() error                { return p.st.Close() }

var _ pack.HalfCloser = (*PackConn)(nil)

// readyTimeout bounds the wait for PackReady.
const readyTimeout = 30 * time.Second

func (c *Conn) readyStream(ctx context.Context, first proto.Message) (*PackConn, error) {
	st, br, err := c.openFirst(first)
	if err != nil {
		return nil, err
	}
	_ = st.SetReadDeadline(time.Now().Add(readyTimeout))
	stop := context.AfterFunc(ctx, func() { _ = st.Close() })
	defer stop()
	m, err := proto.ReadFrame(br)
	if err != nil {
		_ = st.Close()
		if ctx.Err() != nil {
			return nil, ctx.Err()
		}
		return nil, fmt.Errorf("%w: %v", ErrLinkLost, err)
	}
	_ = st.SetReadDeadline(time.Time{})
	switch m := m.(type) {
	case *proto.PackReady:
		return &PackConn{st: st, br: br}, nil
	case *proto.Error:
		_ = st.Close()
		return nil, m
	}
	_ = st.Close()
	return nil, errors.New("runner sent an unexpected pack answer")
}

// PackStream starts service (git-upload-pack or git-receive-pack) on repo, a path on the runner
// host. protocol is the caller's GIT_PROTOCOL, empty for v0. The returned stream carries the raw
// pack protocol; the caller closes it.
func (c *Conn) PackStream(ctx context.Context, service, repo, protocol string) (*PackConn, error) {
	return c.readyStream(ctx, &proto.PackStream{Service: service, Repo: repo, Protocol: protocol})
}

// Bridge is PackStream's counterpart for a process on the runner host: it asks the daemon to open
// a pack stream to the desktop for the desktop repository repoID. Used by `kira-runner
// pack-bridge`, git's ext:: helper on the host.
func (c *Conn) Bridge(ctx context.Context, service, repoID, protocol string) (*PackConn, error) {
	return c.readyStream(ctx, &proto.BridgeOpen{Service: service, Repo: repoID, Protocol: protocol})
}

// peerLoop hands every stream the runner opens to OnPeerStream.
func (c *Conn) peerLoop() {
	for {
		st, err := c.mux.AcceptStream()
		if err != nil {
			return
		}
		go c.servePeer(st)
	}
}

func (c *Conn) servePeer(st *smux.Stream) {
	defer st.Close()
	br := bufio.NewReader(st)
	m, err := proto.ReadFrame(br)
	if err != nil {
		return
	}
	c.opts.OnPeerStream(c.peerCtx, m, peerStream{st: st, r: br})
}

type peerStream struct {
	st *smux.Stream
	r  io.Reader
}

func (p peerStream) Read(b []byte) (int, error)  { return p.r.Read(b) }
func (p peerStream) Write(b []byte) (int, error) { return p.st.Write(b) }
func (p peerStream) CloseWrite() error           { return p.st.CloseWrite() }
func (p peerStream) Close() error                { return p.st.Close() }

// stdioConn is a process's stdin and stdout as one stream for Relay.
type stdioConn struct {
	r io.Reader
	w io.WriteCloser
}

func (s stdioConn) Read(b []byte) (int, error)  { return s.r.Read(b) }
func (s stdioConn) Write(b []byte) (int, error) { return s.w.Write(b) }
func (s stdioConn) CloseWrite() error           { return s.w.Close() }
func (s stdioConn) Close() error                { return s.w.Close() }

// RunPackBridge is `kira-runner pack-bridge`: git's ext:: helper on a runner host. It dials the
// daemon at sock, asks it to open a pack stream to the desktop for repoID and pipes in and out
// through it. git closes in when it is done; out closes when the desktop's service ends.
func RunPackBridge(ctx context.Context, tr transport.Transport, service, repoID, protocol string, in io.Reader, out io.WriteCloser) error {
	conn, err := Dial(ctx, tr, Options{KiraVersion: "pack-bridge"})
	if err != nil {
		return err
	}
	defer conn.Close()
	pc, err := conn.Bridge(ctx, service, repoID, protocol)
	if err != nil {
		return err
	}
	defer pc.Close()
	return pack.Relay(ctx, stdioConn{in, out}, pc, packGrace)
}

// packGrace is how long a bridge waits for git to hang up after the service ended.
const packGrace = 5 * time.Second

// ServePack answers a PackStream the runner opened to this desktop: it runs git upload-pack on
// repoDir (a path on this machine, the caller's mapping of m.Repo) and relays bytes until
// the exchange ends. st is closed by the caller.
func ServePack(ctx context.Context, m *proto.PackStream, st pack.HalfCloser, repoDir string) error {
	fail := func(code string, err error) error {
		_ = proto.WriteFrame(st, &proto.Error{Code: code, Message: err.Error()})
		return err
	}
	// The host only fetches from the desktop; a receive-pack would let it write refs and objects
	// into the mirror.
	if m.Service != proto.ServiceUploadPack {
		return fail(proto.CodeBadRequest, fmt.Errorf("pack: service %q is not allowed", m.Service))
	}
	env := append(os.Environ(), "GIT_TERMINAL_PROMPT=0", "LC_ALL=C")
	if m.Protocol != "" {
		env = append(env, "GIT_PROTOCOL="+m.Protocol)
	}
	var stderr bytes.Buffer
	svc, err := pack.Start(ctx, []string{"git", strings.TrimPrefix(m.Service, "git-"), repoDir}, env, "", &stderr, packGrace)
	if err != nil {
		return fail(proto.CodeInternal, err)
	}
	if err := proto.WriteFrame(st, &proto.PackReady{}); err != nil {
		_ = svc.Close()
		_ = svc.Wait()
		return err
	}
	relayErr := pack.Relay(ctx, st, svc, packGrace)
	_ = svc.Close()
	if err := svc.Wait(); err != nil {
		return fmt.Errorf("%s: %w: %s", m.Service, err, strings.TrimSpace(stderr.String()))
	}
	return relayErr
}
