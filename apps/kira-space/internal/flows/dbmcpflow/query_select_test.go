package dbmcpflow

import (
	"encoding/json"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const (
	selectStmt = "select id, body from notes order by id"
	// pickBodies is the select of the plain scenario: only the bodies reach the agent.
	pickBodies = `[.rows[][1]]`
	// bodiesOutput is the output the agent receives for pickBodies on the two seeded notes.
	bodiesOutput = `["one","two"]`
	keepIDsExpr  = `[.rows[][0] | tonumber]`
	chainStmt    = "select body from notes where id in (select value from json_each(?)) order by id"
)

// querySelectArgs is a run_query call with a select and a keep.
func (f *fixture) querySelectArgs(sqlText, mode, sel string, keep map[string]string, params ...string) map[string]any {
	args := withMode(f.connID, sqlText, mode)
	if sel != "" {
		args["select"] = sel
	}
	if len(keep) > 0 {
		args["keep"] = keep
	}
	if len(params) > 0 {
		args["params"] = params
	}
	return args
}

// keepIDs keeps the ids of selectStmt.
var keepIDs = map[string]string{"ids": keepIDsExpr}

type querySelectPayload struct {
	Statement string   `json:"statement"`
	Select    string   `json:"select"`
	Keeps     []string `json:"keeps"`
	Kept      []struct {
		ID, Name string
		Sites    []struct {
			Field, Part string
			From, To    int
		}
	} `json:"kept"`
}

func decodeSelectPayload(t *testing.T, it approvals.Item) querySelectPayload {
	t.Helper()
	var pl querySelectPayload
	if err := json.Unmarshal(it.Payload, &pl); err != nil {
		t.Fatal(err)
	}
	return pl
}

// selectedResult is the agent result of a run_query that ran select.
type selectedResult struct {
	Select struct {
		Mode string `json:"mode"`
	} `json:"select"`
	Output     json.RawMessage `json:"output"`
	RowCount   int             `json:"rowCount"`
	TempSet    []struct{ Name string }
	TempNotSet []struct{ Name, Error string }
}

func decodeSelected(t *testing.T, raw string) selectedResult {
	t.Helper()
	var r selectedResult
	if err := json.Unmarshal([]byte(raw), &r); err != nil || r.Output == nil {
		t.Fatalf("result = %s (%v), want a select result", raw, err)
	}
	return r
}

// TestDbMcpQuerySelect: the card shows the filter next to the statement; the agent gets the select output and
// the row count only, never the rows.
func TestDbMcpQuerySelect(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)
	f.mcpSet(t, map[string]string{"read": "prompt"})

	pending := callToolAsync(sess, "run_query", f.querySelectArgs(selectStmt, "read", pickBodies, nil))
	req := f.pending(t)
	pl := decodeSelectPayload(t, req.Item)
	if pl.Select != pickBodies || len(pl.Keeps) != 0 {
		t.Fatalf("payload = %+v, want the select and no keeps", pl)
	}
	f.app.Contract(t, "dbmcp-query-select", "ApprovalsService.List", []approvals.Item{req.Item},
		flowharness.Mask("createdAt", "expiresAt", "cwd"), flowharness.Replace(f.dbPath, "/data/mcp.db"))
	f.app.Contract(t, "dbmcp-query-select", "args:ApprovalsService.Answer", approvals.AnswerArgs{IDs: []string{req.Item.ID}, Approve: true})

	f.answer(t, true, req.RequestID)
	res := wait(t, pending)
	if res.IsError {
		t.Fatalf("result = %s", text(res))
	}
	if got := decodeSelected(t, text(res)); string(got.Output) != bodiesOutput || got.RowCount != 2 || got.Select.Mode != "json" {
		t.Fatalf("result = %s, want output %s and rowCount 2", text(res), bodiesOutput)
	}
	if strings.Contains(text(res), `"rows"`) || strings.Contains(text(res), `"columns"`) {
		t.Fatalf("result = %s, want no rows or columns", text(res))
	}
}

