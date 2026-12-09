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

// grantDbMcp adds the Kira Studio tools to g when the step asks; other Space sessions get the
// git-scope server. release is never nil.
func (b *TaskBoard) grantDbMcp(def stepDef, id dbmcp.SessionIdentity, g *agentmcp.Grant) (release func(), err error) {
	if !def.DbMcp && !g.Space {
		return func() {}, nil
	}
	if b.deps.DbMcp == nil {
		if !def.DbMcp {
			return func() {}, nil
		}
		return nil, fmt.Errorf("Kira Studio tools could not start: the database server is not available")
	}
	if !def.DbMcp {
		id.Scope = dbmcp.ScopeGit
	}
	id.StepID = def.ID
	entry, release, err := b.deps.DbMcp.Grant(id)
	if err != nil {
		return nil, fmt.Errorf("Kira Studio tools could not start: %w", err)
	}
	g.Extra = append(slices.Clone(g.Extra), entry)
	return release, nil
}

// withDbMcpTool adds the session server's allow rule for a db_mcp step or Space session.
func withDbMcpTool(def stepDef, space bool, tools []string) []string {
	if !(def.DbMcp || space) || slices.Contains(tools, dbmcp.SessionAllowTool) {
		return tools
	}
	return append(slices.Clone(tools), dbmcp.SessionAllowTool)
}

// withoutExternalDb denies the user-scope kira-studio server in a headless db_mcp step; the session
// server already carries the tools.
func withoutExternalDb(def stepDef, denied []string) []string {
	if !def.DbMcp || slices.Contains(denied, dbmcp.ExternalDenyTool) {
		return denied
	}
	return append(slices.Clone(denied), dbmcp.ExternalDenyTool)
}

func joinRelease(a, b func()) func() {
	return func() { a(); b() }
}

// tuiStepDef is the workflow step a TUI session opens for; zero if none.
func tuiStepDef(tc *taskCtx, stepID string) stepDef {
	if tc.wf == nil || stepID == "" {
		return stepDef{}
	}
	for _, d := range workflowSteps(*tc.wf) {
		if d.ID == stepID {
			return d
		}
	}
	return stepDef{}
}
