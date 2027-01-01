package dbmcpflow

import (
	"encoding/json"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Backend half of tests/ui/studio/e2e-settings-db.spec.ts (contract e2e-settings-db): a review
// setting changed between card and send takes effect for the waiting call.

const settingsKey = "e2e-settings-db"

// recordCard stores the waiting item and the answer that approves it under key.
func (f *fixture) recordCard(t *testing.T, scenario, key string, req pendingReq, approve bool) {
	t.Helper()
	opts := []wireapp.ContractOption{flowtest.Mask("createdAt", "expiresAt", "cwd"), flowtest.Replace(f.dbPath, "/data/mcp.db")}
	f.app.Contract(t, scenario, "ApprovalsService.List#"+key, []approvals.Item{req.Item}, opts...)
	f.app.Contract(t, scenario, "args:ApprovalsService.Answer#"+key, approvals.AnswerArgs{IDs: []string{req.Item.ID}, Approve: approve})
}

func reviewOnOf(t *testing.T, it approvals.Item) bool {
	t.Helper()
	var pl struct {
		ReviewOffered bool `json:"reviewOffered"`
		ReviewResult  bool `json:"reviewResult"`
	}
	if err := json.Unmarshal(it.Payload, &pl); err != nil || !pl.ReviewOffered {
		t.Fatalf("payload %s (%v), want a card that offers review", it.Payload, err)
	}
	return pl.ReviewResult
}

func TestE2ESettingsDB(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)

	t.Run("review turned on while the read card waits", func(t *testing.T) {
		f.mcpSet(t, map[string]string{"read": "prompt", "review.read": "send"})
		pending := callToolAsync(sess, "run_query", withMode(f.connID, selectStmt, "read"))
		req := f.pending(t)
		if reviewOnOf(t, req.Item) {
			t.Fatal("card shows review on, want off at card time")
		}
		f.recordCard(t, settingsKey, "step6", req, true)
		f.mcpSet(t, map[string]string{"review.read": "review"})
		f.answer(t, true, req.RequestID)
		testx.WaitUntil(t, 10*time.Second, func() bool { return f.stageNow(t) == "response" })
		held := f.pending(t)
		if held.Stage != "response" {
			t.Fatalf("pending = %+v, want the held result", held)
		}
		f.recordCard(t, settingsKey, "step6-held", held, true)
		f.answer(t, true, held.RequestID)
		if res := wait(t, pending); res.IsError || !strings.Contains(text(res), `"kind":"tabular"`) {
			t.Fatalf("sent = %q, want the rows", text(res))
		}
		f.mcpSet(t, map[string]string{"read": "allow", "review.read": "send"})
	})

	if n := f.queueLen(t); n != 0 {
		t.Fatalf("queue %d, want none", n)
	}
}
