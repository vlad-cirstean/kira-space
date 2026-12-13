package ade

import (
	"fmt"
	"slices"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/harness"
)

// DbMcpSessions mints the per-session Kira Studio server entry.
type DbMcpSessions interface {
	Grant(dbmcp.SessionIdentity) (harness.MCPServer, func(), error)
	// Restore registers the stored grants of a session again after a restart.
	Restore(session string) (func(), error)
}

// grantDbMcp adds the Kira Studio tools to g; release is never nil.
func (b *TaskBoard) grantDbMcp(id dbmcp.SessionIdentity, g *agentmcp.Grant) (release func(), err error) {
	if b.deps.DbMcp == nil {
		return func() {}, nil
	}
	entry, release, err := b.deps.DbMcp.Grant(id)
	if err != nil {
		return nil, fmt.Errorf("Kira Studio tools could not start: %w", err)
	}
	g.Extra = append(slices.Clone(g.Extra), entry)
	return release, nil
}

// withDbMcpTool adds the session server's allow rule.
func withDbMcpTool(tools []string) []string {
	if slices.Contains(tools, dbmcp.SessionAllowTool) {
		return tools
	}
	return append(slices.Clone(tools), dbmcp.SessionAllowTool)
}

func joinRelease(a, b func()) func() {
	return func() { a(); b() }
}
