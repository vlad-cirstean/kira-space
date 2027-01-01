package claude

import (
	"database/sql"
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/prompts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/harness/claude/mcpinstall"
	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/testx"
	_ "modernc.org/sqlite"
)

const dbServer = "kira-studio"

func enableDbMcp(t *testing.T, app *realApp, tweak ...func(*model.ConnectionFields, string)) (connName, url, helper string) {
	t.Helper()
	dbFile := filepath.Join(t.TempDir(), "real.sqlite")
	if err := os.WriteFile(dbFile, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	connName = "real-claude-sqlite"
	fields := model.ConnectionFields{
		Name: connName, Kind: "sqlite", Color: "blue", Mode: "fields", Database: &dbFile, Options: map[string]any{},
		McpEnabled: true, McpDescription: "scratch database", McpReadMode: "allow", McpWriteMode: "deny", McpDdlMode: "deny",
	}
	for _, f := range tweak {
		f(&fields, dbFile)
	}
	conn, err := app.W.Connections.Create(connections.Input{ConnectionFields: fields})
	if err != nil {
		t.Fatalf("Connections.Create: %v", err)
	}
	if _, err := app.W.Connections.Connect(bridge.ConnectionsIDArgs{ID: conn.ID}); err != nil {
		t.Fatalf("Connections.Connect: %v", err)
	}
	st, err := app.W.DbMcp.SetEnabled(bridge.DbMcpSetEnabledArgs{Enabled: true})
	if err != nil || !st.Running {
		t.Fatalf("DbMcp.SetEnabled = %+v, %v, want running", st, err)
	}
	app.W.DbMcp.InstallAgent(ctx)
	if len(app.McpInstaller.Installs) != 1 {
		t.Fatalf("installer fake saw %d installs, want 1", len(app.McpInstaller.Installs))
	}
	in := app.McpInstaller.Installs[0]
	return connName, in.URL, in.HelperPath
}

func TestDbMcpThroughClaude(t *testing.T) {
	app := newRealApp(t)
	connName, url, helper := enableDbMcp(t, app)
	cfg := filepath.Join(t.TempDir(), "mcp.json")
	raw, err := json.Marshal(map[string]any{"mcpServers": map[string]any{
		dbServer: map[string]any{"type": "http", "url": url, "headersHelper": loginshell.Quote(helper)},
	}})
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(cfg, raw, 0o600); err != nil {
		t.Fatal(err)
	}

	out, _ := app.claudeP(t, t.TempDir(), nil,
		"Call the MCP tool mcp__"+dbServer+"__list (it lists database connections) once, then reply with the word done.",
		"--strict-mcp-config", "--mcp-config", cfg, "--allowedTools", "mcp__"+dbServer+"__list",
		"--output-format", "stream-json", "--verbose")
	msgs := parseStream(out)
	uses := toolUses(msgs, "mcp__"+dbServer+"__list")
	if len(uses) == 0 {
		t.Fatalf("no list tool use in the stream; result=%q", resultMsg(t, msgs).Result)
	}
	text, isErr, ok := toolResult(msgs, uses[0].ID)
	if !ok || isErr {
		t.Fatalf("list result missing or an error (ok=%v, text=%q)", ok, text)
	}
	if !strings.Contains(text, connName) {
		t.Fatalf("list result lacks %q:\n%s", connName, text)
	}
	if res := resultMsg(t, msgs); res.IsError {
		t.Fatalf("claude run ended in error: %+v", res)
	}
}

func TestDbMcpRunQueryModeThroughClaude(t *testing.T) {
	app := newRealApp(t)
	connName, url, helper := enableDbMcp(t, app)
	cfg := filepath.Join(t.TempDir(), "mcp.json")
	raw, err := json.Marshal(map[string]any{"mcpServers": map[string]any{
		dbServer: map[string]any{"type": "http", "url": url, "headersHelper": loginshell.Quote(helper)},
	}})
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(cfg, raw, 0o600); err != nil {
		t.Fatal(err)
	}
	tool := "mcp__" + dbServer + "__run_query"
	out, _ := app.claudeP(t, t.TempDir(), nil,
		"Call list, then call run_query once on the connection named "+connName+" with sql \"SELECT 1 AS n\" and an empty path. Declare the least powerful mode that fits. Then reply with the word done.",
		"--strict-mcp-config", "--mcp-config", cfg,
		"--allowedTools", "mcp__"+dbServer+"__list,"+tool,
		"--output-format", "stream-json", "--verbose")
	msgs := parseStream(out)
	uses := toolUses(msgs, tool)
	if len(uses) == 0 {
		t.Fatalf("no run_query tool use in the stream:\n%s", tail(out, 1500))
	}
	var in struct {
		Mode string `json:"mode"`
	}
	if err := json.Unmarshal(uses[len(uses)-1].Input, &in); err != nil || in.Mode != "read" {
		t.Fatalf("run_query input = %s (%v), want mode read", uses[len(uses)-1].Input, err)
	}
	text, isErr, ok := toolResult(msgs, uses[len(uses)-1].ID)
	if !ok || isErr || !strings.Contains(text, "\"n\"") {
		t.Fatalf("run_query result = %q (ok=%v, error=%v), want the n column", text, ok, isErr)
	}
}

// TestDbMcpBrowseThroughClaude has the real claude read rows through browse_table on a connection
// whose read is denied.
func TestDbMcpBrowseThroughClaude(t *testing.T) {
	app := newRealApp(t)
	connName, url, helper := enableDbMcp(t, app, func(f *model.ConnectionFields, dbFile string) {
		db, err := sql.Open("sqlite", dbFile)
		if err != nil {
			t.Fatal(err)
		}
		defer db.Close()
		if _, err := db.Exec(`CREATE TABLE notes (id INTEGER PRIMARY KEY, title TEXT, email TEXT);
			INSERT INTO notes (title, email) VALUES ('a','a@x.io'),('b','b@x.io'),('c','c@x.io'),('d','d@x.io')`); err != nil {
			t.Fatal(err)
		}
		f.McpReadMode, f.McpMaskedMode = "deny", "allow"
	})
	cfg := filepath.Join(t.TempDir(), "mcp.json")
	raw, err := json.Marshal(map[string]any{"mcpServers": map[string]any{
		dbServer: map[string]any{"type": "http", "url": url, "headersHelper": loginshell.Quote(helper)},
	}})
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(cfg, raw, 0o600); err != nil {
		t.Fatal(err)
	}
	tool := "mcp__" + dbServer + "__browse_table"
	out, _ := app.claudeP(t, t.TempDir(), nil,
		"Show me 3 rows of the notes table in the connection named "+connName+". Then reply with the word done.",
		"--strict-mcp-config", "--mcp-config", cfg,
		"--allowedTools", "mcp__"+dbServer+"__list,"+tool+",mcp__"+dbServer+"__describe",
		"--output-format", "stream-json", "--verbose")
	msgs := parseStream(out)
	uses := toolUses(msgs, tool)
	if len(uses) == 0 {
		t.Fatalf("no browse_table tool use in the stream:\n%s", tail(out, 1500))
	}
	text, isErr, ok := toolResult(msgs, uses[len(uses)-1].ID)
	if !ok || isErr || !strings.Contains(text, "title") {
		t.Fatalf("browse_table result = %q (ok=%v, error=%v), want rows", text, ok, isErr)
	}
}

// The prompt names browse_table, count, in and offset: an open task made haiku pick run_query once
// in 10 runs.
func TestDbMcpBrowsePreferredThroughClaude(t *testing.T) {
	app := newRealApp(t)
	connName, url, helper := enableDbMcp(t, app, func(f *model.ConnectionFields, dbFile string) {
		db, err := sql.Open("sqlite", dbFile)
		if err != nil {
			t.Fatal(err)
		}
		defer db.Close()
		if _, err := db.Exec(`CREATE TABLE notes (id INTEGER PRIMARY KEY, title TEXT);
			INSERT INTO notes (title) VALUES ('a'),('b'),('c'),('d'),('e')`); err != nil {
			t.Fatal(err)
		}
		f.McpReadMode, f.McpMaskedMode = "allow", "allow"
	})
	cfg := filepath.Join(t.TempDir(), "mcp.json")
	raw, err := json.Marshal(map[string]any{"mcpServers": map[string]any{
		dbServer: map[string]any{"type": "http", "url": url, "headersHelper": loginshell.Quote(helper)},
	}})
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(cfg, raw, 0o600); err != nil {
		t.Fatal(err)
	}
	browseTool, queryTool := "mcp__"+dbServer+"__browse_table", "mcp__"+dbServer+"__run_query"
	out, _ := app.claudeP(t, t.TempDir(), nil,
		"In the connection named "+connName+", use the browse_table tool only, never SQL: count the rows of the notes table whose id is 1, 2 or 5 with its count option and an in filter, then list every note two per page with its offset. Then reply with the word done.",
		"--strict-mcp-config", "--mcp-config", cfg,
		"--allowedTools", "mcp__"+dbServer+"__list,"+browseTool+","+queryTool+",mcp__"+dbServer+"__describe",
		"--output-format", "stream-json", "--verbose")
	msgs := parseStream(out)
	if uses := toolUses(msgs, queryTool); len(uses) > 0 {
		t.Fatalf("claude called run_query %d time(s), want browse_table only: %s", len(uses), uses[0].Input)
	}
	var counted, paged bool
	for _, u := range toolUses(msgs, browseTool) {
		var in struct {
			Count   bool `json:"count"`
			Offset  int  `json:"offset"`
			Filters []struct {
				Op string `json:"op"`
			} `json:"filters"`
		}
		if err := json.Unmarshal(u.Input, &in); err != nil {
			t.Fatalf("browse_table input %s: %v", u.Input, err)
		}
		for _, f := range in.Filters {
			counted = counted || (in.Count && f.Op == "in")
		}
		paged = paged || in.Offset > 0
	}
	if !counted || !paged {
		t.Fatalf("browse_table calls: count with in filter = %v, offset paging = %v, want both:\n%s", counted, paged, tail(out, 2500))
	}
}

func TestDbMcpScriptThroughClaude(t *testing.T) {
	app := newRealApp(t)
	_, url, helper := enableDbMcp(t, app)
	if _, err := app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{
		Name: "probe", Command: "printf 'alpha\\nbeta-marker\\ngamma\\n'",
		MCP: &scripts.MCPAccess{Enabled: true, Run: scripts.MCPRunAllow, Description: "Prints three lines."},
	}}); err != nil {
		t.Fatalf("CustomScripts.Create: %v", err)
	}
	cfg := filepath.Join(t.TempDir(), "mcp.json")
	raw, err := json.Marshal(map[string]any{"mcpServers": map[string]any{
		dbServer: map[string]any{"type": "http", "url": url, "headersHelper": loginshell.Quote(helper)},
	}})
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(cfg, raw, 0o600); err != nil {
		t.Fatal(err)
	}

	out, _ := app.claudeP(t, t.TempDir(), nil,
		"You must use the kira-studio MCP tools, loading them with ToolSearch if they are deferred. Call list, then call run_script once with only the args script probe and waitSeconds 20. Reply with the output line containing marker.",
		"--strict-mcp-config", "--mcp-config", cfg,
		"--allowedTools", "ToolSearch,mcp__"+dbServer+"__list,mcp__"+dbServer+"__run_script",
		"--output-format", "stream-json", "--verbose")
	msgs := parseStream(out)
	runs := toolUses(msgs, "mcp__"+dbServer+"__run_script")
	if len(runs) == 0 {
		t.Fatalf("no run_script use:\n%s", tail(out, 1500))
	}
	runText, isErr, ok := toolResult(msgs, runs[0].ID)
	if !ok || isErr || !strings.Contains(runText, "beta-marker") {
		t.Fatalf("run_script result = %q (ok=%v, err=%v), want the marker line inline", runText, ok, isErr)
	}
}

