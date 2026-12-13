package adeflow_test

import (
	"regexp"
	"strings"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/approvals"
)

// Studio audit trail. Contract ade-db-audit: tests/ui/ade-v2-db-audit.spec.ts reads it.

const dbAuditScenario = "ade-db-audit"

var dbAuditMask = flowharness.Mask("id", "sessionId", "startedAt", "durationMs", "raisedAt", "resolvedAt")

// bigLimit trips on a marker in the statement, a stand-in for the EXPLAIN threshold.
type bigLimit struct{}

func callTool(sess *mcp.ClientSession, tool string, args map[string]any) chan *mcp.CallToolResult {
	ch := make(chan *mcp.CallToolResult, 1)
	go func() {
		res, _ := sess.CallTool(ctx, &mcp.CallToolParams{Name: tool, Arguments: args})
		ch <- res
	}()
	return ch
}

func resultText(res *mcp.CallToolResult) string {
	var b strings.Builder
	for _, c := range res.Content {
		if tc, ok := c.(*mcp.TextContent); ok {
			b.WriteString(tc.Text)
		}
	}
	return b.String()
}

func await(t *testing.T, ch chan *mcp.CallToolResult) *mcp.CallToolResult {
	t.Helper()
	select {
	case res := <-ch:
		if res == nil {
			t.Fatal("tool call failed at the transport")
		}
		return res
	case <-time.After(waitFor):
		t.Fatal("tool call did not return")
		return nil
	}
}

func answerItem(t *testing.T, app *flowharness.App, it approvals.Item, approve bool) {
	t.Helper()
	res, err := app.W.ApprovalsSvc.Answer(approvals.AnswerArgs{IDs: []string{it.ID}, Approve: approve})
	if err != nil || len(res) != 1 || res[0].Error != "" {
		t.Fatalf("answer %s = %+v, %v", it.ID, res, err)
	}
}

var errCodeRe = regexp.MustCompile(`^(E_[A-Z_]+): `)
