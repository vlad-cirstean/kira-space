// Package agentrunner runs agent terminals on the local kira-runner, so the agents outlive a Kira
// restart: quit detaches, the next start reattaches from the last applied journal record.
package agentrunner

import (
	"cmp"
	"context"
	"errors"
	"fmt"
	"log/slog"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"sync/atomic"
	"syscall"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/livework"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/harness/claude/hooks"
	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/pack"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
	"github.com/kirathecat/kira-studio/internal/terminal"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// LocalHostID is the runner_sessions host of the desktop's own runner.
const LocalHostID = "local"

// rpcTimeout bounds one request to the runner, link wait included.
const rpcTimeout = 15 * time.Second

// probeBackoff is how long a script launch skips a runner that failed to answer, so one hung runner
// stalls a single launch instead of each.
const probeBackoff = 30 * time.Second

// killPoll is how often a killed session is checked for its exit before it is forgotten.
const killPoll = 100 * time.Millisecond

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
	// Codec returns the hook codec of a provider; nil means the provider stays on a local PTY.
	Codec func(provider string) harness.HookCodec
	// Answer is HookOptions.Answer for a relayed hook: it runs once per journal record, since a
	// record already applied is never applied again.
	Answer func(harness.AgentEvent) string
	// Deliver receives each decoded hook event, in journal order.
	Deliver func(harness.AgentEvent)
	// MCPAddr is the loopback host:port of this desktop's own MCP server for which (proto.MCPAgent,
	// proto.MCPDB or proto.MCPScript), "" while it is not running. The runner's proxy forwards
	// agents' calls to it.
	MCPAddr func(which string) string
	// Keep reports whether a session survives a quit: only tracked ones, others die with Kira.
	Keep func(terminalID string) bool
	// Remote, when set, makes the Host serve a Docker host's runner instead of the local daemon.
	Remote *Remote
	Log    *slog.Logger
}

// Remote is the runner of a Docker host. The hosts Manager owns the link: closing the Host leaves
// it open.
type Remote struct {
	ID     string         // runner_sessions host id
	Name   string         // the host's name for messages
	Client *client.Client // link to the host's runner
	Shell  string         // shell in the host; default /bin/sh
	// Ship copies the files a launch command names (hook settings and shim) into the host and
	// returns the command with host paths. The command is a shell line this process composed.
	Ship func(ctx context.Context, terminalID, command string) (string, error)
	// Unship removes the files Ship copied for terminalID; nil when Ship copies nothing.
	Unship func(ctx context.Context, terminalID string) error
	// Older is the link to the daemon of an earlier runner version in the host; ErrGone when that
	// daemon holds no session. A host keeps one daemon per runner version side by side.
	Older func(ver string) (*client.Client, error)
	// LiveVersions lists the runner versions in the host that hold a live session.
	LiveVersions func(ctx context.Context) ([]string, error)
}

// unship removes the files a launch shipped into a Docker host once its session is over, so the
// hook tokens do not outlive it. A local runner shipped nothing.
func (h *Host) unship(id string) {
	rm := h.remote()
	if rm == nil || rm.Unship == nil {
		return
	}
	ctx, cancel := context.WithTimeout(context.Background(), rpcTimeout)
	defer cancel()
	if err := rm.Unship(ctx, id); err != nil {
		h.cfg.Log.Warn("agent runner: remove shipped files", "scope", "ade", "host", rm.ID, "session", id, "err", err)
	}
}

// RemoteShell is the shell a host session starts when Remote.Shell is empty.
const RemoteShell = "/bin/sh"

// Host owns the link to the runner and the sessions on it.
type Host struct {
	cfg      Config
	launcher *client.Launcher
	cl       *client.Client

	mu     sync.Mutex
	marks  map[string]string         // terminal id to provider, set by Compose, taken by Backend
	held   map[string]proto.Tag      // runner sessions this desktop follows, by session id
	olders map[string]*client.Client // clients to daemons of earlier versions, by version
	users  map[*client.Client]int    // sessions followed through each older client

	downUntil atomic.Int64  // unix nanos until which script launches skip the runner after a failed probe
	stopping  atomic.Bool   // the quit in progress ends sessions instead of leaving them running
	linkWait  time.Duration // how long a kill waits for the link; zero means rpcTimeout
}

