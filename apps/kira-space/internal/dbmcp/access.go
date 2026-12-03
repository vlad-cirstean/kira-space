package dbmcp

import (
	"context"
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// resolveEnabled returns a connection only if McpEnabled (deny by default). A connection that exists but is
// not exposed reports the same "no such connection" text as an unknown id.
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

// connectForQuery connects connectionID on demand and leaves an already-connected one alone: Connect tears a live
// connection down and rebuilds it, which would churn the adapter, drop cached metadata and re-run the pre-connect script.
func (s *Server) connectForQuery(ctx context.Context, connectionID string) (model.ConnectionState, error) {
	if state := s.cfg.Conns.StateOf(connectionID); state.Status == "connected" {
		return state, nil
	}
	return s.cfg.Conns.ConnectContext(ctx, connectionID)
}

// connectStateError words a non-connected state as the connect-failure text: doConnect encodes a failed connect as a
// state with err == nil, so the caller reads its Status/Error instead of falling through to Execute and a generic error.
func connectStateError(state model.ConnectionState) string {
	if state.Error != nil && *state.Error != "" {
		return fmt.Sprintf("connect failed (%s): %s", state.Status, *state.Error)
	}
	return fmt.Sprintf("connect failed: %s", state.Status)
}
