package daemon

import (
	"bufio"
	"context"
	"errors"
	"net"
	"os"
	"runtime"
	"sync"
	"syscall"

	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/xtaci/smux"
)

// maxSignal bounds the signal numbers a client may send.
const maxSignal = 64

// serveConn runs one client link: peer check, handshake, multiplexing, then a handler per stream.
func (s *Server) serveConn(c net.Conn) {
	defer c.Close()
	uc, ok := c.(*net.UnixConn)
	if !ok {
		return
	}
	uid, err := peerUID(uc)
	if err != nil {
		s.log.Warn("peer credentials unreadable, refused", "err", err.Error())
		return
	}
	if !s.cfg.PeerAllowed(uid) {
		s.log.Warn("peer uid refused", "uid", uid)
		return
	}
	s.clients.Add(1)
	defer func() {
		s.clients.Add(-1)
		s.touch()
	}()
	info := proto.ServerInfo{Proto: proto.CurrentProto, RunnerVersion: s.cfg.Version, Host: s.cfg.Host}
	if _, err := proto.ServerHandshake(s.ctx, c, info); err != nil {
		s.log.Info("handshake failed", "err", err.Error())
		return
	}
	mux, err := proto.NewServerSession(c)
	if err != nil {
		return
	}
	defer mux.Close()
	ctx, cancel := context.WithCancel(s.ctx)
	defer cancel()
	cc := &clientConn{s: s, ctx: ctx, mux: mux, attached: map[string]*attachRef{}}
	defer cc.files.closeAll()
	defer s.desk.clear(cc)
	var wg sync.WaitGroup
	defer wg.Wait() // streams end once the mux closes
	for {
		st, err := mux.AcceptStream()
		if err != nil {
			return
		}
		wg.Add(1)
		go func() {
			defer wg.Done()
			cc.serveStream(st)
		}()
	}
}

// attachRef identifies one attach, so a superseded attach's exit never removes its successor.
type attachRef struct{ cancel context.CancelFunc }

// clientConn is the state of one authenticated link.
type clientConn struct {
	s   *Server
	ctx context.Context
	mux *smux.Session // opens streams toward this client

	mu       sync.Mutex
	attached map[string]*attachRef // session id -> this link's newest attach
	files    uploads               // chunked file writes this link has open
}

// serveStream reads frames from one stream. A stream whose first frame is Attach becomes that
// session's record stream; any other stream is a request and response stream.
func (c *clientConn) serveStream(st *smux.Stream) {
	defer st.Close()
	br := bufio.NewReader(st)
	for {
		m, err := proto.ReadFrame(br)
		var unknown *proto.UnknownTypeError
		if errors.As(err, &unknown) {
			if proto.WriteFrame(st, unknown.Reply()) != nil {
				return
			}
			continue
		}
		if err != nil {
			return
		}
		if a, ok := m.(*proto.Attach); ok {
			c.attach(st, br, a)
			return
		}
		if w, ok := m.(*proto.FileWatch); ok {
			c.serveChanges(st, br, w)
			return
		}
		if c.streamOp(st, br, m) {
			return
		}
		if reply := c.control(m); reply != nil {
			if proto.WriteFrame(st, reply) != nil {
				return
			}
		}
	}
}

// attach streams a session's records to st until the client detaches, the stream closes, or a
// newer attach supersedes it. While it runs, Ack and Detach frames may arrive on the same stream.
func (c *clientConn) attach(st *smux.Stream, br *bufio.Reader, a *proto.Attach) {
	sess, ok := c.s.mgr.Session(a.Session)
	if !ok {
		_ = proto.WriteFrame(st, &proto.Error{Code: proto.CodeNoSession, Message: ErrNoSession.Error()})
		return
	}
	ctx, cancel := context.WithCancel(c.ctx)
	defer cancel()
	c.mu.Lock()
	ref := &attachRef{cancel: cancel}
	c.attached[a.Session] = ref
	c.mu.Unlock()
	defer func() {
		c.mu.Lock()
		if c.attached[a.Session] == ref {
			delete(c.attached, a.Session)
		}
		c.mu.Unlock()
	}()
	go func() {
		defer cancel()
		for {
			m, err := proto.ReadFrame(br)
			var unknown *proto.UnknownTypeError
			if errors.As(err, &unknown) {
				continue
			}
			if err != nil {
				return
			}
			switch m := m.(type) {
			case *proto.Ack:
				sess.Ack(m.Seq)
			case *proto.Detach:
				return
			}
		}
	}()
	if err := sess.AttachAs(ctx, st, a.FromSeq, a.Owner, a.Gen); err != nil &&
		!errors.Is(err, ErrSuperseded) && !errors.Is(err, ErrStale) && !errors.Is(err, context.Canceled) {
		c.s.log.Info("attach ended", "session", a.Session, "err", err.Error())
	}
}

