package dbmcpflow

import (
	"encoding/json"
	"strings"
	"testing"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/internal/configfs"
)

// table allow list, which covers browsing only; UI half: tests/ui/connection-mcp-tables.spec.ts,
// contract dbmcp-tables.
func TestDbMcpTableAllowList(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)
	f.execSQL(t,
		"create table secret (id integer primary key, token text)",
		"insert into secret (token) values ('hush')",
		"create view secret_view as select * from secret",
	)

	// Everything is open while the file has no mcp.tables key.
	if r := runQuery(t, sess, f.connID, "select token from secret"); r.IsError || !strings.Contains(text(r), "hush") {
		t.Fatalf("select without a list = %q, want rows", text(r))
	}

	if err := f.app.W.ConnectionFiles.Patch(f.connID, configfs.NodeSet{Path: []string{"mcp", "tables"}, Value: []string{"notes"}}); err != nil {
		t.Fatalf("Patch mcp.tables: %v", err)
	}

	refused := func(table string) {
		t.Helper()
		r := browseTableOf(t, sess, f.connID, table, nil)
		if !r.IsError || !strings.Contains(text(r), "not listed: "+table) || strings.Contains(text(r), "hush") {
			t.Fatalf("browse_table %s = %q (error %v), want a not-listed refusal", table, text(r), r.IsError)
		}
	}
	allowed := func(table string) {
		t.Helper()
		if r := browseTableOf(t, sess, f.connID, table, nil); r.IsError {
			t.Fatalf("browse_table %s = %q, want rows", table, text(r))
		}
	}

	allowed("notes")
	refused("secret")
	refused("secret_view")
	if n := f.queueLen(t); n != 0 {
		t.Fatalf("a refused browse queued %d approvals", n)
	}
	// The list does not reach a custom query: the read mode alone decides it.
	if r := runQuery(t, sess, f.connID, "select token from secret"); r.IsError || !strings.Contains(text(r), "hush") {
		t.Fatalf("run_query under a list = %q, want rows", text(r))
	}

	// Metadata tools show only listed tables, and refuse a path below an unlisted one.
	tool := func(name string, args map[string]any) *mcp.CallToolResult {
		t.Helper()
		res, err := sess.CallTool(ctx, &mcp.CallToolParams{Name: name, Arguments: args})
		if err != nil {
			t.Fatalf("%s: %v", name, err)
		}
		return res
	}
	type node struct {
		Kind, Name, Path string
	}
	nodes := func(path string) []node {
		t.Helper()
		res := tool("describe", map[string]any{"connectionId": f.connID, "path": path})
		if res.IsError {
			t.Fatalf("describe %q = %q", path, text(res))
		}
		var out []node
		if err := json.Unmarshal([]byte(text(res)), &out); err != nil {
			t.Fatal(err)
		}
		return out
	}
	var mainPath string
	for _, n := range nodes("") {
		if n.Kind == "database" {
			mainPath = n.Path
		}
	}
	if mainPath == "" {
		t.Fatal("describe found no database node")
	}
	var names []string
	var notesPath string
	for _, n := range nodes(mainPath) {
		names = append(names, n.Name)
		if n.Name == "notes" {
			notesPath = n.Path
		}
	}
	if notesPath == "" || len(names) != 1 {
		t.Fatalf("describe under a list = %v, want only notes", names)
	}
	secretPath := strings.Replace(notesPath, "notes", "secret", 1)
	if r := tool("describe", map[string]any{"connectionId": f.connID, "path": notesPath}); r.IsError {
		t.Fatalf("describe notes = %q", text(r))
	}
	if r := tool("describe", map[string]any{"connectionId": f.connID, "path": secretPath}); !r.IsError || !strings.Contains(text(r), "not listed") {
		t.Fatalf("describe secret = %q, want a refusal", text(r))
	}
	schema := tool("describe", map[string]any{"connectionId": f.connID, "path": mainPath})
	if schema.IsError || strings.Contains(text(schema), "secret") || !strings.Contains(text(schema), "notes") {
		t.Fatalf("describe under a list = %q, want only notes", text(schema))
	}
	conns := tool("list", map[string]any{"what": []string{"connections"}})
	var listed struct {
		Connections []struct {
			Tables []string `json:"tables"`
		} `json:"connections"`
	}
	if err := json.Unmarshal([]byte(text(conns)), &listed); err != nil || len(listed.Connections) == 0 {
		t.Fatalf("list = %q (%v)", text(conns), err)
	}
	if tables := listed.Connections[0].Tables; len(tables) != 1 || tables[0] != "notes" {
		t.Fatalf("list tables = %+v, want exactly notes", tables)
	}

	// The MCP tab lists every live relation to pick from.
	listing, err := f.app.W.DbMcp.Tables(ctx, bridge.ConnectionsIDArgs{ID: f.connID})
	if err != nil {
		t.Fatalf("Tables: %v", err)
	}
	f.app.Contract(t, "dbmcp-tables", "DbMcpService.Tables", listing)

	// [] means none; removing the key means all again.
	if err := f.app.W.ConnectionFiles.Patch(f.connID, configfs.NodeSet{Path: []string{"mcp", "tables"}, Value: []string{}}); err != nil {
		t.Fatalf("Patch empty list: %v", err)
	}
	refused("notes")
	if err := f.app.W.ConnectionFiles.Patch(f.connID, configfs.NodeSet{Path: []string{"mcp"}, Value: map[string]any{"enabled": true}}); err != nil {
		t.Fatalf("Patch remove list: %v", err)
	}
	allowed("secret")
}

