package dbmcp

import (
	"context"
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// resolveEnabled returns a connection only if McpEnabled (deny by default); an unexposed one
// reports the unknown-id text.
func (s *Server) resolveEnabled(connectionID string) (model.ConnectionSummary, error) {
	conns, err := s.cfg.Conns.List()
	if err != nil {
		return model.ConnectionSummary{}, err
	}
	for _, c := range conns {
		if c.ID != connectionID {
			continue
		}
		if !c.McpEnabled {
			break
		}
		return c, nil
	}
	return model.ConnectionSummary{}, fmt.Errorf("no connection %q exposed to MCP", connectionID)
}

// connectForQuery connects on demand and leaves a connected one alone: Connect rebuilds a live
// connection, churning the adapter and dropping caches.
func (s *Server) connectForQuery(ctx context.Context, connectionID string) (model.ConnectionState, error) {
	if state := s.cfg.Conns.StateOf(connectionID); state.Status == "connected" {
		return state, nil
	}
	return s.cfg.Conns.ConnectContext(ctx, connectionID)
}

// connectStateError words a non-connected state as the connect failure: doConnect encodes failure
// as state with err == nil.
func connectStateError(state model.ConnectionState) string {
	if state.Error != nil && *state.Error != "" {
		return fmt.Sprintf("connect failed (%s): %s", state.Status, *state.Error)
	}
	return fmt.Sprintf("connect failed: %s", state.Status)
}
