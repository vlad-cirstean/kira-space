package appwire

import (
	"context"
	"errors"
	"log/slog"
	"net"
	"path/filepath"
	"strconv"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentrunner"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/buildinfo"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/hosts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/terminal"
)

// RunnerOptions turns on agent terminals on the local kira-runner. Nil keeps every agent on a
// local PTY.
type RunnerOptions struct {
	// Source is the bundled kira-runner binary.
	Source string
	// Home is the runner state root; "" is <KiraSpaceHome>/runner.
	Home string
	// Version names this desktop's daemon dir; "" is the build version.
	Version string
	// HostBackend replaces the Docker engine behind the Docker hosts, and HostWorkRoot and
	// HostRunner the work volume and runner paths in them (flow-test seam: a local runner stands
	// in for a container); nil and empty keep Docker and its layout.
	HostBackend  hosts.Backend
	HostWorkRoot string
	HostRunner   string
}

// runnerDirs is the runner home and this desktop's runner version, each defaulted.
func runnerDirs(o *RunnerOptions) (home, version string) {
	home, version = o.Home, o.Version
	if home == "" {
		home = filepath.Join(config.KiraSpaceHome(), "runner")
	}
	if version == "" {
		version = buildinfo.Version
	}
	return home, version
}

// hookDir is where the agent hook shim and settings live: inside the runner version dir, so they
// outlive the desktop as long as the daemon's agents do. "" without a runner.
func hookDir(o *RunnerOptions) string {
	if o == nil || o.Source == "" {
		return ""
	}
	home, version := runnerDirs(o)
	return filepath.Join(home, version, "agent-hooks")
}

// wireAgentRunner builds the runner host and routes agent terminals through it: launches compose
// the runner's hook endpoint, the registry starts marked launches on it, quits detach, and agents
// the last process left on the runner reattach. Failure leaves agents local.
func (w *Wired) wireAgentRunner(
	o *RunnerOptions, repositories *repos.Repos, registry *terminal.Registry, tracker *ade.Tracker,
	hooks *harness.Hooks, agents harness.Selector, emitter appevent.Emitter, broker terminalArbiter, git gitWired,
) {
	if o == nil || o.Source == "" {
		return
	}
	home, version := runnerDirs(o)
	host := agentrunner.New(agentrunner.Config{
		Home: home, Version: version, Source: o.Source, KiraVersion: buildinfo.Version,
		Store: repositories.RunnerSessions,
		Codec: func(provider string) harness.HookCodec {
			p, ok := agents.Registry.Get(provider)
			if !ok {
				return nil
			}
			d, _ := p.(harness.HookCodec)
			return d
		},
		Deliver: hooks.Deliver,
		Answer:  tracker.Answer,
		MCPAddr: w.mcpAddr,
		Keep:    func(terminalID string) bool { _, ok := tracker.RecordOf(terminalID); return ok },
	})
	w.AgentRunner = host
	fleet := &agentrunner.Fleet{Local: host}
	w.AgentFleet = fleet
	w.wireDockerHosts(fleet, repositories, git, version, o)
	registry.SetRunnerBackend(fleet.Backend)
	tracker.SetDetaches(fleet.Detaches)
	tracker.SetHooks(fleet.Compose(hooks.Compose))
	tracker.SetPlacer(func(terminalID, taskID string) {
		if t, err := repositories.AdeTasks.GetTask(taskID); err == nil {
			fleet.Place(terminalID, t.HostID)
		}
	})
	if _, err := host.GC(); err != nil {
		slog.Warn("agent runner: gc", "scope", "ade", "err", err)
	}

	// Hosts that kept sessions through the quit join first, so their agents and runs reattach.
	rejoinCtx, cancelRejoin := context.WithTimeout(context.Background(), 2*time.Minute)
	if err := fleet.Rejoin(rejoinCtx); err != nil {
		slog.Warn("agent runner: rejoin hosts", "scope", "ade", "err", err)
	}
	cancelRejoin()

	svc := &terminal.Service{Emit: emitter, Registry: registry}
	tracker.ReattachAll(func(rec model.AdeSession) bool {
		be, err := fleet.Reattach(context.Background(), fleet.HostOfSession(rec.TerminalID), rec.TerminalID, rec.Provider, rec.Cwd)
		if err != nil {
			if !errors.Is(err, agentrunner.ErrGone) {
				slog.Warn("agent runner: reattach", "scope", "ade", "session", rec.ID, "err", err)
			}
			return false
		}
		_, err = svc.Reattach(terminal.OpenParams{
			ID: rec.TerminalID, Cwd: rec.Cwd, Cols: 80, Rows: 24, Agent: true, Backend: be,
		}, rec.TerminalID, func(b []byte) { broker.Output(rec.TerminalID, b) }, func() { broker.Exited(rec.TerminalID) })
		if err != nil {
			slog.Warn("agent runner: register reattached terminal", "scope", "ade", "session", rec.ID, "err", err)
			return false
		}
		return true
	})
	// Settings of terminals the runner no longer holds go; reattached agents keep theirs.
	if rows, err := repositories.RunnerSessions.ListByHost(host.ID()); err == nil {
		keep := make([]string, len(rows))
		for i, r := range rows {
			keep[i] = r.SessionID
		}
		hooks.PruneSettings(keep)
	}
}

// mcpAddr is where the runner's proxy reaches this desktop's own MCP server for which. The board
// and the DB pool exist after the host does, so both are read when a call arrives.
func (w *Wired) mcpAddr(which string) string {
	port := 0
	switch which {
	case proto.MCPAgent:
		if w.AdeBoard != nil {
			port = w.AdeBoard.MCPPort()
		}
	case proto.MCPDB:
		if w.blockIn.Sessions != nil {
			if p, err := w.blockIn.Sessions.Port(context.Background(), door.Empty{}); err == nil {
				port = p.Port
			}
		}
	case proto.MCPScript:
		if w.runs != nil {
			port = w.runs.MCPPort()
		}
	}
	if port == 0 {
		return ""
	}
	return net.JoinHostPort("127.0.0.1", strconv.Itoa(port))
}

// runnerMCP is the board's view of the runner host; nil when agents run on local terminals.
func (w *Wired) runnerMCP() ade.RunnerHost {
	if w.AgentFleet == nil {
		return nil
	}
	return w.AgentFleet
}

// terminalArbiter is the part of the mobile terminal broker a reattached agent feeds.
type terminalArbiter interface {
	Output(id string, data []byte)
	Exited(id string)
}
