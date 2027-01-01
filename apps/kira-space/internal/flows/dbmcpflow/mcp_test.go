package dbmcpflow

import (
	"context"
	"database/sql"
	"net"
	"net/http"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"
	_ "modernc.org/sqlite"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wirestream"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/harness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/oplog"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/testx"
)

var ctx = context.Background()

var urlRe = regexp.MustCompile(`"url":"([^"]+)"`)

type bearer struct{ token string }

func (b bearer) RoundTrip(r *http.Request) (*http.Response, error) {
	r = r.Clone(r.Context())
	r.Header.Set("Authorization", "Bearer "+b.token)
	r.Header.Set("User-Agent", "claude-code/2.1.318 (cli)")
	return http.DefaultTransport.RoundTrip(r)
}

// fixture is an app with the MCP server and one exposed SQLite connection.
type fixture struct {
	app    *wireapp.App
	url    string
	connID string
	dbPath string
	// base is the API tests' server URL.
	base string
	// logged is set by captureLog; leakHits then reads the app's log file.
	logged bool
	// data is the engine stream of the user's own queries, opened at first use.
	dataOnce sync.Once
	data     *wirestream.DataStream
}

func newFixture(t *testing.T, opts ...wireapp.Opt) *fixture {
	t.Helper()
	app := wireapp.New(t, opts...)
	dbPath := filepath.Join(t.TempDir(), "mcp.db")
	db, err := sql.Open("sqlite", dbPath)
	if err != nil {
		t.Fatal(err)
	}
	for _, stmt := range []string{
		"create table notes (id integer primary key, body text)",
		"insert into notes (body) values ('one'), ('two')",
	} {
		if _, err := db.Exec(stmt); err != nil {
			t.Fatal(err)
		}
	}
	db.Close()
	conn, err := app.W.Connections.Create(connections.Input{ConnectionFields: model.ConnectionFields{
		Name: "notes db", Kind: "sqlite", Color: "teal", Mode: "fields", Database: new(dbPath), Options: map[string]any{},
		McpEnabled: true, McpDescription: "scratch notes", McpReadMode: "allow", McpWriteMode: "prompt", McpDdlMode: "deny",
	}})
	if err != nil {
		t.Fatal(err)
	}
	st, err := app.W.DbMcp.SetEnabled(bridge.DbMcpSetEnabledArgs{Enabled: true})
	if err != nil || !st.Running {
		t.Fatalf("SetEnabled = %+v (%v), want running", st, err)
	}
	if got := app.W.DbMcp.Status(); !got.Running || got.Command != st.Command {
		t.Fatalf("Status = %+v, want running with SetEnabled's command", got)
	}
	m := urlRe.FindStringSubmatch(st.Command)
	if m == nil {
		t.Fatalf("Status.Command has no server url: %q", st.Command)
	}
	return &fixture{app: app, url: m[1], connID: conn.ID, dbPath: dbPath}
}

func (f *fixture) token(t *testing.T) string { t.Helper(); return helperToken(t, f.app) }

func (f *fixture) connect(t *testing.T, token string) (*mcp.ClientSession, error) {
	t.Helper()
	client := mcp.NewClient(&mcp.Implementation{Name: "flow-client", Version: "1"}, nil)
	return client.Connect(ctx, &mcp.StreamableClientTransport{
		Endpoint: f.url, HTTPClient: &http.Client{Transport: bearer{token}, Timeout: clientTimeout},
	}, nil)
}

func text(res *mcp.CallToolResult) string {
	var b strings.Builder
	for _, c := range res.Content {
		if tc, ok := c.(*mcp.TextContent); ok {
			b.WriteString(tc.Text)
		}
	}
	return b.String()
}

func modeOf(sqlText string) string {
	switch first, _, _ := strings.Cut(strings.ToLower(strings.TrimSpace(sqlText)), " "); first {
	case "select", "with":
		return "read"
	case "insert", "update", "delete":
		return "write"
	}
	return "ddl"
}

