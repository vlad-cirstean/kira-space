package dbmcp

import (
	"context"
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/maskreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/tableref"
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
	return s.maskStateWith(ctx, summary, s.cfg.ColumnReview.For)
}

// maskStateWith is maskStateFor reading column review through review.
func (s *Server) maskStateWith(ctx context.Context, summary model.ConnectionSummary, review func(context.Context, model.ConnectionSummary) maskreview.Withheld) (maskset, *mcp.CallToolResult, error) {
	rules, err := s.cfg.MaskRules.MaskSetFor(summary.ID)
	if err != nil {
		return maskset{}, nil, err
	}
	w := review(ctx, summary)
	if w.Incomplete != "" {
		return maskset{Set: rules}, reviewRefusal(summary, w.Incomplete), nil
	}
	return maskset{Set: rules, withheld: w.Names, review: w}, nil, nil
}

// coverColumns checks the connection again when the table holds a column the cached check never
// saw: one added outside MCP would otherwise be read unreviewed until the cache expired. It refuses
// when no check sees every column.
func (s *Server) coverColumns(ctx context.Context, summary model.ConnectionSummary, meta model.ObjectMeta, path string, set maskset) (maskset, *mcp.CallToolResult, error) {
	if !set.review.On {
		return set, nil, nil
	}
	p, err := model.DecodePath(summary.ID, path)
	ref, ok := tableref.FromPath(summary.Kind, p.Segments)
	if err != nil || !ok {
		return set, reviewRefusal(summary, "the table path could not be read"), nil
	}
	names := make([]string, len(meta.Columns))
	for i, c := range meta.Columns {
		names[i] = c.Name
	}
	covers := func() bool { return set.review.Covers(summary.Kind, ref, names) }
	if covers() {
		return set, nil, nil
	}
	s.cfg.ColumnReview.MarkStale(summary.ID)
	set, refusal, merr := s.maskStateFor(ctx, summary)
	if refusal != nil || merr != nil || covers() {
		return set, refusal, merr
	}
	// The table may sit in a schema or database the cached listing does not hold yet.
	set, refusal, merr = s.maskStateWith(ctx, summary, s.cfg.ColumnReview.Recheck)
	if refusal != nil || merr != nil || covers() {
		return set, refusal, merr
	}
	return set, reviewRefusal(summary, "some columns of this table are not in its column listing"), nil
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
