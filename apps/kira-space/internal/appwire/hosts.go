package appwire

import (
	"context"
	"fmt"
	"log/slog"
	"os"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentrunner"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitaskpass"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitcred"
	hostspkg "github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts/dockerhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts/hostgit"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts/hostplace"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/docker"
)

// wireDockerHosts builds the Docker host side of the runner: the host store, the Manager over the
// Docker backend, the Place ADE seeds and launches host tasks through, and the fleet's route to
// each host's runner. Failure leaves every task Local.
func (w *Wired) wireDockerHosts(fleet *agentrunner.Fleet, repositories *repos.Repos, git gitWired, version string) {
	if w.Docker == nil {
		return
	}
	kira, err := os.Executable()
	if err != nil {
		slog.Warn("docker hosts: executable", "scope", "ade", "err", err)
		return
	}
	store := &hostspkg.Store{DB: repositories.HostGitOps.DB, Dialect: repositories.HostGitOps.Dialect}
	mgr := &hostspkg.Manager{
		Hosts: store, Seqs: repositories.RunnerSessions, KiraVersion: version,
		Backend: &dockerhost.Backend{
			Docker: docker.ConnectionOf(w.Docker.BoundService),
			Runner: dockerhost.Runner{Version: version, Binary: func(goos, goarch string) (string, error) {
				p, ok := agentrunner.BundledFor(goos, goarch)
				if !ok {
					return "", fmt.Errorf("no bundled kira-runner for %s/%s", goos, goarch)
				}
				return p, nil
			}},
		},
	}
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
		OpStore: repositories.HostGitOps,
		MCP:     w.AgentRunner.ServePeer,
	})
	if err != nil {
		slog.Warn("docker hosts: place", "scope", "ade", "err", err)
		return
	}
	mgr.Peer = place.Peer
	fleet.Remote = place.Remote
	w.HostsMgr, w.HostPlace = mgr, place
}

// hostPrompter asks for the credential of a routed git op; no window started it, so any may answer.
type hostPrompter struct{ relay *gitcred.Relay }

func (p hostPrompter) Ask(ctx context.Context, req gitaskpass.Request) (string, bool) {
	return p.relay.AskFrom(ctx, "", "Docker host", req)
}
