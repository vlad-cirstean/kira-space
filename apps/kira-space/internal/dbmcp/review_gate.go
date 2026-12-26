package dbmcp

import (
	"context"
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// reviewRefusal is the refusal when column review cannot vouch for the connection's columns.
func reviewRefusal(summary model.ConnectionSummary, reason string) *mcp.CallToolResult {
	res, _, _ := errResult(fmt.Sprintf(
		"connection %q has column review on, and Kira could not check its columns (%s). Ask the user to narrow the table allow list or turn column review off.",
		summary.Name, reason))
	return res
}

// maskStateFor is a call's masking: rules plus unreviewed withheld columns; non-nil result refuses,
// err is an internal fault.
func (s *Server) maskStateFor(ctx context.Context, summary model.ConnectionSummary) (maskset, *mcp.CallToolResult, error) {
	rules, err := s.cfg.MaskRules.MaskSetFor(summary.ID)
	if err != nil {
		return maskset{}, nil, err
	}
	w := s.cfg.ColumnReview.For(ctx, summary)
	if w.Incomplete != "" {
		return maskset{Set: rules}, reviewRefusal(summary, w.Incomplete), nil
	}
	return maskset{Set: rules, withheld: w.Names}, nil, nil
}

// maskedConnection reports whether driver errors stay value-free (rules or withheld columns); a
// read failure counts as masked.
func (s *Server) maskedConnection(connectionID string) bool {
	set, err := s.cfg.MaskRules.MaskSetFor(connectionID)
	if err != nil || !set.Empty() {
		return true
	}
	w, ok := s.cfg.ColumnReview.Cached(connectionID)
	return ok && len(w.Names) > 0
}