// J-MCP-002: with the allow list on, no browse spelling of an unlisted table reaches rows.
func TestDbMcpTableAllowListBypassAttempts(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)
	f.execSQL(t,
		"create table secret (id integer primary key, token text)",
		"insert into secret (token) values ('hush')",
		"create view secret_view as select * from secret",
	)
	if err := f.app.W.ConnectionFiles.Patch(f.connID, configfs.NodeSet{Path: []string{"mcp", "tables"}, Value: []string{"notes"}}); err != nil {
		t.Fatalf("Patch mcp.tables: %v", err)
	}
	notes := tablePath("main", "notes")
	attempts := []map[string]any{
		{"path": tablePath("main", "secret")},
		{"path": tablePath("main", "SECRET")},
		{"path": tablePath("main", `"secret"`)},
		{"path": tablePath("main", "secret_view")},
		{"path": tablePath("temp", "secret")},
		{"path": tablePath("main", "notes, secret")},
		{"path": notes, "columns": []any{"(select token from secret)"}},
		{"path": notes, "columns": []any{"body from secret --"}},
		{"path": notes, "filters": []any{map[string]any{"column": "id in (select id from secret)", "op": "notNull"}}},
		{"path": notes, "order": []any{map[string]any{"column": "(select token from secret)", "direction": "asc"}}},
		{"path": notes, "filters": []any{map[string]any{"column": "body", "op": "eq", "value": "x' union select token from secret --"}}},
	}
	for _, args := range attempts {
		r := browse(t, sess, f.connID, args)
		if strings.Contains(text(r), `["hush"]`) || strings.Contains(text(r), `"hush"`) {
			t.Fatalf("browse_table %v leaked: %q", args, text(r))
		}
		// A bound value matches nothing; every other attempt is refused.
		if out := text(r); !r.IsError && !strings.Contains(out, `"rows":[]`) {
			t.Fatalf("browse_table %v = %q, want a refusal or no rows", args, out)
		}
		if n := f.queueLen(t); n != 0 {
			t.Fatalf("browse_table %v queued %d approvals", args, n)
		}
	}

	// run_query is outside the list; its mode still refuses it.
	f.mcpSet(t, map[string]string{"read": "deny"})
	if r := runQuery(t, sess, f.connID, "select token from secret"); !r.IsError || strings.Contains(text(r), "hush") {
		t.Fatalf("run_query with read denied = %q, want a refusal", text(r))
	}
}