func runQuery(t *testing.T, sess *mcp.ClientSession, connID, sqlText string) *mcp.CallToolResult {
	t.Helper()
	res, err := sess.CallTool(ctx, &mcp.CallToolParams{Name: "run_query", Arguments: map[string]any{"connectionId": connID, "sql": sqlText, "path": "", "mode": modeOf(sqlText)}})
	if err != nil {
		t.Fatalf("run_query %q: %v", sqlText, err)
	}
	return res
}

func (f *fixture) noteCount(t *testing.T) int {
	t.Helper()
	db, err := sql.Open("sqlite", f.dbPath)
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	var n int
	if err := db.QueryRow("select count(*) from notes").Scan(&n); err != nil {
		t.Fatal(err)
	}
	return n
}

func TestDbMcpApprovalFlow(t *testing.T) {
	f := newFixture(t)
	sess, err := f.connect(t, f.token(t))
	if err != nil {
		t.Fatalf("connect with the helper token: %v", err)
	}
	defer sess.Close()

	list, err := sess.CallTool(ctx, &mcp.CallToolParams{Name: "list", Arguments: map[string]any{"what": []string{"connections"}}})
	if err != nil || list.IsError || !strings.Contains(text(list), f.connID) || !strings.Contains(text(list), "scratch notes") {
		t.Fatalf("list = %q (%v), want the exposed connection with its description", text(list), err)
	}
	if read := runQuery(t, sess, f.connID, "select body from notes order by id"); read.IsError || !strings.Contains(text(read), "two") {
		t.Fatalf("read run_query = %q, want rows without approval", text(read))
	}
	noPath, err := sess.CallTool(ctx, &mcp.CallToolParams{Name: "run_query", Arguments: map[string]any{"connectionId": f.connID, "sql": "select 1"}})
	if err != nil || !noPath.IsError || !strings.Contains(text(noPath), "missing properties") || !strings.Contains(text(noPath), `"path"`) {
		t.Fatalf("run_query without path = %q (%v), want a schema rejection naming path", text(noPath), err)
	}
	if n := f.queueLen(t); n != 0 {
		t.Fatalf("a read queued %d approvals", n)
	}

	const write = "insert into notes (body) values ('three')"
	type outcome struct {
		res *mcp.CallToolResult
		err error
	}
	call := func() chan outcome {
		ch := make(chan outcome, 1)
		go func() {
			res, err := sess.CallTool(ctx, &mcp.CallToolParams{Name: "run_query", Arguments: map[string]any{"connectionId": f.connID, "sql": write, "path": "", "mode": "write"}})
			ch <- outcome{res, err}
		}()
		return ch
	}

	denied := call()
	req := f.pending(t)
	// Contract dbmcp: tests/ui/dbmcp-approval.spec.ts renders this request in the approval dialog.
	f.app.Contract(t, "dbmcp", "ApprovalsService.List", []approvals.Item{req.Item}, flowtest.Mask("createdAt", "expiresAt"), flowtest.Replace(f.dbPath, "/data/mcp.db"))
	f.app.Contract(t, "dbmcp", "args:ApprovalsService.Answer", approvals.AnswerArgs{IDs: []string{req.Item.ID}, Approve: true})
	if req.Statement != write || req.ConnectionID != f.connID || req.Class == "" {
		t.Fatalf("pending approval = %+v, want the write statement on the connection", req)
	}
	if tg := req.Item.Target; tg.Color != "teal" || tg.ReadOnly || tg.Location != f.dbPath || tg.Name != "notes db" || tg.Kind != "sqlite" {
		t.Fatalf("approval target = %+v, want teal, writable, the fixture file", tg)
	}
	if req.Item.Origin.Client != "Claude Code 2.1.318" {
		t.Fatalf("origin = %+v, want the client from the User-Agent", req.Item.Origin)
	}
	f.answerItems(t, false, req.Item.ID)
	out := <-denied
	if out.err != nil || out.res == nil || !out.res.IsError {
		t.Fatalf("denied write = %+v, want a tool error", out)
	}
	if n := f.noteCount(t); n != 2 {
		t.Fatalf("denied write changed the table: %d rows", n)
	}

	approved := call()
	req = f.pending(t)
	f.answerItems(t, true, req.Item.ID)
	out = <-approved
	if out.err != nil || out.res == nil || out.res.IsError {
		t.Fatalf("approved write = %+v (%s), want success", out, text(out.res))
	}
	if n := f.noteCount(t); n != 3 {
		t.Fatalf("approved write left %d rows, want 3", n)
	}
	if n := f.queueLen(t); n != 0 {
		t.Fatalf("%d approvals left behind", n)
	}

	if ddl := runQuery(t, sess, f.connID, "drop table notes"); !ddl.IsError {
		t.Fatalf("DDL on a deny connection = %q, want a tool error", text(ddl))
	}

	old := f.token(t)
	st := f.app.W.DbMcp.Regenerate()
	if !st.Running {
		t.Fatalf("Regenerate = %+v, want still running", st)
	}
	if fresh := f.token(t); fresh == old {
		t.Fatal("Regenerate kept the token")
	}
	if s, err := f.connect(t, old); err == nil {
		s.Close()
		t.Fatal("old token still connects after Regenerate")
	}
	s2, err := f.connect(t, f.token(t))
	if err != nil {
		t.Fatalf("new token rejected: %v", err)
	}
	s2.Close()

	if st, err := f.app.W.DbMcp.SetEnabled(bridge.DbMcpSetEnabledArgs{Enabled: false}); err != nil || st.Running {
		t.Fatalf("SetEnabled(false) = %+v (%v), want stopped", st, err)
	}
}

