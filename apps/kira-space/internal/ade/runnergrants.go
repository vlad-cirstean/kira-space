package ade

import (
	"context"
	"log/slog"

	"github.com/kirathecat/kira-studio/internal/harness"
)

// RunnerMCP says whether a launch's agent runs on a kira-runner and where the runner's MCP proxy
// listens, so the agent's config can carry endpoints that outlive this process.
type RunnerMCP interface {
	// MCPPorts returns the proxy's agent and DB ports; ok is false when the provider's agent stays
	// on this process's own terminal.
	MCPPorts(ctx context.Context, provider string) (agent, db int, ok bool)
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

// RestoreRunnerGrants registers the stored MCP grants of reattached TUI records again, so the
// tokens their agents hold keep working, and drops the grants of every other session. Run it after
// the tracker reattached and before Recover.
func (b *TaskBoard) RestoreRunnerGrants(recordIDs []string) {
	if b.deps.GrantStore == nil {
		return
	}
	for _, id := range recordIDs {
		if err := b.restoreGrants(id); err != nil {
			slog.Warn("ade: restore agent grants", "scope", "ade", "session", id, "err", err)
		}
	}
	if err := b.deps.GrantStore.Prune(recordIDs); err != nil {
		slog.Warn("ade: prune agent grants", "scope", "ade", "err", err)
	}
}

func (b *TaskBoard) restoreGrants(recordID string) error {
	grants, releaseAgent, err := b.agent.Restore(recordID)
	if err != nil {
		return err
	}
	if len(grants) == 0 {
		return nil
	}
	releaseDb := func() {}
	if b.deps.DbMcp != nil {
		if releaseDb, err = b.deps.DbMcp.Restore(recordID); err != nil {
			releaseAgent()
			return err
		}
	}
	release := b.spaceRelease(grants[0], releaseAgent)
	b.bindTUI(recordID, grants[0].RunID, joinRelease(release, releaseDb))
	return nil
}

// MCPPort is the loopback port of this process's own agent MCP server, 0 while it is not running.
func (b *TaskBoard) MCPPort() int { return b.agent.Port() }
