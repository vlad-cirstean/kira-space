package dbmcpflow

import (
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Backend half of tests/ui/studio/e2e-kept-delete.spec.ts (contract e2e-kept-delete): the x on a kept row
// clears the variable a card waits on and ends the call; the x on a Will set row drops one value of a held
// result, and the agent is told it was not set.

const keptDeleteKey = "e2e-kept-delete"

func TestE2EKeptDelete(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)
	f.mcpSet(t, map[string]string{"read": "allow", "write": "prompt", "ddl": "deny", "review.read": "review"})
	opts := selectChainOpts(f)
	idle := func(t *testing.T) {
		t.Helper()
		testx.WaitUntil(t, 10*time.Second, func() bool { return f.queueLen(t) == 0 })
	}

	t.Run("the x on a kept row clears the variable a card waits on", func(t *testing.T) {
		f.keep(t, externalScope, "ids", "[1,2]")
		before := f.notesBodies(t)
		pending := callToolAsync(sess, "run_query", f.paramsArgs(e6WriteSQL, "write", "ids"))
		req := f.pending(t)
		id := f.keptID(t, externalScope, "ids")
		ro := append(slices.Clip(opts), flowharness.Replace(id, "kv_ids"))
		f.app.Contract(t, keptDeleteKey, "ApprovalsService.List#waiting", []approvals.Item{req.Item}, ro...)
		f.app.Contract(t, keptDeleteKey, "args:KeptVarsService.Clear#row", bridge.KeptClearArgs{IDs: []string{"kv_ids"}})
		f.e6Clear(t, id)
		res := wait(t, pending)
		if !res.IsError {
			t.Fatalf("result = %q, want a refusal", text(res))
		}
		e6WantGone(t, text(res), "ids", "was cleared by the user", "nothing ran.")
		idle(t)
		if got := f.notesBodies(t); !slices.Equal(got, before) {
			t.Fatalf("notes = %q, want %q", got, before)
		}
	})

	t.Run("the x on a Will set row drops that value", func(t *testing.T) {
		f.app.W.Kept.ClearAll()
		keep := map[string]string{"token": `"tok"`, "account_id": `"acct"`}
		pending := callToolAsync(sess, "run_query", f.querySelectArgs(selectStmt, "read", "1", keep))
		req := f.pending(t)
		if req.Stage != "response" {
			t.Fatalf("pending = %+v, want a held result", req)
		}
		both := f.pendingResponse(t, req.RequestID)
		if got := keepNames(both.Keep); !slices.Equal(got, []string{"account_id", "token"}) && !slices.Equal(got, []string{"token", "account_id"}) {
			t.Fatalf("Will set = %v, want token and account_id", got)
		}
		f.app.Contract(t, keptDeleteKey, "ApprovalsService.List#review", []approvals.Item{req.Item}, opts...)
		f.app.Contract(t, keptDeleteKey, "DbMcpService.PendingResponse#both", stableHeld(both), opts...)
		f.app.Contract(t, keptDeleteKey, "args:KeptVarsService.DropStaged#review", bridge.KeptDropStagedArgs{RequestID: "<request>", Name: "account_id"})
		if err := f.app.W.KeptVars.DropStaged(bridge.KeptDropStagedArgs{RequestID: req.RequestID, Name: "account_id"}); err != nil {
			t.Fatalf("DropStaged = %v, want ok", err)
		}
		dropped := f.pendingResponse(t, req.RequestID)
		if got := keepNames(dropped.Keep); !slices.Equal(got, []string{"token"}) {
			t.Fatalf("Will set after the drop = %v, want token", got)
		}
		f.app.Contract(t, keptDeleteKey, "DbMcpService.PendingResponse#dropped", stableHeld(dropped), opts...)
		f.answer(t, true, req.RequestID)
		res := wait(t, pending)
		if res.IsError || !strings.Contains(text(res), `"name":"token"`) || !strings.Contains(text(res), "the user chose not to set it") {
			t.Fatalf("result = %q, want token kept and account_id reported as not set by the user", text(res))
		}
		if _, ok := f.keptValue(t, "account_id"); ok {
			t.Fatal("account_id stored, want it dropped")
		}
		if _, ok := f.keptValue(t, "token"); !ok {
			t.Fatal("token not stored")
		}
	})
}
