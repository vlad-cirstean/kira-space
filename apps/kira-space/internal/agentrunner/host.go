// Package agentrunner runs agent terminals on the local kira-runner, so the agents outlive a Kira
// restart: quit detaches, the next start reattaches from the last applied journal record.
package agentrunner

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"syscall"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/harness/claude/hooks"
	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/pack"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
	"github.com/kirathecat/kira-studio/internal/terminal"
)

// LocalHostID is the runner_sessions host of the desktop's own runner.
const LocalHostID = "local"

// rpcTimeout bounds one request to the runner, link wait included.
const rpcTimeout = 15 * time.Second

// ErrGone: the runner no longer holds the session (killed, journal lost); the caller settles the
// record as it does without a runner.
var ErrGone = errors.New("agent runner: session is gone")

// Config wires a Host.
type Config struct {
	Home        string // <KiraSpaceHome>/runner
	Version     string // names this desktop's daemon dir
	Source      string // bundled kira-runner binary
	KiraVersion string
	Store       *repos.RunnerSessionsRepo
	// Decoder returns the hook decoder of a provider; nil means the provider stays on a local PTY.
	Decoder func(provider string) harness.HookDecoder
	// Deliver receives each decoded hook event, in journal order.
	Deliver func(harness.AgentEvent)
	// MCPAddr is the loopback host:port of this desktop's own MCP server for which (proto.MCPAgent
	// or proto.MCPDB), "" while it is not running. The runner's proxy forwards agents' calls to it.
	MCPAddr func(which string) string
	// Keep reports whether a session survives a quit: only tracked ones, others die with Kira.
	Keep func(terminalID string) bool
	Log  *slog.Logger
}

// Host owns the link to the runner and the sessions on it.
type Host struct {
	cfg      Config
	launcher *client.Launcher
	cl       *client.Client

	mu     sync.Mutex
	marks  map[string]string         // terminal id to provider, set by Compose, taken by Backend
	live   map[string]struct{}       // terminals with a running runner session
	olders map[string]*client.Client // clients to daemons of earlier versions, by version
}

// New starts connecting to this version's daemon (started on demand).
func New(cfg Config) *Host {
	if cfg.Log == nil {
		cfg.Log = slog.Default()
	}
	l := &client.Launcher{Home: cfg.Home, Version: cfg.Version, Source: cfg.Source, Options: client.Options{KiraVersion: cfg.KiraVersion}}
	h := &Host{cfg: cfg, launcher: l, marks: map[string]string{}, live: map[string]struct{}{}, olders: map[string]*client.Client{}}
	h.cl = h.newClient(l.Transport())
	return h
}

func (h *Host) newClient(t transport.Transport) *client.Client {
	return client.New(client.Config{
		Transport: t, Store: h.cfg.Store, Log: h.cfg.Log,
		Options: client.Options{KiraVersion: h.cfg.KiraVersion, OnPeerStream: h.servePeer},
	})
}

// servePeer answers the streams a runner opens to this desktop: MCP calls of its agents, spliced
// to this process's own MCP servers. Any other stream is closed unanswered.
func (h *Host) servePeer(ctx context.Context, first proto.Message, st pack.HalfCloser) {
	d, ok := first.(*proto.MCPDial)
	if !ok {
		return
	}
	addr := ""
	if h.cfg.MCPAddr != nil {
		addr = h.cfg.MCPAddr(d.Which)
	}
	if err := client.ServeMCP(ctx, st, addr); err != nil {
		h.cfg.Log.Info("agent runner: mcp call refused", "scope", "ade", "which", d.Which, "err", err)
	}
}

// MCPPorts returns the ports of the runner's MCP proxy for a launch of provider; ok is false when
// the provider's agent does not run on the runner or the runner does not answer.
func (h *Host) MCPPorts(ctx context.Context, provider string) (agent, db int, ok bool) {
	if h.cfg.Decoder(provider) == nil {
		return 0, 0, false
	}
	ctx, cancel := context.WithTimeout(ctx, rpcTimeout)
	defer cancel()
	env, err := h.cl.MCPEnv(ctx)
	if err != nil {
		h.cfg.Log.Warn("agent runner: mcp proxy unavailable", "scope", "ade", "err", err)
		return 0, 0, false
	}
	return env.Agent, env.DB, true
}

