package dbmcp

import (
	"context"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// A table list makes the connection browse only: every statement path refuses before connecting.
func TestStatementToolsRefuseRestrictedConnection(t *testing.T) {
	summary := model.ConnectionSummary{
		ID: "c1", Name: "conn", Kind: "postgres", McpEnabled: true,
		McpReadMode: "allow", McpWriteMode: "allow", McpDdlMode: "allow",
		McpTables: []string{"shop.public.orders"},
	}
	s := &Server{cfg: Config{Conns: &fakeConnsList{summaries: []model.ConnectionSummary{summary}}, MaskRules: fakeMaskRulesNone{}}}
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "shop"}})
	for _, mode := range []string{modeRead, modeWrite, modeDDL} {
		rv, res, _, err, done := s.resolveVerdict(context.Background(), runQueryArgs{ConnectionID: "c1", SQL: "SELECT 1", Path: path, Mode: mode})
		if !done || err != nil || res == nil || !strings.Contains(resultText(res), restrictedReason) {
			t.Fatalf("run_query %s: done=%v rv=%+v res=%+v err=%v; want a restricted refusal", mode, done, rv, res, err)
		}
	}
	res, _, err := s.explainQuery(context.Background(), nil, explainQueryArgs{ConnectionID: "c1", SQL: "SELECT 1", Path: path})
	if err != nil || res == nil || !res.IsError || !strings.Contains(resultText(res), restrictedReason) {
		t.Fatalf("explain = %+v (%v), want a restricted refusal", res, err)
	}
}
