package appwire

import (
	"context"
	"fmt"
	"log/slog"
	"os"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentrunner"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitaskpass"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitcred"
	hostspkg "github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts/dockerhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts/hostgit"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts/hostplace"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles/store"
	"github.com/kirathecat/kira-studio/internal/docker"
)

// wireDockerHosts builds the Docker host side of the runner: the host store, the Manager over the
// Docker backend, the Place ADE seeds and launches host tasks through, and the fleet's route to
// each host's runner. Failure leaves every task Local.
func (w *Wired) wireDockerHosts(fleet *agentrunner.Fleet, repositories *repos.Repos, git gitWired, version string, o *RunnerOptions) {
	if w.Docker == nil && o.HostBackend == nil {
		return
	}
	kira, err := os.Executable()
	if err != nil {
		slog.Warn("docker hosts: executable", "scope", "ade", "err", err)
		return
	}
	store := &hostspkg.Store{DB: repositories.HostGitOps.DB, Dialect: repositories.HostGitOps.Dialect}
	backend := o.HostBackend
	if backend == nil {
		backend = &dockerhost.Backend{
			Docker: docker.ConnectionOf(w.Docker.BoundService),
			Runner: dockerhost.Runner{Version: version, Binary: func(goos, goarch string) (string, error) {
				p, ok := agentrunner.BundledFor(goos, goarch)
				if !ok {
					return "", fmt.Errorf("no bundled kira-runner for %s/%s", goos, goarch)
				}
				return p, nil
			}},
		}
	}
	mgr := &hostspkg.Manager{Hosts: store, Seqs: repositories.RunnerSessions, KiraVersion: version, Backend: backend}
	gitPath := adeGitPathSetting(repositories)
	place, err := hostplace.New(hostplace.Config{
		Manager: mgr, Hosts: store, Home: config.KiraSpaceHome(), Kira: kira,
		Git: func() hostgit.Git {
			return hostgit.Git{Runner: git.runner, Path: git.discovery.Status(context.Background(), gitPath()).Path}
		},
		Sources: func(repoID string) (string, error) {
			rec, err := repositories.CodeRepos.Get(repoID)
			if err != nil {
				return "", err
			}
			return rec.Root, nil
		},
		Creds: func(ctx context.Context, fn func(env []string) error) error {
			if git.askpassBroker == nil || !git.askpassBroker.ShouldInterpose("") {
				return fn(nil)
			}
			return git.askpassBroker.WithOp(ctx, hostPrompter{relay: w.CredentialRelay}, func(opEnv []string) error {
				return fn(append(git.askpassBroker.Env(), opEnv...))
			})
		},
		OwnsBranch: repositories.AdeTasks.HostBranchOwned,
		OpStore:    repositories.HostGitOps, ShipRoots: []string{os.TempDir(), config.KiraSpaceHome()},
		MCP: w.AgentRunner.ServePeer, WorkRoot: o.HostWorkRoot, Runner: o.HostRunner,
	})
	if err != nil {
		slog.Warn("docker hosts: place", "scope", "ade", "err", err)
		return
	}
	mgr.Peer = place.Peer
	fleet.Remote = place.Remote
	fleet.Running = mgr.Running
	w.HostsMgr, w.HostPlace = mgr, place
	w.hostStore = store
}

// wireHostsSvc builds the Settings service over the host records. The runtime is the manager when
// Docker hosts are wired; a state change pushes the list.
func (w *Wired) wireHostsSvc(repositories *repos.Repos) {
	records := w.hostStore
	if records == nil {
		records = &hostspkg.Store{DB: repositories.HostGitOps.DB, Dialect: repositories.HostGitOps.Dialect}
	}
	svc := &bridge.HostsService{Records: records, OpLog: repositories.HostGitOps, Emit: w.Emitter}
	if w.Docker != nil {
		svc.Remote = docker.ConnectionOf(w.Docker.BoundService).EndpointRemote
	}
	if w.HostPlace != nil {
		svc.Removed = w.HostPlace.Forget
	}
	svc.StopWork = func(ctx context.Context, hostID string) error {
		if w.Work == nil {
			return nil
		}
		return w.Work.StopAll(ctx, hostID)
	}
	if w.HostsMgr != nil {
		svc.Runtime = w.HostsMgr
		w.HostsMgr.SetOnChange(func(string, hostspkg.Info) { bridge.PublishHosts(svc) })
	}
	w.HostsSvc = svc
}

// adeHosts is the board's view of the Docker hosts; nil when none are wired.
func (w *Wired) adeHosts() ade.HostPlace {
	if w.HostPlace == nil {
		return nil
	}
	return adeHostPlace{place: w.HostPlace, store: w.hostStore, fleet: w.AgentFleet}
}

type adeHostPlace struct {
	place *hostplace.Place
	store *hostspkg.Store
	fleet *agentrunner.Fleet
}

func (a adeHostPlace) Name(hostID string) (string, error) {
	h, err := a.store.Get(hostID)
	return h.Name, err
}

func (a adeHostPlace) Seed(ctx context.Context, hostID, repoID, base, branch string, log func(string)) (string, error) {
	return a.place.Seed(ctx, hostplace.SeedRequest{HostID: hostID, RepoID: repoID, Base: base, Branch: branch, Log: log})
}

func (a adeHostPlace) Worktree(repoID, branch string) string {
	return a.place.Worktree(repoID, branch)
}

func (a adeHostPlace) TaskStore(ctx context.Context, hostID, taskID string) (store.Follower, error) {
	if !ade.StartsHost(ctx) {
		st, err := a.place.StoreIfStarted(hostID, taskID)
		if err != nil {
			return nil, err
		}
		return st, nil
	}
	st, err := a.place.Store(ctx, hostID, taskID)
	if err != nil {
		return nil, err
	}
	return st, nil
}

func (a adeHostPlace) Work() string { return a.place.Work() }

func (a adeHostPlace) TaskRoot(taskID string) string { return a.place.TaskRoot(taskID) }

func (a adeHostPlace) Runner(ctx context.Context, hostID string) (ade.RunnerHost, error) {
	return a.fleet.For(ctx, hostID)
}

// hostPrompter asks for the credential of a routed git op; no window started it, so any may answer.
type hostPrompter struct{ relay *gitcred.Relay }

func (p hostPrompter) Ask(ctx context.Context, req gitaskpass.Request) (string, bool) {
	return p.relay.AskFrom(ctx, "", "Docker host", req)
}

// inHost says a prepared agent launch belongs to a host task, whose folder this machine lacks.
func inHost(tracker *ade.Tracker, repositories *repos.Repos) func(terminalID string) bool {
	return func(terminalID string) bool {
		taskID := tracker.PendingTaskOf(terminalID)
		if taskID == "" {
			return false
		}
		t, err := repositories.AdeTasks.GetTask(taskID)
		return err == nil && t.HostID != ""
	}
}