// TestDbMcpInstallRegisters registers the server through the real installer and has the real claude
// list it connected.
func TestDbMcpInstallRegisters(t *testing.T) {
	app := newRealApp(t)
	_, url, helper := enableDbMcp(t, app)
	// The installer runs claude with this process's environment; never the developer's own config.
	t.Setenv("HOME", app.Home)
	inst := mcpinstall.New(mcpinstall.Deps{LookPath: func(string) (string, error) { return app.Claude, nil }})
	if got, err := inst.Registered(ctx, dbServer); err != nil || got {
		t.Fatalf("Registered before install = %v, %v, want false", got, err)
	}
	res := inst.Install(ctx, dbServer, url, helper)
	if res.Outcome != harness.OutcomeInstalled {
		t.Fatalf("Install = %+v, want installed", res)
	}
	if got, err := inst.Registered(ctx, dbServer); err != nil || !got {
		t.Fatalf("Registered after install = %v, %v, want true", got, err)
	}
	raw, err := os.ReadFile(filepath.Join(app.Home, ".claude.json"))
	if err != nil || !strings.Contains(string(raw), dbServer) {
		t.Fatalf("temp .claude.json lacks %s (err %v):\n%s", dbServer, err, tail(string(raw), 600))
	}
	out, errOut, err := app.run(t, t.TempDir(), nil, "mcp", "list")
	if err != nil {
		t.Fatalf("claude mcp list: %v\n%s", err, tail(out+errOut, 800))
	}
	var line string
	for _, l := range strings.Split(out, "\n") {
		if strings.Contains(l, dbServer) {
			line = l
		}
	}
	if line == "" || !strings.Contains(line, "Connected") {
		t.Fatalf("claude mcp list has no connected %s:\n%s", dbServer, out)
	}
}