// Close detaches every session; agents keep running.
func (h *Host) Close() {
	h.mu.Lock()
	olders := h.olders
	h.olders = map[string]*client.Client{}
	h.mu.Unlock()
	for _, c := range olders {
		c.Close()
	}
	h.cl.Close()
}

// Compose wraps the hook listener's compose: a launch of a provider that can run on the runner
// gets the runner's hook endpoint in its env and is marked for Backend. A runner that does not
// answer leaves the launch on a local PTY with the listener's own endpoint.
func (h *Host) Compose(next func(provider, terminalID, cwd, command, configFile string, addDirs []string) (string, []string, error)) func(provider, terminalID, cwd, command, configFile string, addDirs []string) (string, []string, error) {
	return func(provider, terminalID, cwd, command, configFile string, addDirs []string) (string, []string, error) {
		composed, env, err := next(provider, terminalID, cwd, command, configFile, addDirs)
		if err != nil {
			return composed, env, err
		}
		if h.cfg.Decoder(provider) == nil {
			h.unmark(terminalID)
			return composed, env, nil
		}
		ctx, cancel := context.WithTimeout(context.Background(), rpcTimeout)
		defer cancel()
		he, herr := h.cl.HookEnv(ctx)
		if herr != nil {
			h.unmark(terminalID)
			h.cfg.Log.Warn("agent runner unavailable; launching on a local terminal", "scope", "ade", "err", herr)
			return composed, env, nil
		}
		h.mark(terminalID, provider)
		return composed, withHookEndpoint(env, he), nil
	}
}

func withHookEndpoint(env []string, he *proto.HookEnvReply) []string {
	out := make([]string, 0, len(env))
	for _, e := range env {
		if !strings.HasPrefix(e, hooks.EnvHookSocket+"=") && !strings.HasPrefix(e, hooks.EnvHookToken+"=") {
			out = append(out, e)
		}
	}
	if len(env) == 0 {
		return out // the listener is off: nothing reports
	}
	return append(out, hooks.EnvHookSocket+"="+he.Socket, hooks.EnvHookToken+"="+he.Token)
}

func (h *Host) mark(terminalID, provider string) {
	h.mu.Lock()
	h.marks[terminalID] = provider
	h.mu.Unlock()
}

func (h *Host) unmark(terminalID string) {
	h.mu.Lock()
	delete(h.marks, terminalID)
	h.mu.Unlock()
}

// Backend is the terminal registry's agent backend: it starts the marked launch on the runner.
func (h *Host) Backend(p terminal.OpenParams) (terminal.Backend, bool, error) {
	h.mu.Lock()
	provider, ok := h.marks[p.ID]
	delete(h.marks, p.ID)
	h.mu.Unlock()
	if !ok {
		return nil, false, nil
	}
	argv, env := terminal.LaunchSpec(p, terminal.LoginShell())
	spec := proto.SpawnSpec{Session: p.ID, Mode: proto.ModePTY, Argv: argv, Env: env, Dir: p.Cwd, Cols: p.Cols, Rows: p.Rows}
	row := repos.RunnerSession{SessionID: p.ID, HostID: LocalHostID, RunnerVer: h.cfg.Version, Kind: proto.ModePTY, Owner: p.ID}
	if err := h.cfg.Store.Put(row); err != nil {
		return nil, false, fmt.Errorf("agent runner: %w", err)
	}
	ctx, cancel := context.WithTimeout(context.Background(), rpcTimeout)
	defer cancel()
	sp, err := h.cl.Start(ctx, spec)
	if err != nil {
		_ = h.cfg.Store.Delete(p.ID)
		return nil, false, fmt.Errorf("agent runner: start: %w", err)
	}
	b, err := h.open(h.cl, p.ID, provider, sp.Pid, p.Cwd)
	if err != nil {
		return nil, false, err
	}
	return b, true, nil
}