// an op records who started it: "mcp" for run_query over MCP, "user" for a bridge tree call.
func TestDbMcpOpsCarrySource(t *testing.T) {
	f := newFixture(t)
	sess, err := f.connect(t, f.token(t))
	if err != nil {
		t.Fatalf("connect with the helper token: %v", err)
	}
	defer sess.Close()

	if res := runQuery(t, sess, f.connID, "select body from notes order by id"); res.IsError {
		t.Fatalf("run_query = %q", text(res))
	}
	if _, err := f.app.W.Tree.Children(bridge.TreeChildrenArgs{ConnectionID: f.connID, Path: "", Refresh: true}); err != nil {
		t.Fatalf("Tree.Children: %v", err)
	}

	var rows []oplog.Record
	testx.WaitUntil(t, 10*time.Second, func() bool {
		recent, err := f.app.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 50})
		if err != nil {
			t.Fatalf("Ops.Recent: %v", err)
		}
		rows = rows[:0]
		for _, r := range recent {
			if (r.Kind == "execute" || r.Kind == "children") && r.Status != "running" {
				rows = append(rows, r)
			}
		}
		return len(rows) == 2
	})
	bySource := map[string]string{}
	for _, r := range rows {
		bySource[r.Kind] = r.Source
	}
	if bySource["execute"] != "mcp" || bySource["children"] != "user" {
		t.Fatalf("op sources = %v, want execute=mcp children=user", bySource)
	}
	// Contract ops-source: tests/ui/operations.spec.ts renders these rows' source column.
	f.app.Contract(t, "ops-source", "OpsService.Recent", rows, flowtest.Mask("id", "startedAt", "durationMs", "connectionId"))
}