// The prompt names the task only: the model learns kept variables from tool descriptions alone.
func TestDbMcpKeptChainThroughClaude(t *testing.T) {
	app := newRealApp(t)
	connName, url, helper := enableDbMcp(t, app, func(f *model.ConnectionFields, dbFile string) {
		db, err := sql.Open("sqlite", dbFile)
		if err != nil {
			t.Fatal(err)
		}
		defer db.Close()
		if _, err := db.Exec(`CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT);
			INSERT INTO notes (body) VALUES ('one'),('two')`); err != nil {
			t.Fatal(err)
		}
	})
	cfg := filepath.Join(t.TempDir(), "mcp.json")
	raw, err := json.Marshal(map[string]any{"mcpServers": map[string]any{
		dbServer: map[string]any{"type": "http", "url": url, "headersHelper": loginshell.Quote(helper)},
	}})
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(cfg, raw, 0o600); err != nil {
		t.Fatal(err)
	}
	tool := "mcp__" + dbServer + "__run_query"
	out, _ := app.claudeP(t, t.TempDir(), nil,
		"Use the kira-studio MCP tools, loading them with ToolSearch if they are deferred. The connection named "+connName+
			" has a notes table (id, body). Read every note's id in one read query, then in a second read query fetch the bodies of those ids, ordered by id."+
			" Do not put the ids in your own text or your own sql: they must never pass through you. Reply with the bodies.",
		"--strict-mcp-config", "--mcp-config", cfg,
		"--allowedTools", "ToolSearch,mcp__"+dbServer+"__list,"+tool,
		"--output-format", "stream-json", "--verbose")
	msgs := parseStream(out)
	var kept, bound bool
	var keptName string
	for _, u := range toolUses(msgs, tool) {
		var in struct {
			Keep   map[string]string `json:"keep"`
			Params []string          `json:"params"`
		}
		if err := json.Unmarshal(u.Input, &in); err != nil {
			t.Fatalf("run_query input %s: %v", u.Input, err)
		}
		text, isErr, ok := toolResult(msgs, u.ID)
		switch {
		case len(in.Keep) == 1:
			var name string
			for n := range in.Keep {
				name = n
			}
			if strings.Contains(text, "[1,2]") {
				t.Fatalf("keep run_query result = %q, want no ids", text)
			}
			if !ok || isErr || !strings.Contains(text, `"tempSet":[{"name":"`+name+`"`) {
				continue
			}
			keptName, kept = name, true
		case keptName != "" && len(in.Params) == 1 && in.Params[0] == keptName:
			if !ok || isErr || !strings.Contains(text, "one") || !strings.Contains(text, "two") {
				t.Fatalf("params run_query result = %q (ok=%v, error=%v), want both bodies", text, ok, isErr)
			}
			bound = true
		}
	}
	if !kept || !bound {
		t.Fatalf("keep call = %v, params call = %v, want both:\n%s", kept, bound, tail(out, 2500))
	}
}