// Reattach adopts a session this desktop started in an earlier life. ErrGone: the runner lost it.
func (h *Host) Reattach(terminalID, provider, cwd string) (terminal.Backend, error) {
	rows, err := h.cfg.Store.ListByHost(LocalHostID)
	if err != nil {
		return nil, err
	}
	i := slices.IndexFunc(rows, func(r repos.RunnerSession) bool { return r.SessionID == terminalID })
	if i < 0 {
		return nil, ErrGone
	}
	cl, err := h.clientFor(rows[i].RunnerVer)
	if err != nil {
		_ = h.cfg.Store.Delete(terminalID)
		return nil, err
	}
	ctx, cancel := context.WithTimeout(context.Background(), rpcTimeout)
	defer cancel()
	list, err := cl.List(ctx)
	if err != nil {
		return nil, fmt.Errorf("agent runner: list: %w", err)
	}
	if !slices.ContainsFunc(list, func(s proto.SessionInfo) bool { return s.Session == terminalID }) {
		_ = h.cfg.Store.Delete(terminalID)
		return nil, ErrGone
	}
	return h.open(cl, terminalID, provider, 0, cwd)
}

// clientFor is the link to the daemon of version ver; a version with no running daemon lost its
// sessions.
func (h *Host) clientFor(ver string) (*client.Client, error) {
	if ver == h.cfg.Version {
		return h.cl, nil
	}
	dir := h.launcher.Dir(ver)
	if daemon.LockFree(dir) {
		return nil, ErrGone
	}
	h.mu.Lock()
	defer h.mu.Unlock()
	if c, ok := h.olders[ver]; ok {
		return c, nil
	}
	c := h.newClient(transport.UnixSocket{Path: daemon.SockPath(dir)})
	h.olders[ver] = c
	return c, nil
}

// Detaches reports whether quitting leaves terminalID's agent running on the runner.
func (h *Host) Detaches(terminalID string) bool {
	h.mu.Lock()
	_, ok := h.live[terminalID]
	h.mu.Unlock()
	return ok && h.cfg.Keep(terminalID)
}

// GC removes the dirs of stopped daemons no session row points at; the current version stays.
func (h *Host) GC() ([]string, error) {
	rows, err := h.cfg.Store.ListByHost(LocalHostID)
	if err != nil {
		return nil, err
	}
	keep := []string{h.cfg.Version, filepath.Base(h.launcher.Dir(h.cfg.Version))}
	for _, r := range rows {
		keep = append(keep, r.RunnerVer)
	}
	return h.launcher.GC(keep...)
}

func (h *Host) open(cl *client.Client, id, provider string, pid int, cwd string) (*backend, error) {
	b := &backend{h: h, cl: cl, id: id, pid: pid, cwd: cwd, decode: h.cfg.Decoder(provider), ready: make(chan struct{})}
	ss, err := cl.Open(id, b)
	if err != nil {
		return nil, fmt.Errorf("agent runner: attach: %w", err)
	}
	b.ss = ss
	close(b.ready)
	h.mu.Lock()
	h.live[id] = struct{}{}
	h.mu.Unlock()
	return b, nil
}

// backend is terminal.Backend over one runner session.
type backend struct {
	h      *Host
	cl     *client.Client
	ss     *client.Session
	id     string
	pid    int
	cwd    string
	decode harness.HookDecoder
	ready  chan struct{} // closed once ss is set; Apply may run while Open returns

	mu      sync.Mutex
	onData  func([]byte)
	pending [][]byte // output that arrived before Pump started
	exit    *proto.ExitPayload
}

func (b *backend) PID() int                       { return b.pid }
func (b *backend) Write(p []byte) error           { return b.ss.Input(p) }
func (b *backend) Resize(cols, rows uint16) error { return b.ss.Resize(cols, rows) }
func (b *backend) Cwd() string                    { return b.cwd }

// Apply is the client Handler: output feeds the terminal, hooks become events, exit is kept.
func (b *backend) Apply(r *proto.Record) error {
	switch journalKind(r.Kind) {
	case kindOutput:
		b.output(append([]byte(nil), r.Payload...))
	case kindHook:
		b.hook(r)
	case kindExit:
		var e proto.ExitPayload
		if err := proto.Decode(r.Payload, &e); err != nil {
			return err
		}
		b.mu.Lock()
		b.exit = &e
		b.mu.Unlock()
	}
	return nil
}