func TestInstallAgentWithoutCli(t *testing.T) {
	app := wireapp.New(t, wireapp.WithOptions(func(d *testopts.Document) { d.HostSeams.McpInstaller = false }))
	// No claude anywhere: none linked, none on PATH, none a login shell would add.
	if err := os.Remove(filepath.Join(app.BinDir, "claude")); err != nil {
		t.Fatal(err)
	}
	stub := filepath.Join(app.BinDir, "stub-shell")
	if err := os.WriteFile(stub, []byte("#!/bin/sh\nexit 1\n"), 0o755); err != nil {
		t.Fatal(err)
	}
	app.Setenv("SHELL", stub)
	app.Setenv("PATH", app.BinDir)
	app.Restart()
	// InstallAgent returns no error, so a backend that answers nothing would panic the package.
	if _, err := app.W.Connections.List(); err != nil {
		t.Fatal(err)
	}

	if res := app.W.DbMcp.InstallAgent(ctx); res.Outcome != harness.OutcomeNotFound {
		t.Fatalf("InstallAgent with the server off = %+v, want notFound", res)
	}
	st, err := app.W.DbMcp.SetEnabled(bridge.DbMcpSetEnabledArgs{Enabled: true})
	if err != nil || !st.Running {
		t.Fatalf("SetEnabled = %+v (%v)", st, err)
	}
	if st.AgentAvailable || len(st.Probed) == 0 || !strings.Contains(st.Command, "claude mcp add-json") {
		t.Fatalf("Status = %+v, want claude unavailable, the probed paths and a copyable command", st)
	}
	if !strings.Contains(st.Command, `"timeout":2100000`) {
		t.Fatalf("Status.Command = %q, want the 35 minute server timeout", st.Command)
	}
	res := app.W.DbMcp.InstallAgent(ctx)
	if res.Outcome != harness.OutcomeNotFound || len(res.Probed) == 0 {
		t.Fatalf("InstallAgent = %+v, want notFound with the probed paths", res)
	}
	if strings.Contains(st.Command, helperToken(t, app)) {
		t.Fatal("the copyable command carries the token")
	}
	if entries, _ := os.ReadDir(filepath.Join(app.Home, ".claude")); len(entries) != 0 {
		t.Fatalf("install wrote into ~/.claude: %v", entries)
	}
	if _, err := os.Stat(filepath.Join(app.Home, ".claude.json")); err == nil {
		t.Fatal("install wrote ~/.claude.json")
	}
	if runs, _ := filepath.Glob(filepath.Join(app.FakeDir, "claude-*")); len(runs) != 0 {
		t.Log(runs)
		t.Fatal("mcpinstall spawned a process although claude is missing")
	}
}

// helperToken is the file the agent's header helper reads: the plain token.
func helperToken(t *testing.T, app *wireapp.App) string {
	t.Helper()
	b, err := os.ReadFile(filepath.Join(app.SpaceHome, "mcp-db-header.token"))
	plain := strings.TrimSpace(string(b))
	if ok := plain != ""; err != nil || !ok {
		t.Fatalf("helper token: ok=%v err=%v", ok, err)
	}
	return plain
}

type callOutcome struct {
	res *mcp.CallToolResult
	err error
}

func callAsync(sess *mcp.ClientSession, connID, sqlText string) chan callOutcome {
	ch := make(chan callOutcome, 1)
	go func() {
		res, err := sess.CallTool(ctx, &mcp.CallToolParams{Name: "run_query", Arguments: map[string]any{"connectionId": connID, "sql": sqlText, "path": "", "mode": modeOf(sqlText)}})
		ch <- callOutcome{res, err}
	}()
	return ch
}

// setSettings applies a settings patch and returns its args for a contract.
func (f *fixture) setSettings(t *testing.T, patch model.SettingsPatch) bridge.SettingsSetArgs {
	t.Helper()
	args := bridge.SettingsSetArgs{Patch: patch}
	if _, err := f.app.W.Settings.Set(args); err != nil {
		t.Fatal(err)
	}
	return args
}

func (f *fixture) setPreview(t *testing.T, on bool) bridge.SettingsSetArgs {
	t.Helper()
	return f.setSettings(t, model.SettingsPatch{DbMcp: &model.DbMcpPatch{PreviewResponses: &on}})
}

