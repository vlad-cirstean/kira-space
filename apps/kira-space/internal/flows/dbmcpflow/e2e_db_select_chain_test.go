package dbmcpflow

import (
	"encoding/json"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

// Backend half of tests/ui/studio/e2e-db-select-chain.spec.ts (contract e2e-db-select-chain):
// select and keep on run_query with review, class from the statement, exemption bound to filters.

const selectChainKey = "e2e-db-select-chain"

func selectChainOpts(f *fixture, extra ...wireapp.ContractOption) []wireapp.ContractOption {
	return append([]wireapp.ContractOption{flowtest.Mask("createdAt", "expiresAt", "cwd"), flowtest.Replace(f.dbPath, "/data/mcp.db")}, extra...)
}

func TestE2EDbSelectChain(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)
	f.mcpSet(t, map[string]string{"read": "allow", "write": "prompt", "ddl": "deny", "review.read": "review"})
	opts := selectChainOpts(f)

	t.Run("a filtered read is held, nothing is kept before Send", func(t *testing.T) {
		pending := callToolAsync(sess, "run_query", f.querySelectArgs(selectStmt, "read", `{count: .rowCount}`, keepIDs))
		req := f.pending(t)
		if req.Stage != "response" || req.Class != "read" {
			t.Fatalf("pending = %+v, want a held read result and no query card", req)
		}
		var item struct {
			Filtered bool `json:"filtered"`
			RawBytes int  `json:"rawBytes"`
		}
		if err := json.Unmarshal(req.Item.Payload, &item); err != nil || !item.Filtered || item.RawBytes == 0 {
			t.Fatalf("payload = %s (%v), want a filtered item with rawBytes", req.Item.Payload, err)
		}
		held := f.pendingResponse(t, req.RequestID)
		if got := decodeSelected(t, held.Text); string(got.Output) != `{"count":2}` || !strings.Contains(held.Raw, `"rows":[["1","one"],["2","two"]]`) {
			t.Fatalf("held text %s raw %s, want the count and the rows", held.Text, held.Raw)
		}
		if len(held.Keep) != 1 || held.Keep[0].Name != "ids" || held.Keep[0].Preview != "[1,2]" {
			t.Fatalf("keep = %+v, want the ids preview", held.Keep)
		}
		if _, ok := f.keptValue(t, "ids"); ok {
			t.Fatal("ids stored while the result was held")
		}
		f.app.Contract(t, selectChainKey, "ApprovalsService.List#review", []approvals.Item{req.Item}, opts...)
		f.app.Contract(t, selectChainKey, "DbMcpService.PendingResponse#review", held, opts...)
		f.app.Contract(t, selectChainKey, "args:ApprovalsService.Answer#review", approvals.AnswerArgs{IDs: []string{req.Item.ID}, Approve: true})
		f.answer(t, true, req.RequestID)
		res := wait(t, pending)
		if res.IsError || !strings.Contains(text(res), `"tempSet":[{"name":"ids","type":"array","items":2,`) {
			t.Fatalf("sent = %q, want the kept summary", text(res))
		}
		if e, ok := f.keptValue(t, "ids"); !ok || string(e.Value) != "[1,2]" {
			t.Fatalf("stored = %s ok=%v, want ids after Send", e.Value, ok)
		}
	})

	t.Run("a select that names a delete does not make the call a write", func(t *testing.T) {
		const sel = `"DELETE FROM notes" | length`
		pending := callToolAsync(sess, "run_query", f.querySelectArgs(selectStmt, "read", sel, map[string]string{"x": ".rowCount"}))
		req := f.pending(t)
		if req.Stage != "response" || req.Class != "read" {
			t.Fatalf("pending = %+v, want a read-class held result and no write card", req)
		}
		f.answer(t, true, req.RequestID)
		if res := wait(t, pending); res.IsError || !strings.Contains(text(res), `"output":17`) {
			t.Fatalf("result = %q, want the select ran as a read", text(res))
		}
		if got := f.notesBodies(t); len(got) != 2 {
			t.Fatalf("notes = %q, want both rows", got)
		}
	})

	t.Run("a write with a select asks as a write and a denial runs nothing", func(t *testing.T) {
		pending := callToolAsync(sess, "run_query", f.querySelectArgs("insert into notes (body) values ('three')", "write", ".rowCount", nil))
		req := f.pending(t)
		if req.Stage != "query" || req.Class != "write" || payloadAs[querySelectPayload](t, req.Item).Select != ".rowCount" {
			t.Fatalf("pending = %+v, want a write card carrying the select", req)
		}
		f.app.Contract(t, selectChainKey, "ApprovalsService.List#write", []approvals.Item{req.Item}, opts...)
		f.app.Contract(t, selectChainKey, "args:ApprovalsService.Answer#deny", approvals.AnswerArgs{IDs: []string{req.Item.ID}, Approve: false})
		f.answer(t, false, req.RequestID)
		res := wait(t, pending)
		if !res.IsError || !strings.Contains(text(res), "denied") {
			t.Fatalf("denied write = %q, want a denial", text(res))
		}
		if got := f.notesBodies(t); len(got) != 2 {
			t.Fatalf("notes = %q, want the insert not to have run", got)
		}
	})

	t.Run("ddl with a select is refused by the mode", func(t *testing.T) {
		res := callTool(t, sess, "run_query", f.querySelectArgs("create table scratch (id integer)", "ddl", ".rowCount", nil))
		if !res.IsError || !strings.Contains(text(res), "does not allow ddl") {
			t.Fatalf("ddl = %q, want the mode refusal", text(res))
		}
		if n := f.queueLen(t); n != 0 {
			t.Fatalf("queue %d, want none", n)
		}
	})

	t.Run("a mask rule leaves select alone and masks the held browse", func(t *testing.T) {
		f.maskColumn(t, "notes", "body")
		pending := callToolAsync(sess, "run_query", f.querySelectArgs(selectStmt, "read", ".rows", nil))
		req := f.pending(t)
		if held := f.pendingResponse(t, req.RequestID); !strings.Contains(held.Raw, `"one"`) || strings.Contains(held.Raw, "[redacted]") {
			t.Fatalf("held raw %s, want a custom query unmasked", held.Raw)
		}
		f.answer(t, true, req.RequestID)
		wait(t, pending)

		f.mcpSet(t, map[string]string{"review.masked": "review"})
		pending = browseAsync(sess, f.connID, map[string]any{"path": tablePath("main", "notes")})
		req = f.pending(t)
		held := f.pendingResponse(t, req.RequestID)
		if req.Stage != "response" || !strings.Contains(held.Text, "[redacted]") || strings.Contains(held.Text+held.Raw, `"one"`) {
			t.Fatalf("pending %+v held %s raw %s, want the masked render", req, held.Text, held.Raw)
		}
		f.answer(t, true, req.RequestID)
		res := wait(t, pending)
		if res.IsError || !strings.Contains(text(res), "[redacted]") || strings.Contains(text(res), `"one"`) || strings.Contains(text(res), `"two"`) {
			t.Fatalf("sent = %q, want redacted cells only", text(res))
		}
	})
}