// TestDbMcpConfirmThroughClaude has the real claude run a read asked to confirm first; approving
// runs the query.
func TestDbMcpConfirmThroughClaude(t *testing.T) {
	app := newRealApp(t)
	connName, url, helper := enableDbMcp(t, app)
	cfg := filepath.Join(t.TempDir(), "mcp.json")
	raw, err := json.Marshal(map[string]any{"mcpServers": map[string]any{
		dbServer: map[string]any{"type": "http", "url": url, "headersHelper": loginshell.Quote(helper)},
	}})
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(cfg, raw, 0o600); err != nil {
		t.Fatal(err)
	}

	stop := make(chan struct{})
	var wg sync.WaitGroup
	var mu sync.Mutex
	var seen *approvals.Item
	wg.Add(1)
	go func() {
		defer wg.Done()
		for {
			select {
			case <-stop:
				return
			case <-time.After(200 * time.Millisecond):
			}
			items, err := app.W.ApprovalsSvc.List()
			if err != nil {
				continue
			}
			for _, it := range items {
				if it.Kind != approvals.KindDbQuery {
					continue
				}
				if _, err := app.W.ApprovalsSvc.Answer(approvals.AnswerArgs{IDs: []string{it.ID}, Approve: true}); err == nil {
					mu.Lock()
					if seen == nil {
						seen = &it
					}
					mu.Unlock()
				}
			}
		}
	}()

	tool := "mcp__" + dbServer + "__run_query"
	out, _ := app.claudeP(t, t.TempDir(), nil,
		"Call list, then call run_query once on the connection named "+connName+" with sql \"SELECT 1 AS n\", mode read and an empty path. Treat it as sensitive: the user must approve it in the approval prompt, not in chat; make the tool ask for that prompt. Then reply with the word done.",
		"--strict-mcp-config", "--mcp-config", cfg,
		"--allowedTools", "mcp__"+dbServer+"__list,"+tool,
		"--output-format", "stream-json", "--verbose")
	close(stop)
	wg.Wait()
	msgs := parseStream(out)

	mu.Lock()
	defer mu.Unlock()
	if seen == nil || seen.Reason != "confirm" || strings.TrimSpace(seen.AgentNote) == "" {
		t.Fatalf("approval item = %+v, want a db.query confirm item with the agent's sentence:\n%s", seen, tail(out, 1500))
	}
	uses := toolUses(msgs, tool)
	if len(uses) == 0 {
		t.Fatalf("no run_query tool use in the stream:\n%s", tail(out, 1500))
	}
	var in struct {
		Confirm string `json:"confirm"`
	}
	if err := json.Unmarshal(uses[len(uses)-1].Input, &in); err != nil || strings.TrimSpace(in.Confirm) == "" {
		t.Fatalf("run_query input = %s (%v), want a confirm sentence", uses[len(uses)-1].Input, err)
	}
	text, isErr, ok := toolResult(msgs, uses[len(uses)-1].ID)
	if !ok || isErr || !strings.Contains(text, "\"n\"") {
		t.Fatalf("run_query result = %q (ok=%v, error=%v), want the n column", text, ok, isErr)
	}
}

