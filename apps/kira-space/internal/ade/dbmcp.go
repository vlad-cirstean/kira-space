package ade

import (
	"context"
	"fmt"
	"log/slog"
	"slices"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// dbMcpAllowTool allows every tool of the session server (server-level allow rule).
const dbMcpAllowTool = "mcp__" + door.SessionServerName

// grantDbMcp adds the Kira Studio tools to g; release is never nil.
func (b *TaskBoard) grantDbMcp(ctx context.Context, id door.SessionGrant, g *agentmcp.Grant) (release func(), err error) {
	if b.deps.DbMcp == nil {
		return func() {}, nil
	}
	entry, err := b.deps.DbMcp.Grant(ctx, id)
	if err != nil {
		// Not %w: the caller's ipcerr.Wrap would take the structured cause and drop these words.
		return nil, fmt.Errorf("Kira Studio tools could not start: %s", ipcerr.Message(err))
	}
	headers := make(map[string]string, len(entry.Headers))
	for k, v := range entry.Headers {
		headers[k] = string(v)
	}
	g.Extra = append(slices.Clone(g.Extra), harness.MCPServer{
		Name: entry.Name, URL: entry.URL, Headers: headers,
		Timeout: time.Duration(entry.TimeoutMs) * time.Millisecond,
	})
	return b.releaseDbMcp(entry.GrantID), nil
}

// releaseDbMcp releases a grant of the session server; an empty id does nothing.
func (b *TaskBoard) releaseDbMcp(grantID string) func() {
	return func() {
		if grantID == "" {
			return
		}
		if _, err := b.deps.DbMcp.Release(context.Background(), door.GrantRef{GrantID: grantID}); err != nil {
			slog.Warn("ade: release agent grant", "scope", "ade", "err", err)
		}
	}
}

// withDbMcpTool adds the session server's allow rule.
func withDbMcpTool(tools []string) []string {
	if slices.Contains(tools, dbMcpAllowTool) {
		return tools
	}
	return append(slices.Clone(tools), dbMcpAllowTool)
}

func joinRelease(a, b func()) func() {
	return func() { a(); b() }
}