func (b *backend) output(data []byte) {
	b.mu.Lock()
	defer b.mu.Unlock()
	if b.onData == nil {
		b.pending = append(b.pending, data)
		return
	}
	b.onData(data)
}

// noDecider is the reason a decision hook is denied: this desktop has no approval path for it.
const noDecider = "Kira has no approval path for this request"

func (b *backend) hook(r *proto.Record) {
	var hp proto.HookPayload
	if err := proto.Decode(r.Payload, &hp); err != nil {
		b.h.cfg.Log.Warn("agent runner: undecodable hook record", "scope", "ade", "session", b.id, "seq", r.Seq, "err", err)
		return
	}
	if deny, ok := daemon.DecisionDeny(hp.Body, noDecider); ok {
		<-b.ready
		// Answered at once; the runner drops a reply for a hook that already timed out (a replay).
		if err := b.ss.HookReply(r.Seq, deny); err != nil {
			b.h.cfg.Log.Warn("agent runner: decision reply", "scope", "ade", "session", b.id, "seq", r.Seq, "err", err)
		}
	}
	if b.decode == nil {
		return
	}
	ev, ok, err := b.decode.DecodeHook(b.id, hp.Body)
	if err != nil {
		b.h.cfg.Log.Warn("agent runner: undecodable hook", "scope", "ade", "session", b.id, "seq", r.Seq, "err", err)
		return
	}
	if ok {
		b.h.cfg.Deliver(ev)
	}
}

// Pump delivers output until the session ended. A detach or a lost session returns an error and
// leaves the runner session alone.
func (b *backend) Pump(onData func([]byte)) (int, error) {
	b.mu.Lock()
	for _, d := range b.pending {
		onData(d)
	}
	b.pending, b.onData = nil, onData
	b.mu.Unlock()

	<-b.ss.Done()
	b.h.mu.Lock()
	delete(b.h.live, b.id)
	b.h.mu.Unlock()

	err := b.ss.Err()
	b.mu.Lock()
	exit := b.exit
	b.mu.Unlock()
	if err == nil && exit != nil {
		b.release()
		return exit.Code, nil
	}
	var pe *proto.Error
	if errors.As(err, &pe) {
		_ = b.h.cfg.Store.Delete(b.id) // the runner no longer has it
	}
	if err == nil {
		err = errors.New("agent runner: session ended without an exit")
	}
	return -1, err
}

// release forgets an exited session on the runner and drops its row.
func (b *backend) release() {
	ctx, cancel := context.WithTimeout(context.Background(), rpcTimeout)
	defer cancel()
	if err := b.ss.Forget(ctx); err != nil {
		b.h.cfg.Log.Warn("agent runner: forget", "scope", "ade", "session", b.id, "err", err)
	}
	if err := b.h.cfg.Store.Delete(b.id); err != nil {
		b.h.cfg.Log.Warn("agent runner: delete row", "scope", "ade", "session", b.id, "err", err)
	}
}

// Stop hangs the agent up, kills it after the grace period, and detaches as the last resort (a
// runner that does not answer). On a quit it only detaches a session the tracker keeps.
func (b *backend) Stop(cause terminal.CloseCause, done <-chan struct{}) {
	grace, killWait := terminal.CloseTimings()
	if cause == terminal.CauseQuit && b.h.cfg.Keep(b.id) {
		b.detach(done, killWait)
		return
	}
	_ = b.ss.Signal(int(syscall.SIGHUP))
	if waitFor(done, grace) {
		return
	}
	_ = b.ss.Signal(int(syscall.SIGKILL))
	if waitFor(done, killWait) {
		return
	}
	b.detach(done, killWait)
}

func (b *backend) detach(done <-chan struct{}, wait time.Duration) {
	b.ss.Close()
	waitFor(done, wait)
}

func waitFor(done <-chan struct{}, d time.Duration) bool {
	t := time.NewTimer(d)
	defer t.Stop()
	select {
	case <-done:
		return true
	case <-t.C:
		return false
	}
}