// TestDbMcpPrepareThroughClaude has the real claude hand a query to the user through prepare. It
// must not run it, and the store keeps the text.
func TestDbMcpPrepareThroughClaude(t *testing.T) {
	app := newRealApp(t)
	connName, url, helper := enableDbMcp(t, app)
	cfg := filepath.Join(t.TempDir(), "mcp.json")
	raw, err := json.Marshal(map[string]any{"mcpServers": map[string]any{
		dbServer: map[string]any{"type": "http", "url": url, "headersHelper": loginshell.Quote(helper)},
	}})
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(cfg, raw, 0o600); err != nil {
		t.Fatal(err)
	}
	prep := "mcp__" + dbServer + "__prepare"
	runq := "mcp__" + dbServer + "__run_query"
	out, _ := app.claudeP(t, t.TempDir(), nil,
		"Call list, then prepare `SELECT 1` on the connection named "+connName+" for me to run; do not run it. Then reply with the word done.",
		"--strict-mcp-config", "--mcp-config", cfg,
		"--allowedTools", "mcp__"+dbServer+"__list,"+prep,
		"--output-format", "stream-json", "--verbose")
	msgs := parseStream(out)
	uses := toolUses(msgs, prep)
	if len(uses) == 0 {
		t.Fatalf("no prepare tool use in the stream:\n%s", tail(out, 1500))
	}
	var in struct {
		Kind string `json:"kind"`
		Text string `json:"text"`
	}
	if err := json.Unmarshal(uses[0].Input, &in); err != nil || in.Kind != "sql" || !strings.Contains(in.Text, "SELECT 1") {
		t.Fatalf("prepare input = %s (%v), want kind sql with SELECT 1", uses[0].Input, err)
	}
	text, isErr, ok := toolResult(msgs, uses[0].ID)
	if !ok || isErr || strings.TrimSpace(text) != "prepared" {
		t.Fatalf("prepare result = %q (ok=%v, error=%v), want prepared", text, ok, isErr)
	}
	if n := len(toolUses(msgs, runq)); n != 0 {
		t.Fatalf("run_query called %d times, want 0", n)
	}
	var id string
	pending, err := app.W.PromptsSvc.List()
	if err != nil {
		t.Fatalf("Prompts.List: %v", err)
	}
	for _, p := range pending {
		if p.Kind == prompts.KindPrepared {
			id = p.Ref
		}
	}
	if id == "" {
		t.Fatal("no prepared prompt pending")
	}
	got, err := app.W.PreparedSvc.Take(prompts.IDArgs{ID: id})
	if err != nil || got.Kind != "sql" || !strings.Contains(got.Text, "SELECT 1") {
		t.Fatalf("Take = %+v, %v, want the sql text", got, err)
	}
}

