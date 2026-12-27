package daemon

import (
	"context"
	"encoding/json"
	"errors"
	"io"
	"log/slog"
	"net"
	"net/http"
	"os"
	"path/filepath"
	"runtime"
	"sync"
	"sync/atomic"
	"time"

	"github.com/google/renameio/v2"
	"github.com/kirathecat/kira-studio/internal/filelock"
	"github.com/kirathecat/kira-studio/internal/localsock"
	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// DefaultIdleTimeout is how long a daemon with no live session and no client waits before it exits.
const DefaultIdleTimeout = 10 * time.Minute

// ErrAlreadyRunning means another daemon holds the state dir's lock.
var ErrAlreadyRunning = errors.New("runner: a daemon already runs in this state dir")

// ServerConfig configures a Server. Zero fields take the defaults noted.
type ServerConfig struct {
	State   string         // state dir: lock, sock, state.json, runner.log, journal/
	Version string         // runner version, sent in HelloAck
	Host    proto.HostInfo // default: this host
	// PeerAllowed decides on the uid of a connecting process. Default: the daemon's own uid.
	PeerAllowed func(uid int) bool
	// Sessions tunes the session Manager; its Dir is State.
	Sessions Config
	// IdleTimeout ends a daemon with no live session and no client. Default 10 minutes.
	IdleTimeout time.Duration
	// DecisionTimeout is how long a decision hook waits for the desktop. Default 60 s.
	DecisionTimeout time.Duration
	// OpTimeout is how long a routed op may run on the desktop before it fails. Default 30 min.
	OpTimeout time.Duration
	Now       func() time.Time // idle measurement. Default time.Now.
	Log       *slog.Logger     // default: runner.log in State
	// UserEnv is the base environment of every child the daemon starts: git, pack services,
	// sessions without Env. nil probes the login shell.
	UserEnv *loginshell.UserEnv
}

// StateEnv names the daemon's own state dir in the environment of every child it starts (git,
// pack services, sessions), so helpers like kira-git and pack-bridge dial this daemon even when
// its dir is not the default.
const StateEnv = "KIRA_RUNNER_STATE"

// childEnv is the user environment plus the daemon's state dir.
func (s *Server) childEnv() []string {
	return append(s.cfg.UserEnv.Env(), StateEnv+"="+s.cfg.State)
}

func (c *ServerConfig) defaults() {
	if c.IdleTimeout == 0 {
		c.IdleTimeout = DefaultIdleTimeout
	}
	if c.DecisionTimeout == 0 {
		c.DecisionTimeout = DefaultDecisionTimeout
	}
	if c.OpTimeout == 0 {
		c.OpTimeout = opRunTimeout
	}
	if c.Now == nil {
		c.Now = time.Now
	}
	if c.PeerAllowed == nil {
		uid := os.Getuid()
		c.PeerAllowed = func(peer int) bool { return peer == uid }
	}
	if c.Host.OS == "" {
		home, _ := os.UserHomeDir()
		c.Host = proto.HostInfo{OS: runtime.GOOS, Arch: runtime.GOARCH, UID: os.Getuid(), Home: home}
	}
}

// stateDoc is <State>/state.json.
type stateDoc struct {
	Pid       int    `json:"pid"`
	Version   string `json:"version"`
	Sock      string `json:"sock"`
	HooksSock string `json:"hooksSock"`
	StartedMs int64  `json:"startedMs"`
}

type connSet map[net.Conn]struct{}

// Server is one runner daemon: the unix socket, the hook endpoint and the sessions behind them.
type Server struct {
	cfg ServerConfig
	log *slog.Logger
	mgr *Manager

	lock     *os.File
	logFile  io.Closer
	ln       net.Listener
	sock     string
	hookLn   net.Listener
	hookSock string
	hookSrv  *http.Server
	hooks    *hookRelay
	desk     deskSlot // the desktop link reverse streams go to
	ops      *opQueue // routed ops waiting for or running on the desktop
	mcp      *mcpProxy

	ctx    context.Context
	cancel context.CancelFunc
	wg     sync.WaitGroup

	clients  atomic.Int64
	mu       sync.Mutex
	lastBusy time.Time
	conns    connSet

	done      chan struct{}
	closeOnce sync.Once
	closeErr  error
	idleExit  atomic.Bool
}

// Start takes the state dir's lock, opens the sessions, binds both sockets and starts serving.
func Start(cfg ServerConfig) (*Server, error) {
	cfg.defaults()
	if cfg.State == "" {
		return nil, errors.New("runner: state dir required")
	}
	if cfg.UserEnv == nil {
		cfg.UserEnv = loginshell.NewUserEnv(loginshell.UserEnvOptions{Probe: true})
	}
	if err := os.MkdirAll(cfg.State, 0o700); err != nil {
		return nil, err
	}
	if err := os.Chmod(cfg.State, 0o700); err != nil {
		return nil, err
	}
	lock, ok, err := filelock.TryLock(filepath.Join(cfg.State, LockFile))
	if err != nil {
		return nil, err
	}
	if !ok {
		return nil, ErrAlreadyRunning
	}
	cfg.UserEnv.Start() // background: the socket comes up without waiting
	s := &Server{cfg: cfg, lock: lock, conns: connSet{}, done: make(chan struct{})}
	s.ctx, s.cancel = context.WithCancel(context.Background())
	if err := s.open(); err != nil {
		s.cancel()
		cfg.UserEnv.Stop()
		for _, c := range []io.Closer{s.ln, s.hookLn} {
			if c != nil {
				_ = c.Close()
			}
		}
		if s.mcp != nil {
			s.mcp.close()
		}
		if s.mgr != nil {
			_ = s.mgr.Close()
		}
		return nil, errors.Join(err, s.release())
	}
	s.lastBusy = cfg.Now()
	s.mcp.serve()
	s.wg.Add(4)
	go s.opLoop()
	go s.acceptLoop()
	go s.serveHooks()
	go s.idleLoop()
	s.log.Info("runner started", "version", cfg.Version, "sock", s.sock)
	return s, nil
}

func (s *Server) open() error {
	s.log = s.cfg.Log
	if s.log == nil {
		f, err := openRotating(filepath.Join(s.cfg.State, LogFile), LogMax)
		if err != nil {
			return err
		}
		s.logFile = f
		s.log = slog.New(slog.NewTextHandler(f, nil))
	}
	sc := s.cfg.Sessions
	sc.Dir = s.cfg.State
	sc.UserEnv = s.cfg.UserEnv
	if sc.Log == nil {
		sc.Log = s.log
	}
	mgr, err := NewManager(sc)
	if err != nil {
		return err
	}
	s.mgr = mgr
	if s.ops, err = openOpQueue(s.cfg.State, s.cfg.Now); err != nil {
		return err
	}
	var ln net.Listener
	if ln, s.sock, err = listenUnix(s.cfg.State, SockFile, "s"); err != nil {
		return err
	}
	s.ln = ln
	if s.hookLn, s.hookSock, err = listenUnix(s.cfg.State, hooksSockFile, "h"); err != nil {
		return err
	}
	tok, err := localsock.RandHex(32)
	if err != nil {
		return err
	}
	if s.mcp, err = s.openMCPProxy(); err != nil {
		return err
	}
	s.hooks = newHookRelay(mgr, tok, s.cfg.DecisionTimeout)
	s.hookSrv = &http.Server{Handler: s.hooks, ReadHeaderTimeout: 10 * time.Second}
	// The socket path moves only when the state path is too long; clear a stale pointer otherwise.
	sp := filepath.Join(s.cfg.State, sockPathFile)
	if s.sock != filepath.Join(s.cfg.State, SockFile) {
		if err := renameio.WriteFile(sp, []byte(s.sock), 0o600); err != nil {
			return err
		}
	} else if err := os.Remove(sp); err != nil && !os.IsNotExist(err) {
		return err
	}
	doc, err := json.Marshal(stateDoc{
		Pid: os.Getpid(), Version: s.cfg.Version, Sock: s.sock, HooksSock: s.hookSock,
		StartedMs: s.cfg.Now().UnixMilli(),
	})
	if err != nil {
		return err
	}
	return renameio.WriteFile(filepath.Join(s.cfg.State, StateFile), doc, 0o600)
}

// SockPath is the unix socket clients dial.
func (s *Server) SockPath() string { return s.sock }

// HooksSockPath is the hook endpoint's unix socket.
func (s *Server) HooksSockPath() string { return s.hookSock }

// HookToken is the bearer the hook endpoint requires for terminal's hooks.
func (s *Server) HookToken(terminal string) string { return s.hooks.tokenFor(terminal) }

// Manager is the daemon's session manager.
func (s *Server) Manager() *Manager { return s.mgr }

// Done is closed once the daemon stopped serving: Close ran, or the idle timeout fired.
func (s *Server) Done() <-chan struct{} { return s.done }

// IdleExited reports whether the daemon stopped on its idle timeout.
func (s *Server) IdleExited() bool { return s.idleExit.Load() }

// Close stops serving, ends every session and releases the lock. Safe to call more than once.
func (s *Server) Close() error {
	s.closeOnce.Do(func() {
		s.cancel()
		// Before the waits below: an op may be blocked on the environment.
		s.cfg.UserEnv.Stop()
		var err error
		if s.ln != nil {
			err = errors.Join(err, s.ln.Close())
		}
		if s.hookSrv != nil {
			err = errors.Join(err, s.hookSrv.Close())
		}
		if s.mcp != nil {
			s.mcp.close()
		}
		s.mu.Lock()
		for c := range s.conns {
			_ = c.Close()
		}
		s.mu.Unlock()
		s.wg.Wait()
		if s.mgr != nil {
			err = errors.Join(err, s.mgr.Close())
		}
		s.closeErr = errors.Join(err, s.release())
		close(s.done)
	})
	return s.closeErr
}

// release removes what this daemon published and drops the lock.
func (s *Server) release() error {
	var err error
	for _, p := range []string{s.sock, s.hookSock, filepath.Join(s.cfg.State, sockPathFile), filepath.Join(s.cfg.State, StateFile)} {
		if p == "" {
			continue
		}
		if rerr := os.Remove(p); rerr != nil && !os.IsNotExist(rerr) {
			err = errors.Join(err, rerr)
		}
	}
	if dir := filepath.Dir(s.sock); s.sock != "" && dir != s.cfg.State {
		_ = os.Remove(dir) // the fallback socket dir, once both sockets are gone
	}
	if s.logFile != nil {
		err = errors.Join(err, s.logFile.Close())
	}
	return errors.Join(err, s.lock.Close())
}

func (s *Server) acceptLoop() {
	defer s.wg.Done()
	for {
		c, err := s.ln.Accept()
		if err != nil {
			return
		}
		s.mu.Lock()
		if s.ctx.Err() != nil {
			s.mu.Unlock()
			_ = c.Close()
			return
		}
		s.conns[c] = struct{}{}
		s.wg.Add(1)
		s.mu.Unlock()
		go func() {
			defer s.wg.Done()
			s.serveConn(c)
			s.mu.Lock()
			delete(s.conns, c)
			s.mu.Unlock()
		}()
	}
}

func (s *Server) serveHooks() {
	defer s.wg.Done()
	if err := s.hookSrv.Serve(s.hookLn); err != nil && !errors.Is(err, http.ErrServerClosed) {
		s.log.Error("hook endpoint stopped", "err", err.Error())
	}
}

// idleLoop closes the daemon after IdleTimeout without a live session or client.
func (s *Server) idleLoop() {
	defer s.wg.Done()
	tick := max(s.cfg.IdleTimeout/10, 5*time.Millisecond)
	for {
		select {
		case <-s.ctx.Done():
			return
		case <-time.After(tick):
		}
		now := s.cfg.Now()
		s.mu.Lock()
		if s.clients.Load() > 0 || s.mgr.Live() > 0 {
			s.lastBusy = now
		}
		idle := now.Sub(s.lastBusy) >= s.cfg.IdleTimeout
		s.mu.Unlock()
		if idle {
			s.idleExit.Store(true)
			s.log.Info("runner idle, exiting")
			// Close waits for this goroutine, so it runs on its own.
			go func() { _ = s.Close() }()
			return
		}
	}
}

func (s *Server) touch() {
	s.mu.Lock()
	s.lastBusy = s.cfg.Now()
	s.mu.Unlock()
}

// Run starts a daemon and serves until ctx ends or the idle timeout fires.
func Run(ctx context.Context, cfg ServerConfig) error {
	s, err := Start(cfg)
	if err != nil {
		return err
	}
	select {
	case <-ctx.Done():
	case <-s.Done():
	}
	return s.Close()
}

func errCode(err error) string {
	switch {
	case errors.Is(err, ErrNoSession):
		return proto.CodeNoSession
	case errors.Is(err, ErrSpecConflict), errors.Is(err, ErrRunning):
		return proto.CodeConflict
	case errors.Is(err, ErrBadSpec), errors.Is(err, ErrBadSession):
		return proto.CodeBadRequest
	case errors.Is(err, ErrExited):
		return proto.CodeExited
	}
	return proto.CodeInternal
}

func errReply(req uint, err error) *proto.Error {
	return &proto.Error{Code: errCode(err), Message: err.Error(), ReqID: req}
}
