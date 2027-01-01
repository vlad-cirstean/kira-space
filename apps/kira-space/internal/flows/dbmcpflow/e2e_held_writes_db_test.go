package dbmcpflow

import (
	"context"
	"encoding/json"
	"fmt"
	"strings"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/keptvars"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Backend half of tests/ui/studio/e2e-held-writes-db.spec.ts (contract e2e-held-writes-db): kept
// values on run_query reach the store only when the held result is sent.

const (
	heldKey     = "e2e-held-writes-db"
	waitingText = "got no review within"
)

// dbKeepW is the keep every held call carries.
var dbKeepW = map[string]string{"w": "[1,2]"}

func TestE2EHeldWritesDB(t *testing.T) {
	f := newFixture(t, wireapp.WithApprovalTimeout(2*time.Second))
	sess := f.session(t)
	f.mcpSet(t, map[string]string{"review.read": "review"})
	opts := selectChainOpts(f)

	hold := func(t *testing.T) (pendingReq, chan callOutcome) {
		t.Helper()
		pending := callToolAsync(sess, "run_query", f.querySelectArgs(selectStmt, "read", "1", dbKeepW))
		req := f.pending(t)
		if req.Stage != "response" {
			t.Fatalf("pending = %+v, want a held result", req)
		}
		return req, pending
	}
	noW := func(t *testing.T) {
		t.Helper()
		if _, ok := f.keptValue(t, "w"); ok {
			t.Fatal("w stored, want nothing kept")
		}
	}
	reset := func(t *testing.T) {
		t.Helper()
		f.clearKept(t)
		testx.WaitUntil(t, 10*time.Second, func() bool { return f.queueLen(t) == 0 })
	}

	t.Run("send", func(t *testing.T) {
		req, pending := hold(t)
		held := f.pendingResponse(t, req.RequestID)
		if len(held.Keep) != 1 || held.Keep[0].Name != "w" || held.Keep[0].Preview != "[1,2]" {
			t.Fatalf("keep = %+v, want w with its preview", held.Keep)
		}
		noW(t)
		f.app.Contract(t, heldKey, "ApprovalsService.List#db", []approvals.Item{req.Item}, opts...)
		f.app.Contract(t, heldKey, "DbMcpService.PendingResponse#db", held, opts...)
		f.app.Contract(t, heldKey, "args:ApprovalsService.Answer#send", approvals.AnswerArgs{IDs: []string{req.Item.ID}, Approve: true})
		f.answer(t, true, req.RequestID)
		res := wait(t, pending)
		if res.IsError || !strings.Contains(text(res), `"tempSet":[{"name":"w","type":"array","items":2,`) {
			t.Fatalf("sent = %q, want the envelope and the kept summary", text(res))
		}
		e, ok := f.keptValue(t, "w")
		if !ok || string(e.Value) != "[1,2]" || e.Source.MCP != "db" || e.Source.Kind != keptvars.SourceScript {
			t.Fatalf("stored = %+v ok=%v, want w from the db keep", e, ok)
		}
		list, err := f.app.W.KeptVars.List()
		if err != nil {
			t.Fatal(err)
		}
		f.app.Contract(t, heldKey, "KeptVarsService.List#afterSend", list, flowtest.Mask("createdAt", "expiresAt"), flowtest.Replace(e.ID, "kv_w"))
		f.app.Contract(t, heldKey, "result#send", text(res), flowtest.Mask("expiresInSeconds"))
		reset(t)
	})

	t.Run("withhold", func(t *testing.T) {
		req, pending := hold(t)
		f.app.Contract(t, heldKey, "args:ApprovalsService.Answer#withhold", approvals.AnswerArgs{IDs: []string{req.Item.ID}, Approve: false})
		f.answer(t, false, req.RequestID)
		res := wait(t, pending)
		if !res.IsError || text(res) != withheldR {
			t.Fatalf("withheld = %q, want %q", text(res), withheldR)
		}
		noW(t)
	})

	t.Run("review timeout", func(t *testing.T) {
		_, pending := hold(t)
		res := wait(t, pending)
		if !res.IsError || !strings.Contains(text(res), waitingText) || !strings.Contains(text(res), "withheld") || strings.Contains(text(res), "one") {
			t.Fatalf("unreviewed = %q, want a timed-out withhold with no data", text(res))
		}
		noW(t)
		testx.WaitUntil(t, 10*time.Second, func() bool { return f.queueLen(t) == 0 })
	})

	t.Run("client closes the session during review", func(t *testing.T) {
		abandon, cancel := context.WithCancel(ctx)
		go func() {
			_, _ = sess.CallTool(abandon, &mcp.CallToolParams{Name: "run_query", Arguments: f.querySelectArgs(selectStmt, "read", "1", dbKeepW)})
		}()
		req := f.pending(t)
		if req.Stage != "response" {
			t.Fatalf("pending = %+v, want a held result", req)
		}
		cancel()
		testx.WaitUntil(t, 10*time.Second, func() bool { return f.queueLen(t) == 0 })
		noW(t)
	})

	t.Run("select fails after keep", func(t *testing.T) {
		f.mcpSet(t, map[string]string{"review.read": "send"})
		res := callTool(t, sess, "run_query", f.querySelectArgs(selectStmt, "read", `error("boom")`, dbKeepW))
		if !res.IsError || !strings.Contains(text(res), "boom") {
			t.Fatalf("failing select = %q, want its failure", text(res))
		}
		noW(t)
		f.mcpSet(t, map[string]string{"review.read": "review"})
	})

	t.Run("the name is a user entry", func(t *testing.T) {
		f.mcpSet(t, map[string]string{"review.read": "send"})
		user, err := f.put(t, testseam.KeepVariableArgs{
			Scope: externalScope, Name: "w", Value: json.RawMessage(`"typed"`), Secret: true,
			Source: keptvars.Source{Kind: keptvars.SourceUser, MCP: "exec", Tool: "exec", Request: "input w", Client: "claude-code"},
		})
		if err != nil {
			t.Fatal(err)
		}
		res := callTool(t, sess, "run_query", f.querySelectArgs(selectStmt, "read", "1", map[string]string{"w": `"other"`}))
		if res.IsError || !strings.Contains(text(res), `"tempNotSet":[{"name":"w","error":"`+keptNameTaken+`"}]`) || strings.Contains(text(res), `"tempSet":[`) {
			t.Fatalf("result = %q, want the output and tempNotSet naming the user entry", text(res))
		}
		if e, ok := f.keptValue(t, "w"); !ok || e.ID != user.ID || string(e.Value) != `"typed"` {
			t.Fatalf("w = %+v ok=%v, want the user entry untouched", e, ok)
		}
		f.app.Contract(t, heldKey, "result#userEntry", text(res))
		reset(t)
	})

	t.Run("the scope holds 64 entries", func(t *testing.T) {
		for i := range keptMaxPerScope {
			f.keep(t, externalScope, fmt.Sprintf("n%d", i), "1")
		}
		res := callTool(t, sess, "run_query", f.querySelectArgs(selectStmt, "read", "1", dbKeepW))
		capMsg, _ := json.Marshal(keptScopeFull)
		if res.IsError || !strings.Contains(text(res), `"tempNotSet":[{"name":"w","error":`+string(capMsg)+`}]`) {
			t.Fatalf("result = %q, want tempNotSet naming the scope cap", text(res))
		}
		if n := len(f.keptIn(t, externalScope)); n != keptMaxPerScope {
			t.Fatalf("%d entries, want 64 and nothing evicted", n)
		}
		noW(t)
		f.app.Contract(t, heldKey, "result#scopeFull", text(res))
		reset(t)
	})

	t.Run("a value over 64 KiB", func(t *testing.T) {
		res := callTool(t, sess, "run_query", f.querySelectArgs(selectStmt, "read", "1", map[string]string{"w": "[range(100000)]"}))
		if res.IsError || !strings.Contains(text(res), `"tempNotSet":[{"name":"w","error":"select output over 64 KiB`) {
			t.Fatalf("result = %q, want tempNotSet naming the output cap", text(res))
		}
		noW(t)
		f.app.Contract(t, heldKey, "result#tooLarge", text(res))
	})

	if n := f.queueLen(t); n != 0 {
		t.Fatalf("queue %d, want none", n)
	}
}