// New starts connecting to this version's daemon (started on demand).
func New(cfg Config) *Host {
	if cfg.Log == nil {
		cfg.Log = slog.Default()
	}
	l := &client.Launcher{Home: cfg.Home, Version: cfg.Version, Source: cfg.Source, Options: client.Options{KiraVersion: cfg.KiraVersion}}
	h := &Host{cfg: cfg, launcher: l, marks: map[string]string{}, held: map[string]proto.Tag{}, olders: map[string]*client.Client{}, users: map[*client.Client]int{}}
	if cfg.Remote != nil {
		h.launcher, h.cl = nil, cfg.Remote.Client
		return h
	}
	h.cl = h.newClient(l.Transport())
	return h
}

// ID is the runner_sessions host id of this runner.
func (h *Host) ID() string {
	if h.cfg.Remote != nil {
		return h.cfg.Remote.ID
	}
	return LocalHostID
}

func (h *Host) remote() *Remote { return h.cfg.Remote }

func (h *Host) newClient(t transport.Transport) *client.Client {
	return client.New(client.Config{
		Transport: t, Store: h.cfg.Store, Log: h.cfg.Log,
		Options: client.Options{KiraVersion: h.cfg.KiraVersion, OnPeerStream: h.ServePeer},
	})
}

// ServePeer answers the streams a runner opens to this desktop: MCP calls of its agents, spliced
// to this process's own MCP servers. Any other stream is closed unanswered.
func (h *Host) ServePeer(ctx context.Context, first proto.Message, st pack.HalfCloser) {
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
	if h.cfg.Codec(provider) == nil {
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

// ScriptMCPPort is the port of the runner's proxy for the script tools; ok is false when the
// runner does not answer or has no script listener.
func (h *Host) ScriptMCPPort(ctx context.Context) (port int, ok bool) {
	if h.probeDown() {
		return 0, false
	}
	parent := ctx
	ctx, cancel := context.WithTimeout(ctx, rpcTimeout)
	defer cancel()
	env, err := h.cl.MCPEnv(ctx)
	if err != nil {
		// The caller's own cancel says nothing about the runner.
		if parent.Err() == nil {
			h.markDown()
		}
		h.cfg.Log.Warn("agent runner: mcp proxy unavailable", "scope", "scripts", "err", err)
		return 0, false
	}
	h.downUntil.Store(0)
	return env.Script, env.Script != 0
}

// probeDown says a script launch recently found the runner not answering.
func (h *Host) probeDown() bool { return time.Now().UnixNano() < h.downUntil.Load() }

func (h *Host) markDown() { h.downUntil.Store(time.Now().Add(probeBackoff).UnixNano()) }

// LocalUp says the runner answers one port request; it writes no rows.
func (h *Host) LocalUp(ctx context.Context) bool {
	_, ok := h.ScriptMCPPort(ctx)
	return ok
}

// Close detaches every session; agents keep running.
func (h *Host) Close() {
	if h.remote() != nil {
		return // the Manager owns the link
	}
	h.mu.Lock()
	olders := h.olders
	h.olders = map[string]*client.Client{}
	h.mu.Unlock()
	for _, c := range olders {
		c.Close()
	}
	h.cl.Close()
}

// hostRefusal is the named refusal of a launch that cannot run in a Docker host.
func hostRefusal(feature string) error {
	return errors.New(i18n.T("backend.space.hosts.notOnHost.body", map[string]string{"feature": feature}))
}

// hostDown is the named refusal of work whose host runner does not answer. Work for a host never
// runs on this machine instead.
func hostDown(name string) error {
	return errors.New(i18n.T("backend.space.hosts.runnerDown.body", map[string]string{"host": name}))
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
		if h.cfg.Codec(provider) == nil {
			h.unmark(terminalID)
			if rm := h.remote(); rm != nil { // a local terminal would run the agent on this machine
				return "", nil, hostRefusal("This agent")
			}
			return composed, env, nil
		}
		ctx, cancel := context.WithTimeout(context.Background(), rpcTimeout)
		defer cancel()
		he, herr := h.cl.HookEnv(ctx, terminalID)
		if herr != nil {
			h.unmark(terminalID)
			if rm := h.remote(); rm != nil {
				h.cfg.Log.Warn("host runner unavailable; refusing the launch", "scope", "ade", "host", rm.ID, "err", herr)
				return "", nil, hostDown(rm.Name)
			}
			h.cfg.Log.Warn("agent runner unavailable; launching on a local terminal", "scope", "ade", "err", herr)
			return composed, env, nil
		}
		if rm := h.remote(); rm != nil {
			if rm.Ship != nil {
				if composed, err = rm.Ship(ctx, terminalID, composed); err != nil {
					h.unmark(terminalID)
					return "", nil, fmt.Errorf("host %s: %w", rm.ID, err)
				}
			}
			env = withoutDesktopPaths(env)
		}
		h.mark(terminalID, provider)
		return composed, withHookEndpoint(env, he), nil
	}
}

// desktopOnly are the hook variables whose values name files or sockets of this machine.
var desktopOnly = []string{"KIRA_AGENT_STATUSLINE_SOCKET=", "KIRA_AGENT_STATUSLINE_TOKEN=", "KIRA_AGENT_CURL="}

func withoutDesktopPaths(env []string) []string {
	return slices.DeleteFunc(slices.Clone(env), func(e string) bool {
		return slices.ContainsFunc(desktopOnly, func(p string) bool { return strings.HasPrefix(e, p) })
	})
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
		if h.remote() != nil { // a local terminal would open in a directory of the host
			return nil, false, hostRefusal("This launch")
		}
		return nil, false, nil
	}
	spec := h.ptySpec(p)
	spec.Tag = agentTag(p.ID, provider)
	row := repos.RunnerSession{SessionID: p.ID, HostID: h.ID(), RunnerVer: h.cfg.Version, Kind: proto.ModePTY, Owner: p.ID}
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
	b, err := h.open(h.cl, p.ID, agentTag(p.ID, provider), sp.Pid, p.Cwd, false)
	if err != nil {
		return nil, false, err
	}
	return b, true, nil
}

