// Package hostplace is where a host task's pieces meet: the runner link of its host, the desktop's
// mirror and routed ops, the seed, the task folder Store and the runner a launch goes to. ADE
// reaches hosts only through a Place.
package hostplace

import (
	"context"
	"errors"
	"fmt"
	"io"
	"log/slog"
	"path"
	"path/filepath"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentrunner"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts/hostgit"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts/hoststore"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/pack"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// Layout of a Docker host's container, the one the image and the runner share. Config overrides
// both for a host that is not a container (flow tests).
const (
	WorkRoot   = "/kira/work"
	RunnerPath = "/opt/kira/bin/kira-runner"
)

// Config wires a Place.
type Config struct {
	Manager *hosts.Manager
	Hosts   interface {
		Get(id string) (hosts.Host, error)
	}
	// Home is <KiraSpaceHome>: mirrors and task caches live under Home/hosts/<id>.
	Home string
	// Kira is the executable that answers `gitbridge`.
	Kira string
	// Git is this machine's git, asked again for each use so the git path setting applies.
	Git func() hostgit.Git
	// Sources maps a repository id to the user's clone on this machine.
	Sources func(repoID string) (string, error)
	// Creds runs fn with the environment git needs to log in to origin; see hostgit.Ops.
	Creds   func(ctx context.Context, fn func(env []string) error) error
	OpStore hostgit.OpStore
	// OwnsBranch reports whether a task placed on hostID has branch in repoID: the only branches
	// the host may push through the desktop.
	OwnsBranch func(hostID, repoID, branch string) (bool, error)
	// MCP answers MCPDial streams of a host's agents (agentrunner.Host.ServePeer).
	MCP func(ctx context.Context, first proto.Message, st pack.HalfCloser)
	// ShipRoots are the folders whose files a launch command may name and the host gets a copy of:
	// the temp dir and the Kira home. Files elsewhere stay the host's own.
	ShipRoots []string
	// Shell is the shell in a host; empty is agentrunner.RemoteShell.
	Shell string
	// WorkRoot is the work volume in a host; empty is WorkRoot. Worktrees, task folders and launch
	// files live under it.
	WorkRoot string
	// Runner is the runner binary in a host; empty is RunnerPath.
	Runner string
	Log    *slog.Logger
}

// Place implements hostgit.Link and builds the per-host pieces on demand.
type Place struct {
	cfg    Config
	bridge *hostgit.Bridge

	mu     sync.Mutex
	stores map[string]hostStore // by host and task
}

var _ hostgit.Link = (*Place)(nil)

// New starts the pack bridge `git fetch ext::` calls go through.
func New(cfg Config) (*Place, error) {
	if cfg.Log == nil {
		cfg.Log = slog.Default()
	}
	if cfg.WorkRoot == "" {
		cfg.WorkRoot = WorkRoot
	}
	if cfg.Runner == "" {
		cfg.Runner = RunnerPath
	}
	p := &Place{cfg: cfg}
	b, err := hostgit.NewBridge(p)
	if err != nil {
		return nil, err
	}
	p.bridge = b
	return p, nil
}

// Close stops the pack bridge.
func (p *Place) Close() error { return p.bridge.Close() }

// ErrOffline is what a host without a live runner link answers.
var ErrOffline = hostgit.ErrOffline

// Conn is the live link of hostID, or ErrOffline: it never starts a host.
func (p *Place) Conn(ctx context.Context, hostID string) (*client.Conn, error) {
	cl, err := p.cfg.Manager.Existing(hostID)
	if err != nil {
		return nil, ErrOffline
	}
	if s, _ := cl.State(); s != client.StateConnected {
		return nil, ErrOffline
	}
	return cl.Wait(ctx)
}

func (p *Place) mirrors(hostID string) *hostgit.Mirrors {
	return &hostgit.Mirrors{Dir: filepath.Join(p.cfg.Home, "hosts", hostID, "mirrors"), Git: p.cfg.Git()}
}

func (p *Place) opsOf(hostID string) *hostgit.Ops {
	return &hostgit.Ops{
		HostID: hostID, RunnerVer: func() string { return p.cfg.Manager.Info(hostID).RunnerVersion }, Mirrors: p.mirrors(hostID), Bridge: p.bridge, Link: p, Kira: p.cfg.Kira,
		Sources: p.cfg.Sources, Creds: p.cfg.Creds, Store: p.cfg.OpStore,
		OwnsBranch: func(repoID, branch string) (bool, error) { return p.cfg.OwnsBranch(hostID, repoID, branch) },
		OnError:    func(err error) { p.cfg.Log.Warn("host git op record", "scope", "ade", "host", hostID, "err", err) },
	}
}

// Peer answers the streams hostID's runner opens: MCP calls, reverse pack streams, routed ops.
func (p *Place) Peer(hostID string) func(ctx context.Context, first proto.Message, st pack.HalfCloser) {
	return func(ctx context.Context, first proto.Message, st pack.HalfCloser) {
		if _, ok := first.(*proto.MCPDial); ok && p.cfg.MCP != nil {
			p.cfg.MCP(ctx, first, st)
			return
		}
		hostgit.PeerHandler(p.mirrors(hostID), p.opsOf(hostID))(ctx, first, st)
	}
}

// SeedRequest names one seed.
type SeedRequest struct {
	HostID, RepoID, Base, Branch string
	// Log receives each seed step line.
	Log func(line string)
}

// Seed puts the base branch of the repository into hostID and creates the worktree, starting the
// host first. It returns the worktree's host path.
func (p *Place) Seed(ctx context.Context, rq SeedRequest) (string, error) {
	h, err := p.cfg.Hosts.Get(rq.HostID)
	if err != nil {
		return "", err
	}
	if err := p.cfg.Manager.Ready(rq.HostID); err != nil {
		return "", fmt.Errorf("host %s: %w", h.Name, err)
	}
	if _, err := p.cfg.Manager.Client(ctx, rq.HostID); err != nil {
		return "", fmt.Errorf("host %s: %w", h.Name, err)
	}
	src, err := p.cfg.Sources(rq.RepoID)
	if err != nil {
		return "", err
	}
	sd := &hostgit.Seeder{Mirrors: p.mirrors(rq.HostID), Link: p, Files: files{p}, Log: rq.Log}
	spec := hostgit.SeedSpec{
		HostID: rq.HostID, RepoID: rq.RepoID, Source: src, Base: rq.Base, Branch: rq.Branch,
		WorkRoot: p.cfg.WorkRoot, Runner: p.cfg.Runner,
	}
	if h.SeedDepth != nil {
		spec.Depth = *h.SeedDepth
	}
	res, err := sd.Seed(ctx, spec)
	return res.Worktree, err
}

// Worktree is the host path of a task's worktree.
func (p *Place) Worktree(repoID, branch string) string {
	return hostgit.WorktreePath(p.cfg.WorkRoot, repoID, branch)
}

// Work is the work volume in a host.
func (p *Place) Work() string { return p.cfg.WorkRoot }

// TaskRoot is the host path of a task's folder.
func (p *Place) TaskRoot(taskID string) string { return path.Join(p.cfg.WorkRoot, "tasks", taskID) }

// Store is the Store of a task folder in hostID; the host is started when it is down. One Store
// serves a task for as long as its host keeps one link, so the offline cache opens once.
func (p *Place) Store(ctx context.Context, hostID, taskID string) (*hoststore.Store, error) {
	cl, err := p.cfg.Manager.Client(ctx, hostID)
	if err != nil {
		return nil, err
	}
	return p.storeOf(cl, hostID, taskID)
}

// StoreIfStarted is Store for a caller that must not start a stopped host: it answers
// hosts.ErrNotStarted instead.
func (p *Place) StoreIfStarted(hostID, taskID string) (*hoststore.Store, error) {
	cl, err := p.cfg.Manager.ClientIfStarted(hostID)
	if err != nil {
		return nil, err
	}
	return p.storeOf(cl, hostID, taskID)
}

func (p *Place) storeOf(cl *client.Client, hostID, taskID string) (*hoststore.Store, error) {
	key := hostID + "\x00" + taskID
	p.mu.Lock()
	defer p.mu.Unlock()
	if s, ok := p.stores[key]; ok && s.client == cl {
		return s.store, nil
	}
	st, err := hoststore.New(hoststore.Config{
		Client: cl, Root: p.TaskRoot(taskID),
		Cache: filepath.Join(p.cfg.Home, "hosts", hostID, "taskcache", taskID), Log: p.cfg.Log,
	})
	if err != nil {
		return nil, err
	}
	if p.stores == nil {
		p.stores = map[string]hostStore{}
	}
	p.stores[key] = hostStore{client: cl, store: st}
	return st, nil
}

// Forget drops what the desktop keeps for a removed host: its cached task stores, mirrors and task
// folder copies under <Home>/hosts/<id>. Host ids are fresh per add, so nothing reuses them.
func (p *Place) Forget(hostID string) error {
	if hostID == "" || hostID != filepath.Base(hostID) || hostID == "." || hostID == ".." {
		return fmt.Errorf("hostplace: bad host id %q", hostID)
	}
	p.mu.Lock()
	for key := range p.stores {
		if strings.HasPrefix(key, hostID+"\x00") {
			delete(p.stores, key)
		}
	}
	p.mu.Unlock()
	return fileservice.Host().RemoveAll(filepath.Join(p.cfg.Home, "hosts", hostID))
}

type hostStore struct {
	client *client.Client
	store  *hoststore.Store
}

// olderTimeout bounds the lookup of an earlier runner version's daemon.
const olderTimeout = 30 * time.Second

// Remote is the runner of hostID for an agentrunner.Fleet, starting the host when it is down.
func (p *Place) Remote(ctx context.Context, hostID string) (*agentrunner.Remote, error) {
	if err := p.cfg.Manager.Ready(hostID); err != nil {
		name := hostID
		if h, gerr := p.cfg.Hosts.Get(hostID); gerr == nil {
			name = h.Name
		}
		return nil, fmt.Errorf("host %s: %w", name, err)
	}
	cl, err := p.cfg.Manager.Client(ctx, hostID)
	if err != nil {
		return nil, err
	}
	name := hostID
	if h, gerr := p.cfg.Hosts.Get(hostID); gerr == nil {
		name = h.Name
	}
	return &agentrunner.Remote{
		ID: hostID, Name: name, Client: cl, Shell: p.cfg.Shell,
		Ship: func(ctx context.Context, terminalID, command string) (string, error) {
			return ship(ctx, cl, p.cfg.WorkRoot, p.cfg.ShipRoots, terminalID, command)
		},
		Unship: func(ctx context.Context, terminalID string) error {
			return unship(ctx, cl, p.cfg.WorkRoot, terminalID)
		},
		Older: func(ver string) (*client.Client, error) {
			ctx, cancel := context.WithTimeout(context.Background(), olderTimeout)
			defer cancel()
			c, err := p.cfg.Manager.Older(ctx, hostID, ver)
			if errors.Is(err, hosts.ErrNoDaemon) {
				return nil, agentrunner.ErrGone
			}
			return c, err
		},
		LiveVersions: func(ctx context.Context) ([]string, error) {
			return p.cfg.Manager.LiveVersions(ctx, hostID)
		},
	}, nil
}

// files is hostgit.Files over the runner's file ops.
type files struct{ p *Place }

func (f files) client(ctx context.Context, hostID string) (*client.Client, error) {
	return f.p.cfg.Manager.Client(ctx, hostID)
}

func (f files) Write(ctx context.Context, hostID, hostPath string, r io.Reader, size int64) error {
	cl, err := f.client(ctx, hostID)
	if err != nil {
		return err
	}
	_, err = cl.Files(path.Dir(hostPath)).WriteStream(ctx, path.Base(hostPath), r, size)
	return err
}

func (f files) Remove(ctx context.Context, hostID, hostPath string) error {
	cl, err := f.client(ctx, hostID)
	if err != nil {
		return err
	}
	if err := cl.Files(path.Dir(hostPath)).Remove(ctx, path.Base(hostPath)); err != nil && !errors.Is(err, hostgit.ErrOffline) {
		return err
	}
	return nil
}