// TestDbMcpQuerySelectReview: a held filtered result has two views, the filters and the values keep will store;
// Send returns the result, Withhold returns no data and keeps nothing.
func TestDbMcpQuerySelectReview(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)
	f.mcpSet(t, map[string]string{"review.read": "review"})
	opts := []flowharness.ContractOption{flowharness.Mask("createdAt", "expiresAt", "cwd"), flowharness.Replace(f.dbPath, "/data/mcp.db")}
	const countSelect = `{count: .rowCount}`

	pending := callToolAsync(sess, "run_query", f.querySelectArgs(selectStmt, "read", countSelect, keepIDs))
	req := f.pending(t)
	var item struct {
		Filtered bool     `json:"filtered"`
		Select   string   `json:"select"`
		Keeps    []string `json:"keeps"`
		Bytes    int      `json:"bytes"`
		RawBytes int      `json:"rawBytes"`
	}
	if err := json.Unmarshal(req.Item.Payload, &item); err != nil {
		t.Fatal(err)
	}
	held := f.pendingResponse(t, req.RequestID)
	if !item.Filtered || item.Select != countSelect || len(item.Keeps) != 1 || item.Keeps[0] != "ids" ||
		item.Bytes != len(held.Text) || item.RawBytes != len(held.Raw) || item.RawBytes == 0 {
		t.Fatalf("payload = %+v, want a filtered item sized by both texts", item)
	}
	if got := decodeSelected(t, held.Text); string(got.Output) != `{"count":2}` || !strings.Contains(held.Raw, `"rows":[["1","one"],["2","two"]]`) || strings.Contains(held.Text, "one") {
		t.Fatalf("pending text %s raw %s, want the count and the rendered rows", held.Text, held.Raw)
	}
	if len(held.Keep) != 1 || held.Keep[0].Name != "ids" || held.Keep[0].Preview != "[1,2]" || held.Keep[0].Items != 2 {
		t.Fatalf("pending keep = %+v, want the ids preview", held.Keep)
	}
	listJSON, _ := json.Marshal(f.list(t))
	if strings.Contains(string(listJSON), `"one"`) {
		t.Error("the approvals list carries a cell value")
	}
	if _, ok := f.keptValue(t, "ids"); ok {
		t.Fatal("ids stored while the result was held")
	}
	f.app.Contract(t, "dbmcp-query-select-review", "ApprovalsService.List", []approvals.Item{req.Item}, opts...)
	f.app.Contract(t, "dbmcp-query-select-review", "DbMcpService.PendingResponse", held, opts...)
	f.app.Contract(t, "dbmcp-query-select-review", "args:ApprovalsService.Answer", approvals.AnswerArgs{IDs: []string{req.Item.ID}, Approve: true})

	f.answer(t, true, req.RequestID)
	res := wait(t, pending)
	if got := decodeSelected(t, text(res)); res.IsError || string(got.Output) != `{"count":2}` || len(got.TempSet) != 1 || got.TempSet[0].Name != "ids" {
		t.Fatalf("sent = %s, want the count and the kept summary", text(res))
	}
	if e, ok := f.keptValue(t, "ids"); !ok || string(e.Value) != "[1,2]" {
		t.Fatalf("stored = %s ok=%v, want ids after the send", e.Value, ok)
	}
	f.app.Contract(t, "dbmcp-query-select-review", "result", text(res), flowharness.Mask("expiresInSeconds", "inputBytes"))

	stored, _ := f.keptValue(t, "ids")
	if _, err := f.app.W.KeptVars.Clear(bridge.KeptClearArgs{IDs: []string{stored.ID}}); err != nil {
		t.Fatal(err)
	}
	pending = callToolAsync(sess, "run_query", f.querySelectArgs(selectStmt, "read", countSelect, keepIDs))
	f.answer(t, false, f.pending(t).RequestID)
	if out := wait(t, pending); !out.IsError || text(out) != withheldR {
		t.Fatalf("withheld = %q, want %q", text(out), withheldR)
	}
	if _, ok := f.keptValue(t, "ids"); ok {
		t.Fatal("a withheld result kept a value")
	}
}

