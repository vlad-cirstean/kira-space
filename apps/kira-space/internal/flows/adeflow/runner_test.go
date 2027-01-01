package adeflow_test

import (
	"context"
	"database/sql"
	"encoding/base64"
	"encoding/json"
	"net"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/harness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

func envOf(t *testing.T, raw string) map[string]string {
	t.Helper()
	out := map[string]string{}
	for _, l := range strings.Split(raw, "\n") {
		if l == "" {
			continue
		}
		kv, err := strconv.Unquote(l)
		if err != nil {
			t.Fatalf("env line %q: %v", l, err)
		}
		k, v, _ := strings.Cut(kv, "=")
		out[k] = v
	}
	return out
}

func postHook(t *testing.T, sock, token, terminalID, body string) {
	t.Helper()
	cl := &http.Client{Transport: &http.Transport{DialContext: func(ctx context.Context, _, _ string) (net.Conn, error) {
		return (&net.Dialer{}).DialContext(ctx, "unix", sock)
	}}}
	req, err := http.NewRequest(http.MethodPost, "http://kira/hook", strings.NewReader(body))
	if err != nil {
		t.Fatal(err)
	}
	req.Header.Set("Authorization", "Bearer "+token)
	req.Header.Set("X-Kira-Terminal", terminalID)
	resp, err := cl.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	_ = resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		t.Fatalf("hook post = %d, want 200", resp.StatusCode)
	}
}

// agentEvents counts the hook events the app emitted for a terminal, by kind.
func agentEvents(t *testing.T, app *wireapp.App, terminalID string) []harness.EventKind {
	t.Helper()
	var out []harness.EventKind
	for _, e := range app.Events.Since(0, bridge.ChannelAgentEvent) {
		var ev harness.AgentEvent
		e.Decode(t, &ev)
		if ev.TerminalID == terminalID {
			out = append(out, ev.Event)
		}
	}
	return out
}

// An agent on the runner outlives a quit: its record stays running, the next start reattaches it,
// hooks fired while the desktop was down reach it once, and its exit settles the record.
func TestAgentSurvivesRestart(t *testing.T) {
	flag := holdDir(t)
	app := wireapp.New(t, wireapp.WithRunner(), wireapp.WithTrackerGrace(time.Second))
	claude(app, map[string][]fakeagent.Action{"*": {{WaitFile: flag("agent")}, {Name: "done"}}})
	releaseHolds(t, flag, "agent")
	repo, _ := app.CloneWithMain(filepath.Join(app.Work, "api"))
	rec := app.ImportRepo(t, repo.Dir)
	task := createTask(t, app, "Fix login", rec.ID)
	br, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: branchOf(t, board(t, app), task.ID, rec.ID).ID, Name: "feat/api-runner"})
	if err != nil {
		t.Fatal(err)
	}
	launch, err := app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, app, launch)
	waitSession(t, app, launch.SessionID, "running")

	// The agent reports to the runner's relay, not the desktop's listener.
	var env map[string]string
	testx.WaitUntil(t, waitFor, func() bool {
		raw, _ := os.ReadFile(filepath.Join(app.FakeDir, "api-1.env"))
		env = envOf(t, string(raw))
		return env["KIRA_AGENT_HOOK_SOCKET"] != ""
	})
	sock, token := env["KIRA_AGENT_HOOK_SOCKET"], env["KIRA_AGENT_HOOK_TOKEN"]
	if !strings.HasPrefix(sock, filepath.Join(app.Root, "runner")) {
		t.Fatalf("hook socket = %q, want the runner's hooks.sock", sock)
	}
	postHook(t, sock, token, launch.TerminalID, `{"hook_event_name":"UserPromptSubmit","session_id":"s1"}`)
	testx.WaitUntil(t, waitFor, func() bool { return len(agentEvents(t, app, launch.TerminalID)) == 1 })

	// Quit: the record stays running and unflagged; a hook fired while the app is down is
	// journaled.
	app.RestartAfter(func(db *sql.DB) {
		var state string
		var restore int
		if err := db.QueryRow(`SELECT state, restore_pending FROM ade_sessions WHERE id = ?`, launch.SessionID).Scan(&state, &restore); err != nil {
			t.Fatal(err)
		}
		if state != "running" || restore != 0 {
			t.Fatalf("after quit the record is %q restore=%d, want running and unflagged", state, restore)
		}
		if raw, _ := os.ReadFile(filepath.Join(app.FakeDir, "api-1.pid")); syscall.Kill(atoi(t, string(raw)), 0) != nil {
			t.Fatal("the agent died with the quit")
		}
		postHook(t, sock, token, launch.TerminalID, `{"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Bash","tool_use_id":"t1"}`)
	})
	if s := sessionByID(t, app, launch.SessionID); s.State != "running" || s.TerminalID != launch.TerminalID {
		t.Fatalf("after restart session = %+v, want running on its terminal", s)
	}
	testx.WaitUntil(t, waitFor, func() bool { return len(agentEvents(t, app, launch.TerminalID)) == 2 })
	postHook(t, sock, token, launch.TerminalID, `{"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Bash","tool_use_id":"t1"}`)
	testx.WaitUntil(t, waitFor, func() bool { return len(agentEvents(t, app, launch.TerminalID)) == 3 })
	time.Sleep(300 * time.Millisecond) // a replayed duplicate would land by now
	got := agentEvents(t, app, launch.TerminalID)
	if want := []harness.EventKind{harness.EventPrompt, harness.EventToolStart, harness.EventToolEnd}; !equalKinds(got, want) {
		t.Fatalf("agent events = %v, want %v, each once", got, want)
	}

	// The reattached terminal has no window until one claims it: its output is held, and the claim
	// replays it. A second claim is refused. Input after the claim echoes into that window.
	typed := func(text string) {
		t.Helper()
		if err := app.W.Terminal.Write(terminal.WriteArgs{TerminalID: launch.TerminalID, Data: base64.StdEncoding.EncodeToString([]byte(text))}); err != nil {
			t.Fatal(err)
		}
	}
	typed("held-input")
	testx.WaitUntil(t, waitFor, func() bool {
		state, err := app.Test.Terminal(ctx, testseam.TerminalArgs{TerminalID: launch.TerminalID})
		return err == nil && strings.Contains(string(state.Held), "held-input")
	})
	claimed, err := app.W.Terminal.Claim(terminal.AdoptArgs{TerminalID: launch.TerminalID, WindowKey: sessionWindow})
	if err != nil {
		t.Fatalf("Claim reattached terminal: %v", err)
	}
	if raw, _ := base64.StdEncoding.DecodeString(claimed.Data); !strings.Contains(string(raw), "held-input") {
		t.Fatalf("claim replayed %q, want the echo held before it", raw)
	}
	app.Contract(t, "agent-claim", "TerminalService.Claim", claimed)
	if _, err := app.W.Terminal.Claim(terminal.AdoptArgs{TerminalID: launch.TerminalID, WindowKey: "other"}); errCode(err) != "E_CONTRACT" {
		t.Fatalf("second Claim = %v, want E_CONTRACT", err)
	}
	typed("claimed-input")
	testx.WaitUntil(t, waitFor, func() bool {
		return strings.Contains(outputSince(t, app, 0, sessionWindow, launch.TerminalID), "claimed-input")
	})

	// The agent finishing settles the record through the reattached session.
	if err := os.WriteFile(flag("agent"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, launch.SessionID, "stopped")
}