// TestE2EDbSelectChainExemption: the exemption binds statement, select and kept params together.
func TestE2EDbSelectChainExemption(t *testing.T) {
	f, sess := newExemptionFixture(t)
	ids := f.keep(t, externalScope, "ids", "[1,2]")
	const stmt = "select body from notes where id in (select value from json_each(?)) /* big */"
	const selectA = `[.rows[][0]]`
	const selectB = `.rowCount`
	withExemption := func(sel, id string) map[string]any {
		args := f.querySelectArgs(stmt, "read", sel, nil, "ids")
		args["exemption"] = map[string]any{"id": id, "reason": "needs the full run"}
		return args
	}

	id := exemptionID(t, callTool(t, sess, "run_query", f.querySelectArgs(stmt, "read", selectA, nil, "ids")))
	if res := callTool(t, sess, "run_query", withExemption(selectB, id)); !res.IsError || !strings.Contains(text(res), "different call") {
		t.Fatalf("other select = %q, want a different-call refusal", text(res))
	}

	id = exemptionID(t, callTool(t, sess, "run_query", f.querySelectArgs(stmt, "read", selectA, nil, "ids")))
	pending := callToolAsync(sess, "run_query", withExemption(selectA, id))
	items := f.items(t, 1)
	pl := payloadAs[querySelectPayload](t, items[0])
	kp := payloadAs[keptPayload](t, items[0])
	if items[0].Kind != approvals.KindDbExemption || pl.Select != selectA || len(kp.Params) != 1 || kp.Params[0] != "ids" {
		t.Fatalf("item = %s %s, want a db.exemption with the select and params ids", items[0].Kind, items[0].Payload)
	}
	f.app.Contract(t, selectChainKey, "ApprovalsService.List#exemption", items, selectChainOpts(f, flowtest.Replace(ids.ID, "kv_ids"))...)
	f.app.Contract(t, selectChainKey, "args:ApprovalsService.Answer#exemption", approvals.AnswerArgs{IDs: []string{items[0].ID}, Approve: true})
	f.answerItems(t, true, items[0].ID)
	res := wait(t, pending)
	if res.IsError || !strings.Contains(text(res), `"output":["one","two"]`) {
		t.Fatalf("exempted call = %q, want the select output", text(res))
	}

	// The approved id is spent: the same triple needs a new refusal and id.
	if res := callTool(t, sess, "run_query", withExemption(selectA, id)); !res.IsError || !strings.Contains(text(res), "unknown, used or expired") {
		t.Fatalf("spent id = %q, want an unknown-or-used refusal", text(res))
	}
}