// ptySpec is the spawn of an agent terminal: this machine's environment for the local runner,
// only the session variables for a host's, where they add to the host's own base.
func (h *Host) ptySpec(p terminal.OpenParams) proto.SpawnSpec {
	spec := proto.SpawnSpec{Session: p.ID, Mode: proto.ModePTY, Dir: p.Cwd, Cols: p.Cols, Rows: p.Rows}
	if rm := h.remote(); rm != nil {
		spec.Argv, spec.AddEnv = terminal.HostLaunchSpec(p, cmpShell(rm.Shell))
		return spec
	}
	spec.Argv, spec.Env = terminal.LaunchSpec(p, terminal.LoginShell())
	return spec
}

func cmpShell(s string) string {
	if s == "" {
		return RemoteShell
	}
	return s
}

// Reattach adopts a session this desktop started in an earlier life. ErrGone: the runner lost it.
func (h *Host) Reattach(terminalID, provider, cwd string) (terminal.Backend, error) {
	return h.reattach(terminalID, cwd, func(repos.RunnerSession) proto.Tag { return agentTag(terminalID, provider) })
}

// ReattachScript adopts a terminal script this desktop started in an earlier life; the run id is
// the row's owner. ErrGone: the runner lost it.
func (h *Host) ReattachScript(terminalID, cwd string) (terminal.Backend, string, error) {
	var runID string
	be, err := h.reattach(terminalID, cwd, func(r repos.RunnerSession) proto.Tag {
		runID = r.Owner
		return scriptTag(r.Owner)
	})
	return be, runID, err
}