// An app update starts a newer runner next to the old one; the old daemon keeps the agent. The
// agent's hooks still run (the shim outlives the desktop), the reattached terminal repaints its
// held output, and its first resize makes the agent redraw.
func TestAgentSurvivesUpdate(t *testing.T) {
	flag := holdDir(t)
	winch := flag("winch.log")
	marker := flag("marker")
	if err := os.WriteFile(marker, []byte("before-update\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	app := wireapp.New(t, wireapp.WithRunner(), wireapp.WithTrackerGrace(time.Second))
	// The WINCH watcher runs in the agent's process group and logs the PTY size on each redraw.
	watcher := "( trap 'stty size </dev/tty >> " + winch + "' WINCH; while [ ! -e " + flag("agent") + " ]; do sleep 0.1; done ) >/dev/null 2>&1 </dev/null &"
	claude(app, map[string][]fakeagent.Action{"*": {{Sh: watcher, Emit: marker, WaitFile: flag("agent")}, {Name: "done"}}})
	releaseHolds(t, flag, "agent")
	repo, _ := app.CloneWithMain(filepath.Join(app.Work, "api"))
	rec := app.ImportRepo(t, repo.Dir)
	task := createTask(t, app, "Fix login", rec.ID)
	br, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: branchOf(t, board(t, app), task.ID, rec.ID).ID, Name: "feat/api-update"})
	if err != nil {
		t.Fatal(err)
	}
	launch, err := app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, app, launch)
	waitSession(t, app, launch.SessionID, "running")
	testx.WaitUntil(t, waitFor, func() bool {
		return strings.Contains(outputSince(t, app, 0, sessionWindow, launch.TerminalID), "before-update")
	})
	resize := func() {
		t.Helper()
		if err := app.W.Terminal.Resize(terminal.ResizeArgs{TerminalID: launch.TerminalID, Cols: 100, Rows: 30}); err != nil {
			t.Fatal(err)
		}
	}
	winches := func() int {
		raw, _ := os.ReadFile(winch)
		return strings.Count(string(raw), "\n")
	}
	var env map[string]string
	testx.WaitUntil(t, waitFor, func() bool {
		raw, _ := os.ReadFile(filepath.Join(app.FakeDir, "api-1.env"))
		env = envOf(t, string(raw))
		return env["KIRA_AGENT_HOOK_SOCKET"] != ""
	})
	env["KIRA_TERMINAL_ID"] = launch.TerminalID
	oldDir := app.RunnerDirOf("flow")

	app.UpdateAfter(t, "flow-next", func(*sql.DB) {
		if raw, _ := os.ReadFile(filepath.Join(app.FakeDir, "api-1.pid")); syscall.Kill(atoi(t, string(raw)), 0) != nil {
			t.Fatal("the agent died with the quit")
		}
		if pid := daemonPid(t, oldDir); syscall.Kill(pid, 0) != nil {
			t.Fatalf("the old daemon (pid %d) died with the quit", pid)
		}
	})
	testx.WaitUntil(t, waitFor, func() bool {
		_, err := os.Stat(filepath.Join(app.RunnerDirOf("flow-next"), "state.json"))
		return err == nil
	})
	var ver string
	var verErr error
	app.ReadDB(func(db *sql.DB) {
		verErr = db.QueryRow(`SELECT runner_ver FROM runner_sessions WHERE session_id = ?`, launch.TerminalID).Scan(&ver)
	})
	if verErr != nil || ver != "flow" {
		t.Fatalf("runner_sessions version = %q (%v), want the old daemon's flow", ver, verErr)
	}
	if s := sessionByID(t, app, launch.SessionID); s.State != "running" || s.TerminalID != launch.TerminalID {
		t.Fatalf("after the update session = %+v, want running on its terminal", s)
	}

	// The hook runs the real shim of the hook settings the agent started with.
	raw, err := os.ReadFile(filepath.Join(app.FakeDir, "api-1.settings"))
	if err != nil {
		t.Fatal(err)
	}
	var doc struct {
		Hooks map[string][]struct {
			Hooks []struct {
				Command string `json:"command"`
			} `json:"hooks"`
		} `json:"hooks"`
	}
	if err := json.Unmarshal(raw, &doc); err != nil || len(doc.Hooks["PreToolUse"]) == 0 {
		t.Fatalf("agent settings %q: %v", raw, err)
	}
	cmd := exec.Command("sh", "-c", doc.Hooks["PreToolUse"][0].Hooks[0].Command)
	cmd.Env = os.Environ()
	for k, v := range env {
		cmd.Env = append(cmd.Env, k+"="+v)
	}
	cmd.Stdin = strings.NewReader(`{"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Bash","tool_use_id":"t1"}`)
	if out, err := cmd.CombinedOutput(); err != nil {
		t.Fatalf("hook command: %v\n%s", err, out)
	}
	testx.WaitUntil(t, waitFor, func() bool { return len(agentEvents(t, app, launch.TerminalID)) == 1 })
	time.Sleep(300 * time.Millisecond)
	if got := agentEvents(t, app, launch.TerminalID); !equalKinds(got, []harness.EventKind{harness.EventToolStart}) {
		t.Fatalf("agent events = %v, want the shim's tool start once", got)
	}

	// The claim replays the output the old desktop had already shown.
	claimed, err := app.W.Terminal.Claim(terminal.AdoptArgs{TerminalID: launch.TerminalID, WindowKey: sessionWindow})
	if err != nil {
		t.Fatalf("Claim reattached terminal: %v", err)
	}
	if raw, _ := base64.StdEncoding.DecodeString(claimed.Data); !strings.Contains(string(raw), "before-update") {
		t.Fatalf("claim replayed %q, want the output from before the update", raw)
	}

	// The PTY keeps its size across the quit, so only the width nudge raises SIGWINCH.
	base := winches()
	resize()
	testx.WaitUntil(t, waitFor, func() bool { return winches() > base })

	if err := os.WriteFile(flag("agent"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, launch.SessionID, "stopped")
	testx.WaitUntil(t, waitFor, func() bool {
		var n int
		var err error
		app.ReadDB(func(db *sql.DB) {
			err = db.QueryRow(`SELECT COUNT(*) FROM runner_sessions WHERE session_id = ?`, launch.TerminalID).Scan(&n)
		})
		return err == nil && n == 0
	})
}

func daemonPid(t *testing.T, dir string) int {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join(dir, "state.json"))
	if err != nil {
		t.Fatal(err)
	}
	var doc struct {
		Pid int `json:"pid"`
	}
	if err := json.Unmarshal(raw, &doc); err != nil {
		t.Fatal(err)
	}
	return doc.Pid
}

func equalKinds(a, b []harness.EventKind) bool {
	if len(a) != len(b) {
		return false
	}
	for i := range a {
		if a[i] != b[i] {
			return false
		}
	}
	return true
}

func atoi(t *testing.T, s string) int {
	t.Helper()
	n, err := strconv.Atoi(strings.TrimSpace(s))
	if err != nil {
		t.Fatalf("pid %q: %v", s, err)
	}
	return n
}