// TestDbMcpQuerySelectReviewCaps: the held-result cap counts the select, the raw result and the text, so a
// result that fits unfiltered is withheld unseen once select adds its two.
func TestDbMcpQuerySelectReviewCaps(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)
	f.mcpSet(t, map[string]string{"review.read": "review"})

	pending := callToolAsync(sess, "run_query", withMode(f.connID, selectStmt, "read"))
	req := f.pending(t)
	plain := req.Bytes
	f.answer(t, true, req.RequestID)
	wait(t, pending)

	f.app.W.DbMcp.Approvals.SetHeldCaps(plain, plain)
	pending = callToolAsync(sess, "run_query", withMode(f.connID, selectStmt, "read"))
	req = f.pending(t)
	f.answer(t, true, req.RequestID)
	if out := wait(t, pending); out.IsError {
		t.Fatalf("unfiltered at the cap = %q, want it held and sent", text(out))
	}

	out := callTool(t, sess, "run_query", f.querySelectArgs(selectStmt, "read", pickBodies, nil))
	if !out.IsError || !strings.Contains(text(out), "review limit, so it was withheld unseen") || strings.Contains(text(out), "one") {
		t.Fatalf("filtered over the cap = %q, want a too-large withhold with no data", text(out))
	}
	if n := f.queueLen(t); n != 0 {
		t.Fatalf("queue %d, want none for an unseen withhold", n)
	}
}

// TestDbMcpQuerySelectKeep: keep stores ids from one query as a plain variable, the agent learns
// the name only, and the next query binds them as params.
func TestDbMcpQuerySelectKeep(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)

	res := callTool(t, sess, "run_query", f.querySelectArgs(selectStmt, "read", `{count: .rowCount}`, keepIDs))
	got := decodeSelected(t, text(res))
	if res.IsError || string(got.Output) != `{"count":2}` || len(got.TempSet) != 1 || got.TempSet[0].Name != "ids" || !strings.Contains(text(res), `"tempSet":[{"name":"ids","type":"array","items":2,"secret":false,"expiresInSeconds":`) {
		t.Fatalf("result = %s, want the count and the kept summary", text(res))
	}
	if strings.Contains(text(res), "[1,2]") || strings.Contains(text(res), "one") {
		t.Fatalf("result = %s, want no value or row", text(res))
	}
	e, ok := f.keptValue(t, "ids")
	if !ok || string(e.Value) != "[1,2]" || e.Secret || e.Source.MCP != "db" || e.Source.Tool != "run_query" || e.Source.Kind != keptvars.SourceScript ||
		e.Source.Request != "notes db: select id, body from notes order by id" {
		t.Fatalf("stored = %+v ok=%v, want plain ids from the db run_query keep", e, ok)
	}

	chain := callTool(t, sess, "run_query", f.paramsArgs(chainStmt, "read", "ids"))
	if chain.IsError || !strings.Contains(text(chain), "one") || !strings.Contains(text(chain), "two") {
		t.Fatalf("chained read = %q, want both rows", text(chain))
	}

	f.mcpSet(t, map[string]string{"read": "prompt"})
	args := f.querySelectArgs(chainStmt, "read", `.rowCount`, map[string]string{"n": `.rowCount`}, "ids")
	pending := callToolAsync(sess, "run_query", args)
	req := f.pending(t)
	pl := decodeSelectPayload(t, req.Item)
	if len(pl.Kept) != 1 || pl.Kept[0].ID != e.ID || pl.Select != `.rowCount` || len(pl.Keeps) != 1 || pl.Keeps[0] != "n" {
		t.Fatalf("payload = %+v, want ids bound, the select and n kept", pl)
	}
	f.app.Contract(t, "dbmcp-query-select-kept", "ApprovalsService.List", []approvals.Item{req.Item},
		flowharness.Mask("createdAt", "expiresAt", "cwd"), flowharness.Replace(e.ID, "kv_ids"), flowharness.Replace(f.dbPath, "/data/mcp.db"))
	f.answer(t, true, req.RequestID)
	if res := wait(t, pending); res.IsError || !strings.Contains(text(res), `"output":2`) || !strings.Contains(text(res), `"name":"n"`) {
		t.Fatalf("select = %q, want the count and n kept", text(res))
	}
	if n, ok := f.keptValue(t, "n"); !ok || string(n.Value) != "2" {
		t.Fatalf("n = %s ok=%v, want 2", n.Value, ok)
	}
}