func (f *fixture) maskColumn(t *testing.T, table, column string) {
	t.Helper()
	_, err := f.app.W.MaskRules.Upsert(bridge.MaskRulesUpsertArgs{ConnectionID: f.connID, Fields: model.MaskRuleFields{TableName: table, ColumnName: column, Kind: "redact"}})
	if err != nil {
		t.Fatal(err)
	}
}

func wait(t *testing.T, ch chan callOutcome) *mcp.CallToolResult {
	t.Helper()
	select {
	case out := <-ch:
		if out.err != nil || out.res == nil {
			t.Fatalf("run_query = res %v err %v, want a tool result", out.res, out.err)
		}
		return out.res
	case <-time.After(clientTimeout):
		t.Fatal("run_query did not return")
		return nil
	}
}

// With dbMcp.previewResponses on, a result is held for the user; Contract dbmcp-preview:
// tests/ui/dbmcp-preview.spec.ts renders it.
func TestDbMcpResponsePreview(t *testing.T) {
	f := newFixture(t)
	sess, err := f.connect(t, f.token(t))
	if err != nil {
		t.Fatalf("connect with the helper token: %v", err)
	}
	defer sess.Close()

	const read = "select id, body from notes order by id"
	setArgs := f.setPreview(t, true)
	f.app.Contract(t, "dbmcp-preview", "args:SettingsService.Set", setArgs)
	f.maskColumn(t, "notes", "body")

	// A custom query is held unmasked: the mask rule covers browsing only.
	done := callAsync(sess, f.connID, read)
	req := f.pending(t)
	if raw, err := f.app.W.DbMcp.PendingResponse(bridge.DbMcpApprovalArgs{RequestID: req.RequestID}); err != nil || !strings.Contains(raw.Text, `"one"`) {
		t.Fatalf("held run_query = %+v (%v), want the real rows", raw, err)
	}
	f.answer(t, false, req.RequestID)
	wait(t, done)

	masked := map[string]any{"path": tablePath("main", "notes")}
	done = browseAsync(sess, f.connID, masked)
	req = f.pending(t)
	if req.Stage != "response" || req.Class != "read" || !strings.Contains(req.Statement, `"notes"`) {
		t.Fatalf("pending = %+v, want a response-stage browse of notes", req)
	}
	held, err := f.app.W.DbMcp.PendingResponse(bridge.DbMcpApprovalArgs{RequestID: req.RequestID})
	if err != nil || held.IsError || req.Bytes != len(held.Text) {
		t.Fatalf("PendingResponse = %+v (%v), want the %d held bytes", held, err, req.Bytes)
	}
	if strings.Contains(held.Text, "one") || strings.Contains(held.Text, "two") || !strings.Contains(held.Text, "[redacted]") {
		t.Fatalf("held text = %q, want the masked rows", held.Text)
	}
	replace := flowtest.Replace(f.dbPath, "/data/mcp.db")
	f.app.Contract(t, "dbmcp-preview", "ApprovalsService.List", []approvals.Item{req.Item}, flowtest.Mask("createdAt", "expiresAt"), replace)
	f.app.Contract(t, "dbmcp-preview", "DbMcpService.PendingResponse", held)
	f.app.Contract(t, "dbmcp-preview", "args:ApprovalsService.Answer", approvals.AnswerArgs{IDs: []string{req.Item.ID}, Approve: true})
	f.answer(t, true, req.RequestID)
	if sent := wait(t, done); sent.IsError || text(sent) != held.Text {
		t.Fatalf("sent = %q, want the held bytes %q", text(sent), held.Text)
	}
	if _, err := f.app.W.DbMcp.PendingResponse(bridge.DbMcpApprovalArgs{RequestID: req.RequestID}); err == nil {
		t.Fatal("PendingResponse still answers after the request resolved")
	}

	done = browseAsync(sess, f.connID, masked)
	f.answer(t, false, f.pending(t).RequestID)
	withheld := wait(t, done)
	if !withheld.IsError || !strings.Contains(text(withheld), "withheld") || strings.Contains(text(withheld), "[redacted]") {
		t.Fatalf("withheld read = %q, want an error with no rows", text(withheld))
	}

	done = callAsync(sess, f.connID, "insert into notes (body) values ('three')")
	if q := f.pending(t); q.Stage != "query" {
		t.Fatalf("first request = %+v, want the query stage", q)
	} else {
		f.answer(t, true, q.RequestID)
	}
	testx.WaitUntil(t, 10*time.Second, func() bool { return f.stageNow(t) == "response" })
	f.answer(t, false, f.pending(t).RequestID)
	if w := wait(t, done); !w.IsError || !strings.Contains(text(w), "ran") {
		t.Fatalf("withheld write = %q, want an error saying it ran", text(w))
	}
	if n := f.noteCount(t); n != 3 {
		t.Fatalf("withheld write left %d rows, want 3 (the write ran)", n)
	}

	done = browseAsync(sess, f.connID, masked)
	req = f.pending(t)
	f.maskColumn(t, "notes", "id")
	f.answer(t, true, req.RequestID)
	if w := wait(t, done); !w.IsError || !strings.Contains(text(w), "masking rules") || strings.Contains(text(w), "[redacted]") {
		t.Fatalf("read after a rule change = %q, want it withheld for the changed masking rules", text(w))
	}

	f.setPreview(t, false)
	if live := browse(t, sess, f.connID, masked); live.IsError || !strings.Contains(text(live), "[redacted]") {
		t.Fatalf("read with preview off = %q, want rows straight away", text(live))
	}
	if n := f.queueLen(t); n != 0 {
		t.Fatalf("preview off still queued %d", n)
	}
}

