package ade

import (
	"context"
	"log/slog"
	"slices"

	"github.com/kirathecat/kira-studio/internal/harness"
)

// RunnerHost is the kira-runner a launch's agent may run on: where its MCP proxy listens, so the
// agent's config carries endpoints that outlive this process, and the headless runs it holds.
type RunnerHost interface {
	// MCPPorts returns the proxy's agent and DB ports; ok is false when the provider's agent stays
	// on this process's own terminal.
	MCPPorts(ctx context.Context, provider string) (agent, db int, ok bool)
	// NewRun is the runner session of one headless run; detach tells a quit from a stop.
	NewRun(runID string, detach func(context.Context) bool) harness.Reattachable
	// NewRunGap is NewRun for output that is stored: onGap runs once when the runner lost output
	// the run had not read.
	NewRunGap(runID string, detach func(context.Context) bool, onGap func()) harness.Reattachable
	// LocalUp says the local runner answers; it writes nothing, so launches may probe at once.
	LocalUp(ctx context.Context) bool
	// HeldRuns lists the runs whose session the runner still holds.
	HeldRuns(ctx context.Context) ([]string, error)
	// DropRun forgets a run's session: nothing follows it.
	DropRun(ctx context.Context, runID string)
}

// runnerPorts are the proxy ports for a launch, zero for an agent that stays local.
func (b *TaskBoard) runnerPorts(ctx context.Context, provider string) (agent, db int) {
	if b.deps.AgentRunner == nil || b.deps.GrantStore == nil {
		return 0, 0
	}
	if a, d, ok := b.deps.AgentRunner.MCPPorts(ctx, provider); ok {
		return a, d
	}
	return 0, 0
}

// grantProvider resolves the provider of a stored grant.
func (b *TaskBoard) grantProvider(id string) harness.Provider {
	p, err := b.deps.Agent.For(id)
	if err != nil {
		return nil
	}
	return p
}

// RestoreRunnerGrants registers the stored MCP grants of reattached TUI records and adopted runs
// again, so the tokens their agents hold keep working, and drops the grants of every other
// session. alsoKeep names owners of grants another server restores (script runs): they only
// survive the prune. Run it after the tracker reattached, ReattachRuns ran and before Recover.
func (b *TaskBoard) RestoreRunnerGrants(recordIDs, alsoKeep []string) {
	if b.deps.GrantStore == nil {
		return
	}
	keep := slices.Concat(recordIDs, alsoKeep)
	for _, id := range recordIDs {
		runID, release, err := b.restoreGrants(id)
		if err != nil {
			slog.Warn("ade: restore agent grants", "scope", "ade", "session", id, "err", err)
			continue
		}
		if release != nil {
			b.bindTUI(id, runID, release)
		}
	}
	for _, id := range b.adoptedSessions() {
		keep = append(keep, id)
		if _, release, err := b.restoreGrants(id); err != nil {
			slog.Warn("ade: restore run grants", "scope", "ade", "session", id, "err", err)
		} else {
			b.setAdoptedRelease(id, release)
		}
	}
	if err := b.deps.GrantStore.Prune(keep); err != nil {
		slog.Warn("ade: prune agent grants", "scope", "ade", "err", err)
	}
}

// restoreGrants registers the stored grants of session id; release is nil when it has none.
func (b *TaskBoard) restoreGrants(id string) (runID string, release func(), err error) {
	grants, releaseAgent, err := b.agent.Restore(id)
	if err != nil || len(grants) == 0 {
		return "", nil, err
	}
	releaseDb := func() {}
	if b.deps.DbMcp != nil {
		if releaseDb, err = b.deps.DbMcp.Restore(id); err != nil {
			releaseAgent()
			return "", nil, err
		}
	}
	return grants[0].RunID, joinRelease(b.spaceRelease(grants[0], releaseAgent), releaseDb), nil
}

// MCPPort is the loopback port of this process's own agent MCP server, 0 while it is not running.
func (b *TaskBoard) MCPPort() int { return b.agent.Port() }
