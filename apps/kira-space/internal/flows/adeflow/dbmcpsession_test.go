package adeflow_test

import (
	"database/sql"
	"encoding/json"
	"net/http"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"
	_ "modernc.org/sqlite"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/mcpauth"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Studio tools in agent sessions: each launch gets a session-scoped server; its token works only
// there.

const dbSrvName = "kira-studio-session"

var dbURLRe = regexp.MustCompile(`"url":"([^"]+)"`)

func mcpEntry(t *testing.T, raw, name string) (sessionEntry, bool) {
	t.Helper()
	var doc struct {
		Servers map[string]sessionEntry `json:"mcpServers"`
	}
	if err := json.Unmarshal([]byte(raw), &doc); err != nil {
		t.Fatalf("mcp config %q: %v", raw, err)
	}
	e, ok := doc.Servers[name]
	return e, ok
}

// postStatus POSTs an MCP initialize with the bearer token and returns the HTTP status.
func postStatus(t *testing.T, url, token string) int {
	t.Helper()
	got, err := tryPost(url, token)
	if err != nil {
		t.Fatalf("POST %s: %v", url, err)
	}
	return got
}

func tryPost(url, token string) (int, error) {
	body := `{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"flow","version":"1"}}}`
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, url, strings.NewReader(body))
	if err != nil {
		return 0, err
	}
	req.Header.Set("Authorization", "Bearer "+token)
	req.Header.Set("Content-Type", "application/json")
	req.Header.Set("Accept", "application/json, text/event-stream")
	res, err := http.DefaultClient.Do(req)
	if err != nil {
		return 0, err
	}
	_ = res.Body.Close()
	return res.StatusCode, nil
}

var cfgFlag = regexp.MustCompile(`'?--mcp-config'?\s+'?([^'\s]+)'?`)

func mcpConfigPath(t *testing.T, command string) string {
	t.Helper()
	m := cfgFlag.FindStringSubmatch(command)
	if m == nil {
		t.Fatalf("no --mcp-config in %q", command)
	}
	return m[1]
}

func TestDbMcpSession(t *testing.T) {
	hold := filepath.Join(t.TempDir(), "hold")
	app := flowharness.New(t, flowharness.WithTrackerGrace(time.Second))
	dbPath := filepath.Join(t.TempDir(), "step.db")
	db, err := sql.Open("sqlite", dbPath)
	if err != nil {
		t.Fatal(err)
	}
	for _, stmt := range []string{"create table notes (id integer primary key, body text)", "insert into notes (body) values ('one')"} {
		if _, err := db.Exec(stmt); err != nil {
			t.Fatal(err)
		}
	}
	db.Close()
	dbPtr := dbPath
	conn, err := app.W.Connections.Create(connections.Input{ConnectionFields: model.ConnectionFields{
		Name: "step db", Kind: "sqlite", Color: "teal", Mode: "fields", Database: &dbPtr, Options: map[string]any{},
		McpEnabled: true, McpDescription: "scratch", McpReadMode: "allow", McpWriteMode: "prompt", McpDdlMode: "deny",
	}})
	if err != nil {
		t.Fatal(err)
	}
	claude(app, map[string][]fakeagent.Action{"*": {{WaitFile: hold}}})
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})

	if app.W.DbMcp.Status().Running {
		t.Fatal("Studio MCP server runs without the switch")
	}
	task := createTask(t, app, "Session task", rec.ID)
	launch := app.LaunchAgentOn(t, task.ID, rec.ID, "feat/api-db")
	if app.W.DbMcp.Status().Running {
		t.Fatal("a session grant started the external server")
	}

	// The launch config token works only on the session server.
	cfgPath := mcpConfigPath(t, launch.Command)
	cfgRaw, err := os.ReadFile(cfgPath)
	if err != nil {
		t.Fatal(err)
	}
	e, ok := mcpEntry(t, string(cfgRaw), dbSrvName)
	if !ok || e.Type != "http" || e.Headers["Authorization"] == "" {
		t.Fatalf("launch config %s has no usable %s entry", cfgPath, dbSrvName)
	}
	token := strings.TrimPrefix(e.Headers["Authorization"], "Bearer ")
	if strings.Contains(launch.Command, token) {
		t.Fatal("session token leaked into the launch command")
	}
	st, err := app.W.DbMcp.SetEnabled(bridge.DbMcpSetEnabledArgs{Enabled: true})
	if err != nil || !st.Running {
		t.Fatalf("SetEnabled = %+v, %v", st, err)
	}
	m := dbURLRe.FindStringSubmatch(st.Command)
	if m == nil || m[1] == e.URL {
		t.Fatalf("external url %v vs session url %s, want two different servers", m, e.URL)
	}
	helper, ok, err := mcpauth.LoadHelperToken(mcpauth.HelperTokenPathNamed(app.SpaceHome, "mcp-db"))
	if err != nil || !ok {
		t.Fatalf("helper token: %v %v", ok, err)
	}
	if got := postStatus(t, e.URL, token); got != http.StatusOK {
		t.Fatalf("session token on the session server = %d, want 200", got)
	}
	if got := postStatus(t, e.URL, helper); got != http.StatusUnauthorized {
		t.Fatalf("external token on the session server = %d, want 401", got)
	}
	if got := postStatus(t, m[1], token); got != http.StatusUnauthorized {
		t.Fatalf("session token on the external server = %d, want 401", got)
	}
	if got := postStatus(t, m[1], helper); got != http.StatusOK {
		t.Fatalf("external token on the external server = %d, want 200", got)
	}

	// A write parks for approval; the external server going off leaves it, session end abandons it.
	app.OpenLaunch(t, launch)
	waitSession(t, app, launch.SessionID, "running")
	sess := sessionClient(t, e)
	defer sess.Close()
	call := make(chan *mcp.CallToolResult, 1)
	go func() {
		res, _ := sess.CallTool(ctx, &mcp.CallToolParams{Name: "run_query", Arguments: map[string]any{"connectionId": conn.ID, "sql": "insert into notes (body) values ('x')", "path": "", "mode": "write"}})
		call <- res
	}()
	testx.WaitUntil(t, waitFor, func() bool {
		items, _ := app.W.ApprovalsSvc.List()
		return len(items) == 1
	})
	if _, err := app.W.DbMcp.SetEnabled(bridge.DbMcpSetEnabledArgs{Enabled: false}); err != nil {
		t.Fatal(err)
	}
	if items, _ := app.W.ApprovalsSvc.List(); len(items) != 1 {
		t.Fatalf("queue = %d items after the switch went off, want the session's request kept", len(items))
	}
	if err := os.WriteFile(hold, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, launch.SessionID, "stopped")
	select {
	case res := <-call:
		if res != nil && !res.IsError {
			t.Fatalf("parked write returned %+v after the session ended", res)
		}
	case <-time.After(waitFor):
		t.Fatal("parked write still waiting after the session ended")
	}
	if items, _ := app.W.ApprovalsSvc.List(); len(items) != 0 {
		t.Fatalf("queue = %d items after release, want none", len(items))
	}
	if got, err := tryPost(e.URL, token); err == nil && got != http.StatusUnauthorized {
		t.Fatalf("released session token = %d, want 401 or a closed server", got)
	}
}