// TestDbMcpQuerySelectKeepOnly: keep without select returns the rendered result plus the keep summary.
func TestDbMcpQuerySelectKeepOnly(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)

	res := callTool(t, sess, "run_query", f.querySelectArgs(selectStmt, "read", "", map[string]string{"ids": keepIDsExpr, "bad": ".nothing"}))
	if res.IsError || !strings.Contains(text(res), `"rows":[["1","one"],["2","two"]]`) ||
		!strings.Contains(text(res), `"tempSet":[{"name":"ids"`) || !strings.Contains(text(res), `"tempNotSet":[{"name":"bad"`) {
		t.Fatalf("keep only = %s, want the rows, ids kept and bad refused", text(res))
	}
	if _, ok := f.keptValue(t, "bad"); ok {
		t.Fatal("a null filter kept a value")
	}
}

// TestDbMcpQuerySelectKeepOnlyReview: a held keep-only result carries the rendered rows as raw, so the review's
// raw view is not empty.
func TestDbMcpQuerySelectKeepOnlyReview(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)
	f.mcpSet(t, map[string]string{"review.read": "review"})

	pending := callToolAsync(sess, "run_query", f.querySelectArgs(selectStmt, "read", "", keepIDs))
	req := f.pending(t)
	var item struct {
		Filtered bool `json:"filtered"`
		RawBytes int  `json:"rawBytes"`
	}
	if err := json.Unmarshal(req.Item.Payload, &item); err != nil {
		t.Fatal(err)
	}
	held := f.pendingResponse(t, req.RequestID)
	if !item.Filtered || item.RawBytes == 0 || !strings.Contains(held.Raw, `"rows":[["1","one"],["2","two"]]`) {
		t.Fatalf("payload = %+v raw = %s, want the rendered rows in the raw view", item, held.Raw)
	}
	f.answer(t, false, req.RequestID)
	wait(t, pending)
}

// TestDbMcpQuerySelectMasked: select reads the masked rows, never the stored values, and the held raw view is
// that same masked render.
func TestDbMcpQuerySelectMasked(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)
	f.maskColumn(t, "body")

	res := callTool(t, sess, "run_query", f.querySelectArgs(selectStmt, "read", ".rows", nil))
	if res.IsError || !strings.Contains(text(res), "[redacted]") || strings.Contains(text(res), "one") || strings.Contains(text(res), "two") {
		t.Fatalf("masked select = %q, want redacted cells only", text(res))
	}

	f.mcpSet(t, map[string]string{"review.read": "review"})
	pending := callToolAsync(sess, "run_query", f.querySelectArgs(selectStmt, "read", ".rowCount", nil))
	req := f.pending(t)
	held := f.pendingResponse(t, req.RequestID)
	if !strings.Contains(held.Raw, "[redacted]") || strings.Contains(held.Raw, "one") || strings.Contains(held.Text, "one") {
		t.Fatalf("held raw %s text %s, want the masked render", held.Raw, held.Text)
	}
	f.answer(t, true, req.RequestID)
	wait(t, pending)
}

