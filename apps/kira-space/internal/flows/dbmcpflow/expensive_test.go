package dbmcpflow

import (
	"database/sql"
	"encoding/json"
	"regexp"
	"sort"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"
	"go.yaml.in/yaml/v3"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/testsupport"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/configfs"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/oplog"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

// A read SELECT planned at advanced.expensiveQueryRows rows or more is refused. Contract
// dbmcp-expensive-query.

const expensiveThreshold = 1000

var explainThresholdLineRe = regexp.MustCompile(`(?m)^explain_threshold_rows: .*\n`)

var rowsMeasuredRe = regexp.MustCompile(`measured (\d+) rows, limit (\d+) rows`)

func (f *fixture) setExpensiveThreshold(t *testing.T, rows int) {
	t.Helper()
	f.setSettings(t, model.SettingsPatch{Advanced: &model.AdvancedPatch{ExpensiveQueryRows: &rows}})
}

func (f *fixture) mcpCommands() (get func() []string, stop func()) {
	return watchOps(f, func(e, start opEvent) (string, bool) {
		if e.Topic != oplog.DbEventOpEnd || start.Kind != "execute" || start.Source != "mcp" {
			return "", false
		}
		if e.Command == nil {
			return "", true
		}
		return *e.Command, true
	})
}

func (f *fixture) setAutoExplain(t *testing.T, connID string, on bool) {
	t.Helper()
	// The default (on) is omitted from the file.
	f.patchConn(t, connID, nodeSet{Path: []string{"mcp", "auto_explain"}, Value: false, Unset: on})
}

// nodeSet sets the value at Path in a connection file; Unset removes the key instead.
type nodeSet struct {
	Path  []string
	Value any
	Unset bool
}

// editConnFile applies edits to a connection's file in one save, as the editor does, and returns
// what the saved file reports.
func (f *fixture) editConnFile(t *testing.T, connID string, edit func(text string) string) configfs.ViewProblem {
	t.Helper()
	list, err := f.app.W.Connections.List()
	if err != nil {
		t.Fatal(err)
	}
	var file string
	for _, c := range list {
		if c.ID == connID {
			file = c.File
		}
	}
	cfg := f.app.W.ConnectionConfig
	detail, err := cfg.File(bridge.ConnectionFileArgs{File: file})
	if err != nil {
		t.Fatal(err)
	}
	saved, err := cfg.SaveFile(bridge.ConnectionSaveFileArgs{File: file, Text: edit(detail.Text), BaseHash: detail.Hash})
	if err != nil {
		t.Fatal(err)
	}
	if saved.Problem == nil {
		return configfs.ViewProblem{}
	}
	return *saved.Problem
}

// setNodes is an edit that applies sets to the file's mapping; comments are lost.
func setNodes(t *testing.T, sets []nodeSet) func(string) string {
	t.Helper()
	return func(text string) string {
		root := map[string]any{}
		if err := yaml.Unmarshal([]byte(text), &root); err != nil {
			t.Fatalf("parse connection file: %v", err)
		}
		for _, s := range sets {
			setNode(root, s)
		}
		out, err := yaml.Marshal(root)
		if err != nil {
			t.Fatal(err)
		}
		return string(out)
	}
}

func setNode(m map[string]any, s nodeSet) {
	key, rest := s.Path[0], s.Path[1:]
	if len(rest) == 0 {
		if s.Unset {
			delete(m, key)
		} else {
			m[key] = s.Value
		}
		return
	}
	child, ok := m[key].(map[string]any)
	if !ok {
		if s.Unset {
			return
		}
		child = map[string]any{}
		m[key] = child
	}
	setNode(child, nodeSet{Path: rest, Value: s.Value, Unset: s.Unset})
	if s.Unset && len(child) == 0 {
		delete(m, key)
	}
}

// setExplainThreshold sets or removes explain_threshold_rows in the connection file.
func (f *fixture) setExplainThreshold(t *testing.T, connID string, rows int) configfs.ViewProblem {
	t.Helper()
	return f.editConnFile(t, connID, func(text string) string {
		text = explainThresholdLineRe.ReplaceAllString(text, "")
		if rows > 0 {
			text += "explain_threshold_rows: " + strconv.Itoa(rows) + "\n"
		}
		return text
	})
}

func resultPlan(t *testing.T, res *mcp.CallToolResult) (rows float64, ok bool) {
	t.Helper()
	var out struct {
		Plan *struct {
			EstimatedRowsRead *float64 `json:"estimatedRowsRead"`
		} `json:"plan"`
	}
	if err := json.Unmarshal([]byte(text(res)), &out); err != nil {
		t.Fatalf("result %q: %v", text(res), err)
	}
	if out.Plan == nil || out.Plan.EstimatedRowsRead == nil {
		return 0, false
	}
	return *out.Plan.EstimatedRowsRead, true
}

func TestDbMcpExpensiveQueryPostgres(t *testing.T) {
	flowtest.Complete(t)
	rig.RequireDocker(t)
	const pass, dbName = "flowpass", "flowdb"
	host, port := testsupport.RunPostgres(t, pass, dbName)
	f := newFixture(t)
	f.setExpensiveThreshold(t, expensiveThreshold)
	pg, err := f.app.W.Connections.Create(connections.Input{ConnectionFields: model.ConnectionFields{
		Name: "flow pg", Kind: "postgres", Color: "indigo", Mode: "fields",
		Host: new(host), Port: new(port), Database: new(dbName), Username: new("postgres"),
		Options: map[string]any{"sslmode": "disable"}, McpEnabled: true, McpAutoExplain: true,
		McpReadMode: "allow", McpWriteMode: "allow", McpDdlMode: "allow",
	}, Password: new(pass)})
	if err != nil {
		t.Fatal(err)
	}
	sess := f.session(t)
	path := "database:" + dbName
	run := func(sqlText, mode string) *mcp.CallToolResult {
		t.Helper()
		args := withMode(pg.ID, sqlText, mode)
		args["path"] = path
		return call(t, sess, args)
	}
	for _, s := range []struct{ sql, mode string }{
		{"create schema app", "ddl"},
		{"create table app.big (id int primary key, v text)", "ddl"},
		{"insert into app.big select g, 'x' from generate_series(1, 5000) g", "write"},
		{"analyze app.big", "ddl"},
	} {
		if r := run(s.sql, s.mode); r.IsError {
			t.Fatalf("%q = %q", s.sql, text(r))
		}
	}
	const big = "select * from app.big"
	cmds, stop := f.mcpCommands()
	defer stop()
	waitCmds := func(n int) []string {
		t.Helper()
		var got []string
		deadline := time.Now().Add(10 * time.Second)
		for time.Now().Before(deadline) {
			if got = cmds(); len(got) >= n {
				return got
			}
			time.Sleep(20 * time.Millisecond)
		}
		t.Fatalf("ops = %v, want %d", got, n)
		return nil
	}
	before := len(cmds())

	r := run(big, "read")
	got := text(r)
	m := rowsMeasuredRe.FindStringSubmatch(got)
	if !r.IsError || m == nil || m[2] != "1000" || !strings.Contains(got, "expensive_query") ||
		!strings.Contains(got, "estimated rows read, not rows returned") || !strings.Contains(got, `exemption {"id":"exm_`) {
		t.Fatalf("big read = %q, want an expensive_query refusal with the hint and exemption path", got)
	}
	if measured, _ := strconv.Atoi(m[1]); measured < expensiveThreshold {
		t.Errorf("refusal %q: want measured >= %d", got, expensiveThreshold)
	}
	ops := waitCmds(before + 1)[before:]
	if len(ops) != 1 || !strings.HasPrefix(ops[0], "EXPLAIN") {
		t.Fatalf("ops of the refused call = %v, want exactly one EXPLAIN", ops)
	}

	if r := run(big, "write"); !r.IsError || !strings.Contains(text(r), "expensive_query") {
		t.Fatalf("big read declared write = %q, want the same refusal", text(r))
	}

	r = run("select * from app.big where id = 1", "read")
	if rows, ok := resultPlan(t, r); r.IsError || !ok || rows >= expensiveThreshold {
		t.Fatalf("selective read = %q (plan rows %v), want rows with an estimate under the limit", text(r), rows)
	}

	// 4. No scan node, no estimate: passes.
	if r := run("select 1", "read"); r.IsError {
		t.Fatalf("select 1 = %q", text(r))
	}

	// 5) Exemption dialog shows evidence; approve runs it.
	id := exemptionID(t, run(big, "read"))
	exCall := make(chan callOutcome, 1)
	go func() {
		res, err := sess.CallTool(ctx, &mcp.CallToolParams{Name: "run_query", Arguments: map[string]any{
			"connectionId": pg.ID, "sql": big, "path": path, "mode": "read",
			"exemption": map[string]any{"id": id, "reason": "the report needs the whole table"},
		}})
		exCall <- callOutcome{res, err}
	}()
	items := f.items(t, 1)
	pl := decodeExemption(t, items[0])
	if len(pl.Limits) != 1 || pl.Limits[0].Limit != "expensive_query" || pl.Limits[0].Unit != "rows" || pl.Limits[0].Max != expensiveThreshold || pl.Limits[0].Measured < expensiveThreshold {
		t.Fatalf("payload = %+v", pl)
	}
	var evidence struct {
		Plan *struct {
			EstimatedRowsRead *float64 `json:"estimatedRowsRead"`
		} `json:"plan"`
	}
	if err := json.Unmarshal(items[0].Payload, &evidence); err != nil || evidence.Plan == nil || evidence.Plan.EstimatedRowsRead == nil {
		t.Fatalf("exemption payload has no plan evidence: %s (%v)", items[0].Payload, err)
	}
	f.app.Contract(t, "dbmcp-expensive-query", "item", items[0], flowtest.Mask("createdAt", "expiresAt"), flowtest.Replace(host+":"+strconv.Itoa(port), "localhost:5432"))
	f.answerItems(t, true, items[0].ID)
	if res := wait(t, exCall); res.IsError || !strings.Contains(text(res), `"truncated"`) {
		t.Fatalf("approved exempt call = %q, want rows capped at maxRows", text(res))
	}
	if r := run(big, "read"); !r.IsError || !strings.Contains(text(r), "expensive_query") {
		t.Fatalf("same call without exemption = %q, want refused again", text(r))
	}

	before = len(cmds())
	r = run("select * from app.missing", "read")
	if !r.IsError || !strings.Contains(text(r), "EXPLAIN failed") || strings.Contains(text(r), "exm_") {
		t.Fatalf("missing table = %q, want the EXPLAIN failure without an exemption id", text(r))
	}
	for _, c := range waitCmds(before + 1)[before:] {
		if !strings.HasPrefix(c, "EXPLAIN") {
			t.Errorf("op %q ran after a failed EXPLAIN", c)
		}
	}

	r = run("with d as (delete from app.big where id = 2 returning 1) select count(*) as n from d", "write")
	if r.IsError {
		t.Fatalf("data-modifying CTE = %q, want it unchecked and run", text(r))
	}
	if r := run("select count(*) as n from app.big where id = 2", "read"); r.IsError || !strings.Contains(text(r), "0") {
		t.Fatalf("row 2 after the delete = %q", text(r))
	}

	// 8) The connection threshold replaces the app default; removing it restores the refusal.
	if p := f.setExplainThreshold(t, pg.ID, 10_000); p.Message != "" {
		t.Fatalf("set explain_threshold_rows: %+v", p)
	}
	if r := run(big, "read"); r.IsError {
		t.Fatalf("big read under a 10000-row connection threshold = %q, want rows", text(r))
	}
	if p := f.setExplainThreshold(t, pg.ID, 0); p.Message != "" {
		t.Fatalf("clear explain_threshold_rows: %+v", p)
	}
	if r := run(big, "read"); !r.IsError || !strings.Contains(text(r), "expensive_query") {
		t.Fatalf("big read after clearing the override = %q, want refused at the app default", text(r))
	}

	f.setAutoExplain(t, pg.ID, false)
	if r := run(big, "read"); r.IsError {
		t.Fatalf("big read with the check off = %q, want rows", text(r))
	}
}

// SQLite has no estimate: nothing refused.
func TestDbMcpExpensiveQueryNoEstimate(t *testing.T) {
	f := newFixture(t)
	f.setExpensiveThreshold(t, expensiveThreshold)
	db, err := sql.Open("sqlite", f.dbPath)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := db.Exec("create table big (id integer primary key, v text)"); err != nil {
		t.Fatal(err)
	}
	if _, err := db.Exec("insert into big (v) with recursive c(x) as (select 1 union all select x+1 from c limit 5000) select 'x' from c"); err != nil {
		t.Fatal(err)
	}
	db.Close()
	conn, err := f.app.W.Connections.Create(connections.Input{ConnectionFields: model.ConnectionFields{
		Name: "lite", Kind: "sqlite", Color: "teal", Mode: "fields", Database: new(f.dbPath), Options: map[string]any{},
		McpEnabled: true, McpAutoExplain: true, McpReadMode: "allow", McpWriteMode: "prompt", McpDdlMode: "deny",
	}})
	if err != nil {
		t.Fatal(err)
	}
	sess := f.session(t)
	if r := runQuery(t, sess, conn.ID, "select * from big"); r.IsError {
		t.Fatalf("sqlite full scan = %q, want rows (no estimate to check)", text(r))
	}
	views := listedConnections[expensiveListView](t, sess)
	for _, v := range views {
		if v.ID == conn.ID && v.ExpensiveRows != 0 {
			t.Errorf("sqlite expensiveRows = %d, want none (no estimate)", v.ExpensiveRows)
		}
	}
}

type expensiveListView struct {
	ID            string `json:"id"`
	Name          string `json:"name"`
	Kind          string `json:"kind"`
	ExpensiveRows int    `json:"expensiveRows"`
}

func TestDbMcpListConnectionsExpensiveQuery(t *testing.T) {
	f := newFixture(t)
	f.setExpensiveThreshold(t, expensiveThreshold)
	sess := f.session(t)
	type spec struct {
		name, kind  string
		autoExplain bool
		want        string
	}
	specs := []spec{
		{"e-postgres", "postgres", true, "plan"},
		{"e-postgres-off", "postgres", false, "off"},
		{"e-mysql", "mysql", true, "plan"},
		{"e-mariadb", "mariadb", true, "plan"},
		{"e-clickhouse", "clickhouse", true, "plan"},
		{"e-sqlite", "sqlite", true, "none"},
		{"e-mongodb", "mongodb", true, "none"},
		{"e-redis", "redis", true, "none"},
		{"e-kafka", "kafka", true, "none"},
	}
	for _, s := range specs {
		in := model.ConnectionFields{
			Name: s.name, Kind: s.kind, Color: "teal", Mode: "fields", Host: new("localhost"), Port: new(1234), Options: map[string]any{},
			McpEnabled: true, McpAutoExplain: s.autoExplain, McpReadMode: "allow", McpWriteMode: "prompt", McpDdlMode: "deny",
		}
		if s.kind == "sqlite" {
			in.Host, in.Port, in.Database = nil, nil, new(f.dbPath)
		}
		if _, err := f.app.W.Connections.Create(connections.Input{ConnectionFields: in}); err != nil {
			t.Fatalf("create %s: %v", s.kind, err)
		}
	}
	want := map[string]string{}
	for _, s := range specs {
		want[s.name] = s.want
	}
	// The agent sees expensiveRows only while the check plans; want is the check state the
	// contract pins.
	type pinned struct {
		Kind           string `json:"kind"`
		Name           string `json:"name"`
		ExpensiveQuery struct {
			RowsThreshold int    `json:"rowsThreshold"`
			Check         string `json:"check"`
		} `json:"expensiveQuery"`
	}
	all := []pinned{}
	seen := 0
	for _, v := range listedConnections[expensiveListView](t, sess) {
		exp, ok := want[v.Name]
		if !ok {
			continue
		}
		seen++
		wantRows := 0
		if exp == "plan" {
			wantRows = expensiveThreshold
		}
		if v.ExpensiveRows != wantRows {
			t.Errorf("%s check = %s, expensiveRows = %d, want %s at %d", v.Name, exp, v.ExpensiveRows, exp, wantRows)
		}
		p := pinned{Kind: v.Kind, Name: v.Name}
		p.ExpensiveQuery.RowsThreshold, p.ExpensiveQuery.Check = v.ExpensiveRows, exp
		all = append(all, p)
	}
	if seen != len(want) {
		t.Fatalf("listed %d of %d created connections", seen, len(want))
	}
	sort.Slice(all, func(i, j int) bool { return all[i].Name < all[j].Name })
	f.app.Contract(t, "dbmcp-expensive-query", "list", all)
}
