//go:build kiratest

// A test build listens on a free port, so the real block runs here beside a running app.

package main

import (
	"context"
	"database/sql"
	"fmt"
	"net/http"
	"path/filepath"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// A query that ends only when something stops it.
const endlessQuery = "with recursive c(x) as (select 1 union all select x+1 from c) select count(*) from c"

const killTask = "task-kill"

type bearer string

func (b bearer) RoundTrip(r *http.Request) (*http.Response, error) {
	r = r.Clone(r.Context())
	r.Header.Set("Authorization", string(b))
	return http.DefaultTransport.RoundTrip(r)
}

func connectMCP(t *testing.T, port int, authorization string) (*mcp.ClientSession, error) {
	t.Helper()
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	t.Cleanup(cancel)
	client := mcp.NewClient(&mcp.Implementation{Name: "kill-test", Version: "1"}, nil)
	session, err := client.Connect(ctx, &mcp.StreamableClientTransport{
		Endpoint:   fmt.Sprintf("http://127.0.0.1:%d/mcp", port),
		HTTPClient: &http.Client{Transport: bearer(authorization)},
	}, nil)
	if err == nil {
		t.Cleanup(func() { _ = session.Close() })
	}
	return session, err
}

func sqliteConnection(t *testing.T, r *running) string {
	t.Helper()
	path := filepath.Join(t.TempDir(), "kill.db")
	db, err := sql.Open("sqlite", path)
	if err != nil {
		t.Fatal(err)
	}
	execSQL(t, db, "create table notes (id integer primary key)")
	_ = db.Close()
	var made model.ConnectionSummary
	if err := r.call("ConnectionsService.Create", &made, connections.Input{ConnectionFields: model.ConnectionFields{
		Name: "notes", Kind: "sqlite", Color: "teal", Mode: "fields", Database: &path, Options: map[string]any{},
		McpEnabled: true, McpReadMode: "allow", McpWriteMode: "prompt", McpDdlMode: "deny",
	}}); err != nil {
		t.Fatalf("create the connection: %v\n%s", err, r.stderr)
	}
	return made.ID
}

func grant(t *testing.T, r *running, session string, runnerPort int) (door.Grant, int) {
	t.Helper()
	made, err := ask[door.Grant](r, "DoorSessions.Grant", door.SessionGrant{
		SessionID: session, TaskID: killTask, Cwd: t.TempDir(), RunnerPort: runnerPort,
	})
	if err != nil {
		t.Fatalf("grant %s: %v\n%s", session, err, r.stderr)
	}
	port, err := ask[door.SessionPort](r, "DoorSessions.Port", door.Empty{})
	if err != nil || port.Port == 0 {
		t.Fatalf("port: %d, %v", port.Port, err)
	}
	return made, port.Port
}

// ask calls one of the doors the core asks the program through.
func ask[R any](r *running, method string, args any) (R, error) {
	var result R
	err := r.call(method, &result, args)
	return result, err
}

// startRuns leaves a query running and a write waiting for an approval.
func startRuns(t *testing.T, r *running, session *mcp.ClientSession, connID string) {
	t.Helper()
	for mode, statement := range map[string]string{"read": endlessQuery, "write": "insert into notes values (1)"} {
		go func() {
			_, _ = session.CallTool(context.Background(), &mcp.CallToolParams{Name: "run_query", Arguments: map[string]any{
				"connectionId": connID, "sql": statement, "path": "", "mode": mode,
			}})
		}()
	}
	deadline := time.Now().Add(10 * time.Second)
	for running := 0; running < 2; {
		trail, err := ask[door.AuditTrail](r, "DoorAudit.ForTask", door.AuditQuery{TaskID: killTask, Limit: 10})
		if err != nil {
			t.Fatal(err)
		}
		running = 0
		for _, call := range trail.Calls {
			if call.Status == "running" {
				running++
			}
		}
		if time.Now().After(deadline) {
			t.Fatalf("no query and approval open: %+v\n%s", trail.Calls, r.stderr)
		}
		time.Sleep(20 * time.Millisecond)
	}
}

func TestKilledProgramIsTakenOver(t *testing.T) {
	home := t.TempDir()
	first := start(t, realBlockMode, false)
	if err := first.startHome(keyed(home)); err != nil {
		t.Fatalf("Start: %v\n%s", err, first.stderr)
	}
	connID := sqliteConnection(t, first)
	runner, port := grant(t, first, "runner-session", 54321)
	local, _ := grant(t, first, "local-session", 0)
	session, err := connectMCP(t, port, string(local.Headers["Authorization"]))
	if err != nil {
		t.Fatalf("connect: %v", err)
	}
	startRuns(t, first, session, connID)
	if err := first.cmd.Process.Kill(); err != nil {
		t.Fatal(err)
	}
	first.wait()

	next := start(t, realBlockMode, false)
	if err := next.startHome(keyed(home)); err != nil {
		t.Fatalf("Start after a kill: %v\n%s", err, next.stderr)
	}
	restored, err := ask[door.Restored](next, "DoorSessions.Restore", door.SessionRef{SessionID: "runner-session"})
	if err != nil || restored.GrantID == "" {
		t.Fatalf("restore the runner grant: %+v, %v", restored, err)
	}
	if lost, err := ask[door.Restored](next, "DoorSessions.Restore", door.SessionRef{SessionID: "local-session"}); err != nil || lost.GrantID != "" {
		t.Errorf("a local grant was restored: %+v, %v", lost, err)
	}
	newPort, err := ask[door.SessionPort](next, "DoorSessions.Port", door.Empty{})
	if err != nil || newPort.Port == 0 {
		t.Fatalf("port: %+v, %v", newPort, err)
	}
	if _, err := connectMCP(t, newPort.Port, string(runner.Headers["Authorization"])); err != nil {
		t.Errorf("the runner grant's token is refused: %v", err)
	}
	if _, err := connectMCP(t, newPort.Port, string(local.Headers["Authorization"])); err == nil {
		t.Error("the local grant's token is still accepted")
	}
	trail, err := ask[door.AuditTrail](next, "DoorAudit.ForTask", door.AuditQuery{TaskID: killTask, Limit: 10})
	if err != nil || trail.Total != 2 {
		t.Fatalf("audit: %+v, %v", trail, err)
	}
	for _, call := range trail.Calls {
		if call.Status == "running" {
			t.Errorf("a call of the killed program is still running: %s", call.Statement)
		}
	}
}

func TestStopDuringQuery(t *testing.T) {
	r := start(t, realBlockMode, false)
	if err := r.startHome(keyed(t.TempDir())); err != nil {
		t.Fatalf("Start: %v\n%s", err, r.stderr)
	}
	connID := sqliteConnection(t, r)
	local, port := grant(t, r, "local-session", 0)
	session, err := connectMCP(t, port, string(local.Headers["Authorization"]))
	if err != nil {
		t.Fatalf("connect: %v", err)
	}
	startRuns(t, r, session, connID)
	_ = r.conn.Close()
	if err := r.wait(); err != nil {
		t.Errorf("exit: %v\n%s", err, r.stderr)
	}
}