// TestDbMcpQuerySelectErrors: refusals before the connection is touched, and failures after the statement ran.
func TestDbMcpQuerySelectErrors(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)
	f.mcpSet(t, map[string]string{"write": "allow"})
	if _, err := f.app.W.Kept.Put(keptvars.Put{Scope: externalScope, Name: "token", Value: json.RawMessage(`"s3cret"`), Secret: true, Source: keptvars.Source{Kind: keptvars.SourceUser, MCP: "exec", Tool: "exec", Request: "input token", Client: "claude-code"}}); err != nil {
		t.Fatal(err)
	}
	explain := f.querySelectArgs(selectStmt, "read", ".rowCount", nil)
	explain["explain"] = true
	for name, c := range map[string]struct {
		args map[string]any
		want string
	}{
		"syntax":        {f.querySelectArgs(selectStmt, "read", ".rows |", nil), "select is not valid jq"},
		"keep syntax":   {f.querySelectArgs(selectStmt, "read", "", map[string]string{"x": ".rows |"}), "keep x"},
		"keep name":     {f.querySelectArgs(selectStmt, "read", "", map[string]string{"1bad": ".rowCount"}), `keep name "1bad"`},
		"explain":       {explain, "do not apply to explain"},
		"write as read": {f.querySelectArgs("insert into notes (body) values ('x')", "read", ".rowCount", nil), "mode"},
	} {
		res := callTool(t, sess, "run_query", c.args)
		if !res.IsError || !strings.Contains(text(res), c.want) {
			t.Errorf("%s = %q, want an error containing %q", name, text(res), c.want)
		}
		if strings.Contains(text(res), "s3cret") {
			t.Errorf("%s leaked a secret: %q", name, text(res))
		}
	}
	if f.queueLen(t) != 0 {
		t.Fatalf("queue %d, want none", f.queueLen(t))
	}
	if got := f.notesBodies(t); len(got) != 2 {
		t.Fatalf("notes = %q, want the seeded rows", got)
	}

	read := callTool(t, sess, "run_query", f.querySelectArgs(selectStmt, "read", `error("boom")`, map[string]string{"x": ".rowCount"}))
	if !read.IsError || !strings.Contains(text(read), "select failed") || !strings.Contains(text(read), "boom") || !strings.Contains(text(read), "its result is not returned") || strings.Contains(text(read), "Its changes stay") {
		t.Fatalf("read failure = %q, want a select error with no changes-stay note", text(read))
	}
	if _, ok := f.keptValue(t, "x"); ok {
		t.Fatal("a failed select kept a value")
	}

	write := callTool(t, sess, "run_query", f.querySelectArgs("insert into notes (body) values ('three')", "write", `error("boom")`, nil))
	if !write.IsError || !strings.Contains(text(write), "Its changes stay. Do not rerun it.") {
		t.Fatalf("write failure = %q, want the changes-stay note", text(write))
	}
	if got := f.notesBodies(t); len(got) != 3 {
		t.Fatalf("notes = %q, want the insert to have run", got)
	}

	bad := callTool(t, sess, "run_query", f.querySelectArgs("select * from missing_table", "read", ".rowCount", map[string]string{"x": ".rowCount"}))
	if !bad.IsError || strings.Contains(text(bad), "tempSet") {
		t.Fatalf("failed query = %q, want its error and no keep", text(bad))
	}
	if _, ok := f.keptValue(t, "x"); ok {
		t.Fatal("a failed query kept a value")
	}

	clash := callTool(t, sess, "run_query", f.querySelectArgs(selectStmt, "read", "", map[string]string{"token": ".rowCount"}))
	if clash.IsError || !strings.Contains(text(clash), `"tempNotSet":[{"name":"token"`) || strings.Contains(text(clash), "s3cret") {
		t.Fatalf("clash = %q, want token refused and the secret untouched", text(clash))
	}

	f.mcpSet(t, map[string]string{"write": "deny"})
	denied := callTool(t, sess, "run_query", f.querySelectArgs("insert into notes (body) values ('four')", "write", ".rowCount", nil))
	if !denied.IsError || !strings.Contains(text(denied), "does not allow write") {
		t.Fatalf("denied write = %q, want the mode refusal whatever the select", text(denied))
	}
	if got := f.notesBodies(t); len(got) != 3 {
		t.Fatalf("notes = %q, want no further insert", got)
	}
}