// A connection's mcpReviewResults overrides dbMcp.previewResponses: review holds, send never
// does, inherit follows.
func TestDbMcpReviewPerConnection(t *testing.T) {
	f := newFixture(t)
	sess, err := f.connect(t, f.token(t))
	if err != nil {
		t.Fatalf("connect with the helper token: %v", err)
	}
	defer sess.Close()

	const read = "select id, body from notes order by id"
	current := func() model.ConnectionSummary {
		list, err := f.app.W.Connections.List()
		if err != nil {
			t.Fatal(err)
		}
		for _, c := range list {
			if c.ID == f.connID {
				return c
			}
		}
		t.Fatal("fixture connection missing")
		return model.ConnectionSummary{}
	}
	setReview := func(value string) (model.ConnectionSummary, error) {
		var sets []nodeSet
		for _, mode := range []string{"read", "write", "ddl", "masked"} {
			sets = append(sets, nodeSet{Path: []string{"mcp", "review", mode}, Value: value})
		}
		err := f.tryPatch(t, f.connID, sets...)
		return current(), err
	}
	replace := flowtest.Replace(f.dbPath, "/data/mcp.db")

	got, err := setReview("review")
	if err != nil || got.McpReview != (model.McpReview{Read: "review", Write: "review", Ddl: "review", Masked: "review"}) {
		t.Fatalf("file edit = %+v (%v), want review", got, err)
	}
	f.app.Contract(t, "dbmcp-review-connection", "ConnectionsService.List#review", got, flowtest.Mask("createdAt", "updatedAt"), replace)

	done := callAsync(sess, f.connID, read)
	req := f.pending(t)
	if req.Stage != "response" {
		t.Fatalf("pending = %+v, want a response-stage hold with the app setting off", req)
	}
	held, err := f.app.W.DbMcp.PendingResponse(bridge.DbMcpApprovalArgs{RequestID: req.RequestID})
	if err != nil || held.IsError {
		t.Fatalf("PendingResponse = %+v (%v)", held, err)
	}
	f.app.Contract(t, "dbmcp-review-connection", "ApprovalsService.List", []approvals.Item{req.Item}, flowtest.Mask("createdAt", "expiresAt"), replace)
	f.app.Contract(t, "dbmcp-review-connection", "DbMcpService.PendingResponse", held)
	f.answer(t, true, req.RequestID)
	if sent := wait(t, done); sent.IsError || text(sent) != held.Text {
		t.Fatalf("sent = %q, want the held bytes %q", text(sent), held.Text)
	}

	f.setPreview(t, true)
	if got, err = setReview("send"); err != nil || got.McpReview != (model.McpReview{Read: "send", Write: "send", Ddl: "send", Masked: "send"}) {
		t.Fatalf("file edit = %+v (%v), want send", got, err)
	}
	if live := runQuery(t, sess, f.connID, read); live.IsError || !strings.Contains(text(live), "two") {
		t.Fatalf("read with send = %q, want rows straight away", text(live))
	}
	if n := f.queueLen(t); n != 0 {
		t.Fatalf("send still queued %d", n)
	}

	if got, err = setReview("inherit"); err != nil || got.McpReview != (model.McpReview{Read: "inherit", Write: "inherit", Ddl: "inherit", Masked: "inherit"}) {
		t.Fatalf("file edit = %+v (%v), want inherit", got, err)
	}
	done = callAsync(sess, f.connID, read)
	if q := f.pending(t); q.Stage != "response" {
		t.Fatalf("pending = %+v, want inherit to follow the app setting on", q)
	}
	f.answer(t, false, f.pending(t).RequestID)
	if w := wait(t, done); !w.IsError {
		t.Fatalf("withheld read = %q, want an error", text(w))
	}

	if _, err := setReview("maybe"); err == nil || !strings.Contains(err.Error(), "review") {
		t.Fatal("file edit accepted an invalid review setting")
	}
	if cur := current(); cur.McpReview != (model.McpReview{Read: "inherit", Write: "inherit", Ddl: "inherit", Masked: "inherit"}) {
		t.Fatalf("review setting after a refused file edit = %q, want inherit", cur.McpReview.Read)
	}
}