func (h *Host) reattach(terminalID, cwd string, tagOf func(repos.RunnerSession) proto.Tag) (terminal.Backend, error) {
	rows, err := h.cfg.Store.ListByHost(h.ID())
	if err != nil {
		return nil, err
	}
	i := slices.IndexFunc(rows, func(r repos.RunnerSession) bool { return r.SessionID == terminalID })
	if i < 0 {
		return nil, ErrGone
	}
	cl, err := h.clientFor(rows[i].RunnerVer)
	if errors.Is(err, ErrGone) {
		_ = h.cfg.Store.Delete(terminalID)
		return nil, err
	}
	if err != nil {
		// The daemon may still hold the child: keep the row so StopStrayScripts retries.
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
	return h.open(cl, terminalID, tagOf(rows[i]), 0, cwd, true)
}

// clientFor is the link to the daemon of version ver; a version with no running daemon lost its
// sessions.
func (h *Host) clientFor(ver string) (*client.Client, error) {
	if ver == h.cfg.Version {
		return h.cl, nil
	}
	if rm := h.remote(); rm != nil {
		return rm.Older(ver)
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

func agentTag(terminalID, provider string) proto.Tag {
	return proto.Tag{Kind: proto.TagAgent, Owner: terminalID, Title: provider}
}

func scriptTag(runID string) proto.Tag {
	return proto.Tag{Kind: proto.TagScript, Owner: runID}
}

// ScriptBackend is the registry's runner backend for a terminal script: it starts the launch on
// the local runner. A runner that does not answer leaves the script on a local PTY (ok false), so a
// script never fails to start for want of one.
func (h *Host) ScriptBackend(p terminal.OpenParams) (terminal.Backend, bool, error) {
	if h.probeDown() {
		return nil, false, nil
	}
	row := repos.RunnerSession{SessionID: p.ID, HostID: h.ID(), RunnerVer: h.cfg.Version, Kind: proto.ModePTY, Owner: p.RunID}
	if err := h.cfg.Store.Put(row); err != nil {
		return nil, false, fmt.Errorf("agent runner: %w", err)
	}
	spec := h.ptySpec(p)
	spec.Tag = scriptTag(p.RunID)
	ctx, cancel := context.WithTimeout(context.Background(), rpcTimeout)
	defer cancel()
	sp, err := h.cl.Start(ctx, spec)
	if err != nil {
		_ = h.cfg.Store.Delete(p.ID)
		h.markDown()
		h.cfg.Log.Warn("agent runner unavailable; running the script on a local terminal", "scope", "scriptruns", "run", p.RunID, "err", err)
		return nil, false, nil
	}
	b, err := h.open(h.cl, p.ID, spec.Tag, sp.Pid, p.Cwd, false)
	if err != nil {
		h.killOrphan(h.cl, p.ID)
		return nil, false, err
	}
	return b, true, nil
}

// StopStrayScripts ends every script session the runner holds that keep does not list (terminal
// ids reattached by the caller), so no child outlives its run with nothing to stop it. A session
// that cannot be stopped now (link down) keeps its row, and the next start retries.
func (h *Host) StopStrayScripts(keep []string) {
	rows, err := h.cfg.Store.ListByHost(h.ID())
	if err != nil {
		h.cfg.Log.Warn("agent runner: list rows for stray scripts", "scope", "scriptruns", "err", err)
		return
	}
	unreachable := map[string]bool{} // by runner version
	for _, row := range rows {
		// Script PTY rows are owned by their run; agent PTY rows by their own session.
		if row.Kind != proto.ModePTY || row.Owner == row.SessionID || slices.Contains(keep, row.SessionID) || unreachable[row.RunnerVer] {
			continue
		}
		cl, err := h.clientFor(row.RunnerVer)
		if errors.Is(err, ErrGone) {
			_ = h.cfg.Store.Delete(row.SessionID)
			continue
		}
		if err != nil {
			unreachable[row.RunnerVer] = true
			h.cfg.Log.Warn("agent runner: stop stray script; will retry", "scope", "scriptruns", "session", row.SessionID, "err", err)
			continue
		}
		if !h.killOrphan(cl, row.SessionID) {
			unreachable[row.RunnerVer] = true
		}
	}
}

// killOrphan kills a started session nothing follows, forgets it on the daemon and deletes its row.
// It waits for the link: a signal sent offline would be lost. When the kill cannot be sent the row
// stays so a later StopStrayScripts retries; it returns false then.
func (h *Host) killOrphan(cl *client.Client, id string) bool {
	ctx, cancel := context.WithTimeout(context.Background(), cmp.Or(h.linkWait, rpcTimeout))
	defer cancel()
	if _, err := cl.Wait(ctx); err != nil {
		h.cfg.Log.Warn("agent runner: stop unfollowed session; will retry", "scope", "scriptruns", "session", id, "err", err)
		h.closeIdle(cl)
		return false
	}
	if err := cl.Signal(id, int(syscall.SIGKILL)); err != nil {
		h.cfg.Log.Warn("agent runner: stop unfollowed session; will retry", "scope", "scriptruns", "session", id, "err", err)
		h.closeIdle(cl)
		return false
	}
	h.forgetKilled(ctx, cl, id)
	if err := h.cfg.Store.Delete(id); err != nil {
		h.cfg.Log.Warn("agent runner: drop session row", "scope", "scriptruns", "session", id, "err", err)
	}
	h.closeIdle(cl)
	return true
}

// forgetKilled waits for a signalled session to exit, then forgets it so its journal goes too.
func (h *Host) forgetKilled(ctx context.Context, cl *client.Client, id string) {
	for {
		list, err := cl.List(ctx)
		if err != nil {
			h.cfg.Log.Warn("agent runner: list killed session", "scope", "scriptruns", "session", id, "err", err)
			return
		}
		i := slices.IndexFunc(list, func(s proto.SessionInfo) bool { return s.Session == id })
		if i < 0 {
			return
		}
		if !list[i].Running {
			if err := cl.Forget(ctx, id); err != nil {
				h.cfg.Log.Warn("agent runner: forget killed session", "scope", "scriptruns", "session", id, "err", err)
			}
			return
		}
		select {
		case <-time.After(killPoll):
		case <-ctx.Done():
			h.cfg.Log.Warn("agent runner: killed session did not exit", "scope", "scriptruns", "session", id)
			return
		}
	}
}

// closeIdle closes an older daemon's client that follows no session, so that daemon can idle out.
func (h *Host) closeIdle(cl *client.Client) {
	if cl == h.cl {
		return
	}
	h.mu.Lock()
	if h.users[cl] > 0 {
		h.mu.Unlock()
		return
	}
	owned := false
	for ver, c := range h.olders {
		if c == cl {
			delete(h.olders, ver)
			owned = true
		}
	}
	h.mu.Unlock()
	if owned {
		cl.Close()
	}
}

// SetStopping makes the quit in progress end every session instead of detaching it.
func (h *Host) SetStopping() { h.stopping.Store(true) }

// Stopping reports whether SetStopping was called.
func (h *Host) Stopping() bool { return h.stopping.Load() }

// Detaches reports whether quitting leaves terminalID's agent running on the runner.
func (h *Host) Detaches(terminalID string) bool {
	h.mu.Lock()
	_, ok := h.held[terminalID]
	h.mu.Unlock()
	return ok && !h.Stopping() && h.cfg.Keep(terminalID)
}

// Held is the sessions this desktop follows, from memory.
func (h *Host) Held() []livework.Item {
	h.mu.Lock()
	defer h.mu.Unlock()
	out := make([]livework.Item, 0, len(h.held))
	for id, tag := range h.held {
		out = append(out, livework.Item{Host: h.ID(), Kind: tag.Kind, Owner: ownerOr(tag, id), Runner: true})
	}
	return out
}

func ownerOr(tag proto.Tag, id string) string {
	if tag.Owner != "" {
		return tag.Owner
	}
	return id
}

// Keeps reports whether a quit in keep mode leaves item running: an agent when its terminal
// detaches, any other kind of runner work always.
func (h *Host) Keeps(it livework.Item) bool {
	if it.Kind == proto.TagAgent {
		return h.Detaches(it.Owner)
	}
	return true
}

// Links are the clients of the daemons that run now, this version's and earlier ones'. It never
// starts a daemon.
func (h *Host) Links(ctx context.Context) []livework.Link {
	if rm := h.remote(); rm != nil {
		out := []livework.Link{{Host: h.ID(), Name: rm.Name, Client: rm.Client}}
		vs, err := rm.LiveVersions(ctx)
		if err != nil {
			h.cfg.Log.Warn("agent runner: list host versions", "scope", "ade", "host", h.ID(), "err", err)
			return out
		}
		for _, v := range vs {
			if v == h.cfg.Version {
				continue
			}
			if cl, err := rm.Older(v); err == nil {
				out = append(out, livework.Link{Host: h.ID(), Name: rm.Name, Client: cl})
			}
		}
		return out
	}
	vs, err := h.launcher.Versions(ctx)
	if err != nil {
		h.cfg.Log.Warn("agent runner: list versions", "scope", "ade", "err", err)
		return nil
	}
	var out []livework.Link
	for _, v := range vs {
		if !v.Running {
			continue
		}
		cl, err := h.clientFor(v.Version)
		if err != nil {
			continue
		}
		out = append(out, livework.Link{Host: LocalHostID, Client: cl})
	}
	return out
}

// hold records a session this desktop follows; release forgets it.
func (h *Host) hold(id string, tag proto.Tag) {
	h.mu.Lock()
	h.held[id] = tag
	h.mu.Unlock()
}

func (h *Host) unhold(id string) {
	h.mu.Lock()
	delete(h.held, id)
	h.mu.Unlock()
}

// GC removes the dirs of stopped daemons no session row points at; the current version stays.
func (h *Host) GC() ([]string, error) {
	if h.remote() != nil {
		return nil, nil
	}
	rows, err := h.cfg.Store.ListByHost(h.ID())
	if err != nil {
		return nil, err
	}
	keep := []string{h.cfg.Version, filepath.Base(h.launcher.Dir(h.cfg.Version))}
	for _, r := range rows {
		keep = append(keep, r.RunnerVer)
	}
	return h.launcher.GC(keep...)
}

// open attaches a session. A reattached one (repaint) replays its journal into the new terminal and
// redraws on its first resize: this process has no screen state of the old one.
func (h *Host) open(cl *client.Client, id string, tag proto.Tag, pid int, cwd string, repaint bool) (*backend, error) {
	b := &backend{h: h, cl: cl, id: id, pid: pid, cwd: cwd, ready: make(chan struct{}), keep: func() bool { return true }}
	if tag.Kind == proto.TagAgent {
		b.codec = h.cfg.Codec(tag.Title)
		b.keep = func() bool { return h.cfg.Keep(id) }
	}
	open := cl.Open
	if repaint {
		b.redraw = true
		open = cl.OpenRepaint
	}
	ss, err := open(id, b)
	if err != nil {
		return nil, fmt.Errorf("agent runner: attach: %w", err)
	}
	b.ss = ss
	close(b.ready)
	h.hold(id, tag)
	h.follow(cl)
	return b, nil
}

// follow counts a session on an older daemon's client; unfollow closes that client with its last
// session, so a drained old daemon is left to idle out.
func (h *Host) follow(cl *client.Client) {
	if cl == h.cl {
		return
	}
	h.mu.Lock()
	h.users[cl]++
	h.mu.Unlock()
}

func (h *Host) unfollow(cl *client.Client) {
	if cl == h.cl {
		return
	}
	h.mu.Lock()
	h.users[cl]--
	if h.users[cl] > 0 {
		h.mu.Unlock()
		return
	}
	delete(h.users, cl)
	for ver, c := range h.olders {
		if c == cl {
			delete(h.olders, ver)
		}
	}
	h.mu.Unlock()
	cl.Close()
}

// backend is terminal.Backend over one runner session.
type backend struct {
	h     *Host
	cl    *client.Client
	ss    *client.Session
	id    string
	pid   int
	cwd   string
	codec harness.HookCodec
	ready chan struct{} // closed once ss is set; Apply may run while Open returns
	// keep reports whether a quit leaves the child running: a tracked agent, any script.
	keep     func() bool
	detached atomic.Bool

	// redraw, nudging, cols, rows, timer: the first resize of a reattached session goes out one
	// column narrow and settles to the real size after redrawDelay, so a full-screen TUI redraws.
	rmu     sync.Mutex
	redraw  bool
	nudging bool
	cols    uint16
	rows    uint16

	mu      sync.Mutex
	onData  func([]byte)
	pending [][]byte // output that arrived before Pump started
	exit    *proto.ExitPayload
}

func (b *backend) PID() int             { return b.pid }
func (b *backend) Write(p []byte) error { return b.ss.Input(p) }
func (b *backend) Cwd() string          { return b.cwd }

// redrawDelay is how long a reattached session stays one column narrow.
const redrawDelay = 150 * time.Millisecond

func (b *backend) Resize(cols, rows uint16) error {
	b.rmu.Lock()
	if b.nudging {
		b.cols, b.rows = cols, rows
		b.rmu.Unlock()
		return nil
	}
	if b.redraw && cols > 1 {
		b.redraw, b.nudging, b.cols, b.rows = false, true, cols, rows
		go func() {
			time.Sleep(redrawDelay)
			b.settle()
		}()
		b.rmu.Unlock()
		return b.ss.Resize(cols-1, rows)
	}
	b.rmu.Unlock()
	return b.ss.Resize(cols, rows)
}

// settle sends the latest requested size once the nudge window ends; a no-op when none is open.
func (b *backend) settle() {
	b.rmu.Lock()
	if !b.nudging {
		b.rmu.Unlock()
		return
	}
	b.nudging = false
	cols, rows := b.cols, b.rows
	b.rmu.Unlock()
	_ = b.ss.Resize(cols, rows)
}

// Repaint is the client Repainter: the output the old desktop already showed fills the held
// buffer ahead of what follows. Hooks stay delivered once, so only output is replayed.
func (b *backend) Repaint(r *proto.Record) error {
	if journalKind(r.Kind) == kindOutput {
		b.output(append([]byte(nil), r.Payload...))
	}
	return nil
}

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
	var ev harness.AgentEvent
	decoded := false
	if b.codec != nil {
		var err error
		var ok bool
		if ev, ok, err = b.codec.DecodeHook(b.id, hp.Body); err != nil {
			b.h.cfg.Log.Warn("agent runner: undecodable hook", "scope", "ade", "session", b.id, "seq", r.Seq, "err", err)
		}
		decoded = ok && err == nil
	}
	reply, waits := daemon.DecisionDeny(hp.Body, noDecider)
	blocked := false
	if decoded && waits && harness.Answerable(ev) && b.h.cfg.Answer != nil {
		if text := b.h.cfg.Answer(ev); text != "" {
			reply, blocked = b.codec.EncodeAnswer(ev, text), ev.Event == harness.EventTurnEnd
		}
	}
	if waits {
		<-b.ready
		// Answered at once; the runner drops a reply for a hook that already timed out (a replay).
		if err := b.ss.HookReply(r.Seq, reply); err != nil {
			b.h.cfg.Log.Warn("agent runner: decision reply", "scope", "ade", "session", b.id, "seq", r.Seq, "err", err)
		}
	}
	if decoded && !blocked {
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

	defer b.h.unfollow(b.cl) // after the forget of an exited session
	<-b.ss.Done()
	b.h.unhold(b.id)

	err := b.ss.Err()
	b.mu.Lock()
	exit := b.exit
	b.mu.Unlock()
	if err == nil && exit != nil {
		b.release()
		return exit.Code, nil
	}
	if b.detached.Load() && errors.Is(err, client.ErrClosed) {
		return -1, fmt.Errorf("%w: session %s keeps running on the runner", terminal.ErrDetached, b.id)
	}
	var pe *proto.Error
	if errors.As(err, &pe) {
		_ = b.h.cfg.Store.Delete(b.id) // the runner no longer has it
		b.h.unship(b.id)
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
	b.h.unship(b.id)
}

// Stop hangs the agent up, kills it after the grace period, and detaches as the last resort (a
// runner that does not answer). On a quit it only detaches a session the tracker keeps.
func (b *backend) Stop(cause terminal.CloseCause, done <-chan struct{}) {
	grace, killWait := terminal.CloseTimings()
	if cause == terminal.CauseQuit && !b.h.Stopping() && b.keep() {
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
	b.settle() // leave the PTY at its real size
	b.detached.Store(true)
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
