package adeflow_test

import (
	"context"
	"database/sql"
	"io"
	"net"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// proxyStatus POSTs an MCP initialize through endpoint and returns the status; a refused
// connection is -1.
func proxyStatus(endpoint, token string) int {
	code, err := tryPost(endpoint, token)
	if err != nil {
		return -1
	}
	return code
}

// bearerOf is the token in an MCP config entry.
func bearerOf(e sessionEntry) string {
	return strings.TrimPrefix(e.Headers["Authorization"], "Bearer ")
}

func grantRows(t *testing.T, app *flowharness.App) int {
	t.Helper()
	var n int
	if err := app.DB().QueryRow(`SELECT COUNT(*) FROM runner_grants`).Scan(&n); err != nil {
		t.Fatal(err)
	}
	return n
}

// An agent on the runner reaches Kira's MCP through the runner's proxy: the token it was given
// still works after a desktop restart, calls fail with 503 while the desktop is down, and the
// grant ends with the session.
func TestAgentMCPSurvivesRestart(t *testing.T) {
	flag := holdDir(t)
	app := flowharness.New(t, flowharness.WithRunner(), flowharness.WithTrackerGrace(time.Second))
	claude(app, map[string][]fakeagent.Action{"*": {{WaitFile: flag("agent")}, {Name: "done"}}})
	releaseHolds(t, flag, "agent")
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})
	task := createTask(t, app, "Fix login", rec.ID)
	br, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: branchOf(t, board(t, app), task.ID, rec.ID).ID, Name: "feat/api-mcp"})
	if err != nil {
		t.Fatal(err)
	}
	launch, err := app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, app, launch)
	waitSession(t, app, launch.SessionID, "running")

	cfgPath := filepath.Join(app.FakeDir, "api-1.mcp0")
	testx.WaitUntil(t, waitFor, func() bool { _, err := os.Stat(cfgPath); return err == nil })
	raw, err := os.ReadFile(cfgPath)
	if err != nil {
		t.Fatal(err)
	}
	agent, ok := mcpEntry(t, string(raw), agentmcp.ServerName)
	if !ok {
		t.Fatalf("no %q server in %s", agentmcp.ServerName, raw)
	}
	db, ok := mcpEntry(t, string(raw), dbSrvName)
	if !ok {
		t.Fatalf("no %q server in %s", dbSrvName, raw)
	}
	// Both endpoints are the runner's proxy ports, not the desktop's own listeners.
	for name, e := range map[string]sessionEntry{"agent": agent, "db": db} {
		u, err := url.Parse(e.URL)
		if err != nil {
			t.Fatal(err)
		}
		if own := app.W.AdeBoard.MCPPort(); u.Port() == strconv.Itoa(own) || u.Port() == strconv.Itoa(app.W.DbMcpSessions.Port()) {
			t.Fatalf("%s endpoint %s is a desktop listener, want the runner proxy", name, e.URL)
		}
		if code := proxyStatus(e.URL, bearerOf(e)); code != http.StatusOK {
			t.Fatalf("%s initialize through the proxy = %d, want 200", name, code)
		}
		if code := proxyStatus(e.URL, bearerOf(e)+"x"); code != http.StatusUnauthorized {
			t.Fatalf("%s wrong token = %d, want 401", name, code)
		}
	}
	// A decision hook (Stop) with no desktop answer path fails open at once, as does a permission
	// request the desktop does not allow: never a deny.
	envRaw, err := os.ReadFile(filepath.Join(app.FakeDir, "api-1.env"))
	if err != nil {
		t.Fatal(err)
	}
	env := envOf(t, string(envRaw))
	started := time.Now()
	body := postDecision(t, env["KIRA_AGENT_HOOK_SOCKET"], env["KIRA_AGENT_HOOK_TOKEN"], launch.TerminalID,
		`{"hook_event_name":"Stop","session_id":"s1"}`)
	if strings.TrimSpace(body) != "{}" || time.Since(started) > 10*time.Second {
		t.Fatalf("decision hook answered %q after %v, want a prompt {}", body, time.Since(started))
	}
	body = postDecision(t, env["KIRA_AGENT_HOOK_SOCKET"], env["KIRA_AGENT_HOOK_TOKEN"], launch.TerminalID,
		`{"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"Bash"}`)
	if strings.TrimSpace(body) != "{}" {
		t.Fatalf("permission request answered %q, want {}", body)
	}
	if n := grantRows(t, app); n == 0 {
		t.Fatal("no persisted grant for the runner agent")
	}

	app.RestartAfter(func(*sql.DB) {
		for _, e := range []sessionEntry{agent, db} {
			if code := proxyStatus(e.URL, bearerOf(e)); code != http.StatusServiceUnavailable {
				t.Fatalf("%s while the desktop is down = %d, want 503 (%s)", e.URL, code, daemon.OfflineBody)
			}
		}
	})
	if s := sessionByID(t, app, launch.SessionID); s.State != "running" {
		t.Fatalf("after restart session = %+v, want running", s)
	}
	for _, e := range []sessionEntry{agent, db} {
		testx.WaitUntil(t, waitFor, func() bool { return proxyStatus(e.URL, bearerOf(e)) == http.StatusOK })
		if code := proxyStatus(e.URL, bearerOf(e)+"x"); code != http.StatusUnauthorized {
			t.Fatalf("%s wrong token after restart = %d, want 401", e.URL, code)
		}
	}

	if err := os.WriteFile(flag("agent"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, launch.SessionID, "stopped")
	testx.WaitUntil(t, waitFor, func() bool { return grantRows(t, app) == 0 })
	for _, e := range []sessionEntry{agent, db} {
		// 401 from a server that still runs, 503 from one that closed with its last grant.
		if code := proxyStatus(e.URL, bearerOf(e)); code != http.StatusUnauthorized && code != http.StatusServiceUnavailable {
			t.Fatalf("released token on %s = %d, want 401 or 503", e.URL, code)
		}
	}
}

// postDecision posts a hook to the runner's relay and returns the body the agent would get.
func postDecision(t *testing.T, sock, token, terminalID, hook string) string {
	t.Helper()
	cl := &http.Client{Transport: &http.Transport{DialContext: func(ctx context.Context, _, _ string) (net.Conn, error) {
		return (&net.Dialer{}).DialContext(ctx, "unix", sock)
	}}}
	req, err := http.NewRequest(http.MethodPost, "http://kira/hook", strings.NewReader(hook))
	if err != nil {
		t.Fatal(err)
	}
	req.Header.Set("Authorization", "Bearer "+token)
	req.Header.Set("X-Kira-Terminal", terminalID)
	resp, err := cl.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer resp.Body.Close()
	b, _ := io.ReadAll(resp.Body)
	return string(b)
}