// TestDbMcpQuerySelectGoneWhileWaiting: clearing a kept value the call binds while the card waits withdraws
// it and nothing runs.
func TestDbMcpQuerySelectGoneWhileWaiting(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)
	f.mcpSet(t, map[string]string{"read": "prompt"})
	meta := f.keep(t, externalScope, "ids", "[1,2]")

	pending := callToolAsync(sess, "run_query", f.querySelectArgs(chainStmt, "read", ".rowCount", nil, "ids"))
	f.items(t, 1)
	if _, err := f.app.W.KeptVars.Clear(bridge.KeptClearArgs{IDs: []string{meta.ID}}); err != nil {
		t.Fatal(err)
	}
	out := wait(t, pending)
	if !out.IsError || !strings.Contains(text(out), "cleared by the user") || !strings.Contains(text(out), "nothing ran") {
		t.Fatalf("cleared = %q, want a cleared-while-waiting refusal", text(out))
	}
	testx.WaitUntil(t, 10*time.Second, func() bool { return f.queueLen(t) == 0 })
}

// TestDbMcpQuerySelectExemption: an exemption is bound to its select and keep; another filter is a different call.
func TestDbMcpQuerySelectExemption(t *testing.T) {
	f, sess := newExemptionFixture(t)
	const stmt = "select body from notes where id = 1 /* big */"
	const firstCol = `[.rows[][0]]`

	id := exemptionID(t, callTool(t, sess, "run_query", f.querySelectArgs(stmt, "read", firstCol, nil)))
	other := f.querySelectArgs(stmt, "read", ".rowCount", nil)
	other["exemption"] = map[string]any{"id": id, "reason": "needs the full run"}
	if res := callTool(t, sess, "run_query", other); !res.IsError || !strings.Contains(text(res), "different call") {
		t.Fatalf("other select = %q, want a different-call refusal", text(res))
	}

	id = exemptionID(t, callTool(t, sess, "run_query", f.querySelectArgs(stmt, "read", firstCol, nil)))
	withKeep := f.querySelectArgs(stmt, "read", firstCol, map[string]string{"n": ".rowCount"})
	withKeep["exemption"] = map[string]any{"id": id, "reason": "needs the full run"}
	if res := callTool(t, sess, "run_query", withKeep); !res.IsError || !strings.Contains(text(res), "different call") {
		t.Fatalf("added keep = %q, want a different-call refusal", text(res))
	}

	id = exemptionID(t, callTool(t, sess, "run_query", f.querySelectArgs(stmt, "read", firstCol, nil)))
	same := f.querySelectArgs(stmt, "read", firstCol, nil)
	same["exemption"] = map[string]any{"id": id, "reason": "needs the full run"}
	pending := callToolAsync(sess, "run_query", same)
	items := f.items(t, 1)
	if pl := decodeSelectPayload(t, items[0]); items[0].Kind != approvals.KindDbExemption || pl.Select != firstCol {
		t.Fatalf("item = %s %+v, want a db.exemption carrying the select", items[0].Kind, pl)
	}
	f.answerItems(t, true, items[0].ID)
	if res := wait(t, pending); res.IsError || !strings.Contains(text(res), `"output":["one"]`) {
		t.Fatalf("exempted call = %q, want the select output", text(res))
	}
}

// TestDbMcpQuerySelectSchema: run_query lists select and keep, no script, and the instructions name tonumber.
func TestDbMcpQuerySelectSchema(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)
	list, err := sess.ListTools(ctx, nil)
	if err != nil {
		t.Fatal(err)
	}
	for _, tool := range list.Tools {
		if tool.Name != "run_query" {
			continue
		}
		b, _ := json.Marshal(tool.InputSchema)
		if !strings.Contains(string(b), `"select"`) || !strings.Contains(string(b), `"keep"`) || strings.Contains(string(b), `"script"`) {
			t.Fatalf("run_query schema = %s, want select and keep and no script", b)
		}
		if !strings.Contains(f.session(t).InitializeResult().Instructions, "tonumber") {
			t.Fatal("instructions do not mention tonumber")
		}
		return
	}
	t.Fatal("run_query not listed")
}