// J-BC-044: after a restart the MCP server keeps its port and agents reconnect; stop leaves no
// listener.
func TestDbMcpSurvivesRestart(t *testing.T) {
	f := newFixture(t)
	portRe := regexp.MustCompile(`:(\d+)/mcp`)
	port := portRe.FindStringSubmatch(f.app.W.DbMcp.Status().Command)[1]
	before := f.session(t)
	if r := runQuery(t, before, f.connID, "select count(*) from notes"); r.IsError {
		t.Fatalf("before the restart: %s", text(r))
	}

	f.app.Restart()
	st := f.app.W.DbMcp.Status()
	if !st.Running {
		t.Fatalf("after the restart Status = %+v, want it running again", st)
	}
	m := urlRe.FindStringSubmatch(st.Command)
	if m == nil || portRe.FindStringSubmatch(m[1])[1] != port {
		t.Fatalf("server url after the restart = %v, want the old port %s", m, port)
	}
	f.url = m[1]

	// The old session died with the old process; a new one works.
	if r, err := before.CallTool(ctx, &mcp.CallToolParams{Name: "list", Arguments: map[string]any{"what": []string{"connections"}}}); err == nil && !r.IsError {
		t.Logf("the pre-restart session still answers; list = %q", text(r))
	}
	after := f.session(t)
	if r := runQuery(t, after, f.connID, "select count(*) from notes"); r.IsError {
		t.Fatalf("after the restart: %s", text(r))
	}

	if st, err := f.app.W.DbMcp.SetEnabled(bridge.DbMcpSetEnabledArgs{Enabled: false}); err != nil || st.Running {
		t.Fatalf("SetEnabled(false) = %+v (%v)", st, err)
	}
	testx.WaitUntil(t, 10*time.Second, func() bool {
		l, err := net.Listen("tcp", "127.0.0.1:"+port)
		if err != nil {
			return false
		}
		_ = l.Close()
		return true
	})
}