// control answers one request; nil means no reply.
func (c *clientConn) control(m proto.Message) proto.Message {
	mgr := c.s.mgr
	switch m := m.(type) {
	case *proto.Spawn:
		sess, created, err := mgr.Create(m.SpawnSpec)
		if err != nil {
			return errReply(m.Req, err)
		}
		return &proto.Spawned{Req: m.Req, Session: sess.ID(), Created: created, LastSeq: sess.Info().LastSeq, Pid: sess.PID()}
	case *proto.List:
		return &proto.SessionList{Req: m.Req, Sessions: mgr.List()}
	case *proto.Input:
		return c.withSession(m.Session, func(s *Session) error { return s.QueueInput(m.Data, m.EOF) })
	case *proto.Resize:
		return c.withSession(m.Session, func(s *Session) error { return s.Resize(m.Cols, m.Rows) })
	case *proto.Signal:
		if m.Sig < 1 || m.Sig > maxSignal {
			return &proto.Error{Code: proto.CodeBadRequest, Message: "signal out of range"}
		}
		return c.withSession(m.Session, func(s *Session) error { return s.Signal(syscall.Signal(m.Sig)) })
	case *proto.Ack:
		return c.withSession(m.Session, func(s *Session) error { s.Ack(m.Seq); return nil })
	case *proto.Detach:
		c.mu.Lock()
		ref := c.attached[m.Session]
		c.mu.Unlock()
		if ref != nil {
			ref.cancel()
		}
		return nil
	case *proto.HookReply:
		c.s.hooks.reply(m.Session, m.Seq, m.Body)
		return nil
	case *proto.Forget:
		if err := mgr.Remove(m.Session); err != nil {
			return errReply(m.Req, err)
		}
		return &proto.Forgotten{Req: m.Req}
	case *proto.Debug:
		if os.Getenv(DebugEnv) != "1" {
			return &proto.Error{Code: proto.CodeUnsupported, Message: "runner: debug disabled", ReqID: m.Req}
		}
		return c.s.debugInfo(m.Req)
	case *proto.Serve:
		if m.Role == proto.RoleDesktop {
			c.s.desk.set(c)
			c.s.ops.poke()
		}
		return &proto.Served{Req: m.Req}
	case *proto.HookEnv:
		if m.Terminal == "" {
			return &proto.Error{Code: proto.CodeBadRequest, Message: "runner: hook env needs a terminal", ReqID: m.Req}
		}
		return &proto.HookEnvReply{Req: m.Req, Socket: c.s.hookSock, Token: c.s.hooks.tokenFor(m.Terminal)}
	case *proto.MCPEnv:
		return &proto.MCPEnvReply{Req: m.Req, Agent: c.s.mcp.port(proto.MCPAgent), DB: c.s.mcp.port(proto.MCPDB), Script: c.s.mcp.port(proto.MCPScript)}
	}
	if reply, ok := c.fileReply(m); ok {
		return reply
	}
	return &proto.Error{Code: proto.CodeUnsupported, Message: "message not valid on a runner stream"}
}

// withSession runs fn on a session; an error becomes the reply.
func (c *clientConn) withSession(id string, fn func(*Session) error) proto.Message {
	s, ok := c.s.mgr.Session(id)
	if !ok {
		return errReply(0, ErrNoSession)
	}
	if err := fn(s); err != nil {
		return errReply(0, err)
	}
	return nil
}

// DebugEnv enables the Debug message. Test daemons set it; a production daemon never answers.
const DebugEnv = "KIRA_RUNNER_DEBUG"

func (s *Server) debugInfo(req uint) *proto.DebugInfo {
	return &proto.DebugInfo{
		Req: req, Goroutines: runtime.NumGoroutine(), FDs: openFDs(),
		Sessions: len(s.mgr.List()), Live: s.mgr.Live(),
	}
}

// openFDs counts this process's open descriptors.
func openFDs() int {
	for _, dir := range []string{"/proc/self/fd", "/dev/fd"} {
		if ents, err := os.ReadDir(dir); err == nil {
			return len(ents)
		}
	}
	return -1
}