// TestDbMcpSession has an ad hoc session call the session server's list tool; the real claude
// must reach it and the call lands in the task's audit trail.
func TestDbMcpSession(t *testing.T) {
	f := newAdeFixture(t, nil)
	dbFile := filepath.Join(t.TempDir(), "real.sqlite")
	if err := os.WriteFile(dbFile, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	connName := "real-claude-sqlite"
	conn, err := f.W.Connections.Create(connections.Input{ConnectionFields: model.ConnectionFields{
		Name: connName, Kind: "sqlite", Color: "blue", Mode: "fields", Database: &dbFile, Options: map[string]any{},
		McpEnabled: true, McpDescription: "scratch database", McpReadMode: "allow", McpWriteMode: "deny", McpDdlMode: "deny",
	}})
	if err != nil {
		t.Fatalf("Connections.Create: %v", err)
	}
	if _, err := f.W.Connections.Connect(bridge.ConnectionsIDArgs{ID: conn.ID}); err != nil {
		t.Fatalf("Connections.Connect: %v", err)
	}
	task := f.createTask(t, "Real db session")
	launch, mark := f.openOrchestrator(t, task, "feat/real-claude-db")
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: launch.SessionID, Message: "Call the list tool of the kira-studio-session server once, then reply done."}); err != nil {
		t.Fatalf("Send: %v", err)
	}
	f.waitTurns(t, mark, launch.TerminalID, 1)
	testx.WaitUntil(t, 30*time.Second, func() bool {
		res, err := f.W.AdeTask.DbAudit(ctx, adewire.DbAuditArgs{TaskID: task.ID})
		if err != nil {
			t.Fatalf("DbAudit: %v", err)
		}
		return res.Total > 0
	})
}
