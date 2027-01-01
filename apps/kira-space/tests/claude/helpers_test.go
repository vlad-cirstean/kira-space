package claude

import (
	"bufio"
	"bytes"
	"context"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"maps"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
)

var ctx = context.Background()

const (
	// testTimeout bounds one test's real claude work.
	testTimeout = 3 * time.Minute
	budget      = "0.30"
	costLimit   = 0.50
	// claudeModel is the model every real claude test runs on; check-conventions N24 forbids any
	// other model literal in this module.
	claudeModel = "sonnet"
	// preflightBudget covers one fully cold turn (0.15 USD on Sonnet, 1h cache writes).
	preflightBudget = "0.30"
	window          = "w-real"
)

type realApp struct {
	*wireapp.App
	Claude string
	tee    string
	// passed is the environment handed to the backend by name.
	passed map[string]string
}

func newRealApp(t *testing.T, trustDirs ...string) *realApp {
	return newRealAppWith(t, nil, trustDirs...)
}

func newRealAppWith(t *testing.T, opts []wireapp.Opt, trustDirs ...string) *realApp {
	t.Helper()
	found, err := exec.LookPath("claude")
	if err != nil {
		t.Skip("real claude tests: no claude on PATH")
	}
	real, err := filepath.EvalSymlinks(found)
	if err != nil {
		t.Fatal(err)
	}
	parentSession := os.Getenv("CLAUDE_CODE_SESSION_ID")
	if parentSession == "" {
		parentSession = os.Getenv("CLAUDE_CODE_REMOTE_SESSION_ID")
	}
	passed := passedEnv()
	env := make([]wireapp.Opt, 0, len(passed)+len(opts))
	for k, v := range passed {
		env = append(env, wireapp.WithEnv(k, v))
	}
	// A caller's WithEnv comes after, so it wins.
	app := wireapp.New(t, append(env, opts...)...)
	ra := &realApp{App: app, Claude: real, tee: filepath.Join(app.Root, "claude-tee.jsonl"), passed: passed}

	// Interactive launches exec the real binary directly.
	wrapper := filepath.Join(app.BinDir, "claude")
	if err := os.Remove(wrapper); err != nil {
		t.Fatal(err)
	}
	script := fmt.Sprintf(`#!/bin/bash
for a in "$@"; do
  if [ "$a" = "-p" ]; then
    set -o pipefail
    %q "$@" | tee -a %q
    exit "${PIPESTATUS[0]}"
  fi
done
exec %q "$@"
`, real, ra.tee, real)
	if err := os.WriteFile(wrapper, []byte(script), 0o755); err != nil {
		t.Fatal(err)
	}

	// The backend probed the harness's fake claude at start; it must see the wrapper.
	app.Restart()
	ra.seedClaudeJSON(t, trustDirs...)
	preflight(t, ra, parentSession)
	return ra
}

// seedClaudeJSON marks onboarding done and trusts each dir; without projects[dir] the TUI stops at
// the folder-trust dialog.
func (a *realApp) seedClaudeJSON(t *testing.T, dirs ...string) {
	t.Helper()
	path := filepath.Join(a.Home, ".claude.json")
	doc := map[string]any{}
	if raw, err := os.ReadFile(path); err == nil {
		_ = json.Unmarshal(raw, &doc)
	}
	doc["hasCompletedOnboarding"] = true
	doc["theme"] = "dark"
	projects, _ := doc["projects"].(map[string]any)
	if projects == nil {
		projects = map[string]any{}
	}
	for _, d := range dirs {
		if resolved, err := filepath.EvalSymlinks(d); err == nil {
			d = resolved
		}
		entry, _ := projects[d].(map[string]any)
		if entry == nil {
			entry = map[string]any{}
		}
		entry["hasTrustDialogAccepted"] = true
		projects[d] = entry
	}
	doc["projects"] = projects
	raw, err := json.Marshal(doc)
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, raw, 0o600); err != nil {
		t.Fatal(err)
	}
}

var (
	preflightOnce sync.Once
	preflightSkip string
	preflightFail string
)

func preflight(t *testing.T, a *realApp, parentSession string) {
	t.Helper()
	preflightOnce.Do(func() {
		out, errOut, err := a.run(t, a.Work, nil, "-p", "Reply: ok", "--model", claudeModel, "--max-budget-usd", preflightBudget, "--output-format", "json")
		if err != nil {
			preflightSkip = fmt.Sprintf("claude -p does not run under a temp HOME (see docs/DEV_ENVIRONMENT.md \"Real `claude` tests\"): %v\n%s", err, tail(errOut+out, 600))
			return
		}
		recordSpend(out)
		var res struct {
			SessionID  string                    `json:"session_id"`
			ModelUsage map[string]map[string]any `json:"modelUsage"`
			IsError    bool                      `json:"is_error"`
			Result     string                    `json:"result"`
		}
		if err := json.Unmarshal([]byte(out), &res); err != nil {
			preflightFail = fmt.Sprintf("preflight output is not JSON: %v\n%s", err, tail(out, 600))
			return
		}
		if res.IsError {
			preflightSkip = "claude -p reports an error under a temp HOME (auth?): " + tail(res.Result, 300)
			return
		}
		onModel := false
		for k := range res.ModelUsage {
			onModel = onModel || strings.Contains(k, claudeModel)
		}
		if !onModel {
			preflightFail = fmt.Sprintf("modelUsage has no %s key: %v", claudeModel, res.ModelUsage)
		}
		if parentSession != "" && res.SessionID == parentSession {
			preflightFail = "child session_id equals the parent agent session's: env leaked"
		}
	})
	if preflightSkip != "" {
		t.Skip(preflightSkip)
	}
	if preflightFail != "" {
		t.Fatal(preflightFail)
	}
}

func tail(s string, n int) string {
	s = strings.TrimSpace(s)
	if len(s) > n {
		return s[len(s)-n:]
	}
	return s
}

// passes reports whether the backend and claude -p take name from the test's environment. A parent
// agent session's own variables never pass: CLAUDE_CODE_CHILD_SESSION makes a TUI skip its
// transcript (CLI 2.1.330), so --resume finds no conversation.
func passes(name string) bool {
	switch name {
	case "CLAUDE_CODE_SESSION_ID", "CLAUDE_CODE_REMOTE_SESSION_ID", "CLAUDECODE", "CLAUDE_CODE_CHILD_SESSION":
		return false
	case "NODE_EXTRA_CA_CERTS", "SSL_CERT_FILE", "SSL_CERT_DIR":
		return true
	}
	return strings.HasPrefix(name, "ANTHROPIC_") || strings.HasPrefix(name, "CLAUDE_") ||
		strings.HasSuffix(name, "_PROXY") || strings.HasSuffix(name, "_proxy")
}

// passedEnv is what the backend gets from the test's environment over the app's home, by name.
// The values can be credentials: never log, compare or report them.
func passedEnv() map[string]string {
	out := map[string]string{}
	for _, e := range os.Environ() {
		if k, v, _ := strings.Cut(e, "="); passes(k) {
			out[k] = v
		}
	}
	out["ANTHROPIC_MODEL"] = claudeModel
	return out
}

// cliEnv is the environment of a claude process the test starts: the app's home, what the backend
// inherits, and the passed variables.
func (a *realApp) cliEnv() []string {
	env := a.Dirs.Env()
	for _, k := range []string{"TMPDIR", "LANG", "LC_ALL", "USER", "LOGNAME", "SHELL"} {
		if v, ok := os.LookupEnv(k); ok {
			env[k] = v
		}
	}
	maps.Copy(env, a.passed)
	out := make([]string, 0, len(env))
	for k, v := range env {
		out = append(out, k+"="+v)
	}
	return out
}

// setModel changes the model of later sessions and claude -p runs.
func (a *realApp) setModel(model string) {
	a.passed["ANTHROPIC_MODEL"] = model
	a.Setenv("ANTHROPIC_MODEL", model)
	a.Restart()
}

func (a *realApp) run(t *testing.T, dir string, extraEnv []string, args ...string) (stdout, stderr string, err error) {
	t.Helper()
	c, cancel := context.WithTimeout(ctx, testTimeout)
	defer cancel()
	cmd := exec.CommandContext(c, a.Claude, args...)
	cmd.Dir = dir
	cmd.Env = append(a.cliEnv(), extraEnv...)
	var so, se bytes.Buffer
	cmd.Stdout, cmd.Stderr = &so, &se
	err = cmd.Run()
	return so.String(), se.String(), err
}

func (a *realApp) claudeP(t *testing.T, dir string, extraEnv []string, prompt string, flags ...string) (stdout, stderr string) {
	t.Helper()
	args := append([]string{"-p", prompt, "--model", claudeModel, "--max-budget-usd", budget}, flags...)
	if !slices.Contains(flags, "--output-format") {
		args = append(args, "--output-format", "json")
	}
	out, errOut, err := a.run(t, dir, extraEnv, args...)
	if err != nil {
		t.Fatalf("claude -p failed: %v\nstdout: %s\nstderr: %s", err, tail(out, 1500), tail(errOut, 1500))
	}
	recordSpend(out)
	return out, errOut
}

var (
	spendMu sync.Mutex
	spent   float64
)

// recordSpend adds total_cost_usd of every result line in out to the total TestMain prints.
func recordSpend(out string) {
	var total float64
	for _, m := range parseStream(out) {
		if m.Type == "result" {
			total += m.TotalCostUSD
		}
	}
	spendMu.Lock()
	spent += total
	spendMu.Unlock()
}

// tokenUsage is the usage block of an assistant message.
type tokenUsage struct {
	In         int `json:"input_tokens"`
	Out        int `json:"output_tokens"`
	CacheRead  int `json:"cache_read_input_tokens"`
	CacheWrite int `json:"cache_creation_input_tokens"`
}

func (u tokenUsage) total() int { return u.In + u.Out + u.CacheRead + u.CacheWrite }

type streamMsg struct {
	Type         string  `json:"type"`
	Subtype      string  `json:"subtype"`
	SessionID    string  `json:"session_id"`
	Timestamp    string  `json:"timestamp"`
	IsError      bool    `json:"is_error"`
	Result       string  `json:"result"`
	TotalCostUSD float64 `json:"total_cost_usd"`
	// StateCostUSD is a transcript cost-state line: the session total so far.
	StateCostUSD float64 `json:"totalCostUSD"`
	Message      struct {
		ID      string          `json:"id"`
		Content json.RawMessage `json:"content"`
		Usage   tokenUsage      `json:"usage"`
	} `json:"message"`
}

type contentBlock struct {
	Type      string          `json:"type"`
	ID        string          `json:"id"`
	Name      string          `json:"name"`
	Text      string          `json:"text"`
	Input     json.RawMessage `json:"input"`
	ToolUseID string          `json:"tool_use_id"`
	Content   json.RawMessage `json:"content"`
	IsError   bool            `json:"is_error"`
}

func parseStream(raw string) []streamMsg {
	var out []streamMsg
	sc := bufio.NewScanner(strings.NewReader(raw))
	sc.Buffer(make([]byte, 1<<20), 16<<20)
	for sc.Scan() {
		var m streamMsg
		if json.Unmarshal(sc.Bytes(), &m) == nil && m.Type != "" {
			out = append(out, m)
		}
	}
	return out
}

func blocks(m streamMsg) []contentBlock {
	var bs []contentBlock
	_ = json.Unmarshal(m.Message.Content, &bs)
	return bs
}

func toolUses(msgs []streamMsg, name string) []contentBlock {
	var out []contentBlock
	for _, m := range msgs {
		if m.Type != "assistant" {
			continue
		}
		for _, b := range blocks(m) {
			if b.Type == "tool_use" && b.Name == name {
				out = append(out, b)
			}
		}
	}
	return out
}

func toolResult(msgs []streamMsg, toolUseID string) (text string, isError, ok bool) {
	for _, m := range msgs {
		if m.Type != "user" {
			continue
		}
		for _, b := range blocks(m) {
			if b.Type != "tool_result" || b.ToolUseID != toolUseID {
				continue
			}
			var s string
			if json.Unmarshal(b.Content, &s) == nil {
				return s, b.IsError, true
			}
			var parts []contentBlock
			var sb strings.Builder
			if json.Unmarshal(b.Content, &parts) == nil {
				for _, p := range parts {
					sb.WriteString(p.Text)
				}
			}
			return sb.String(), b.IsError, true
		}
	}
	return "", false, false
}

func mustRaw(v any) []byte {
	raw, _ := json.Marshal(v)
	return raw
}

func resultMsg(t *testing.T, msgs []streamMsg) streamMsg {
	t.Helper()
	for i := len(msgs) - 1; i >= 0; i-- {
		if msgs[i].Type == "result" {
			return msgs[i]
		}
	}
	t.Fatal("stream has no result line")
	return streamMsg{}
}

// transcriptPath is the session transcript the TUI wrote under the temp HOME, "" when none.
func (a *realApp) transcriptPath(agentSessionID string) string {
	paths, _ := filepath.Glob(filepath.Join(a.Home, ".claude", "projects", "*", agentSessionID+".jsonl"))
	if len(paths) == 0 {
		return ""
	}
	return paths[0]
}

// transcript is the parsed transcript of a session, nil when none.
func (a *realApp) transcript(t *testing.T, agentSessionID string) []streamMsg {
	t.Helper()
	path := a.transcriptPath(agentSessionID)
	if path == "" {
		return nil
	}
	raw, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	return parseStream(string(raw))
}

// answerApprovals answers every pending approval of the kinds (all when none given) until stop,
// which returns the count answered.
func answerApprovals(app *realApp, approve bool, kinds ...string) (stop func() int) {
	done := make(chan struct{})
	finished := make(chan struct{})
	var answered atomic.Int32
	go func() {
		defer close(finished)
		for {
			select {
			case <-done:
				return
			case <-time.After(200 * time.Millisecond):
			}
			items, err := app.W.ApprovalsSvc.List()
			if err != nil {
				continue
			}
			for _, it := range items {
				if len(kinds) > 0 && !slices.Contains(kinds, it.Kind) {
					continue
				}
				if _, err := app.W.ApprovalsSvc.Answer(approvals.AnswerArgs{IDs: []string{it.ID}, Approve: approve}); err == nil {
					answered.Add(1)
				}
			}
		}
	}()
	return func() int {
		close(done)
		<-finished
		return int(answered.Load())
	}
}

func (a *realApp) teeCost(t *testing.T) float64 {
	t.Helper()
	raw, _ := os.ReadFile(a.tee)
	var total float64
	for _, m := range parseStream(string(raw)) {
		if m.Type == "result" {
			total += m.TotalCostUSD
		}
	}
	return total
}

func (a *realApp) requireCostUnder(t *testing.T) {
	t.Helper()
	c := a.teeCost(t)
	spendMu.Lock()
	spent += c
	spendMu.Unlock()
	if c > costLimit {
		t.Fatalf("headless runs cost %.4f USD, limit %.2f", c, costLimit)
	}
}

type agentEvent struct {
	TerminalID string `json:"terminalId"`
	Event      string `json:"event"`
	SessionID  string `json:"sessionId"`
	Cwd        string `json:"cwd"`
	Source     string `json:"source"`
	ToolName   string `json:"toolName"`
	// NotificationType and Message are set on a Notification.
	NotificationType string `json:"notificationType"`
	Message          string `json:"message"`
}

func (a *realApp) agentEvents(t *testing.T, mark int, terminalID string) []agentEvent {
	t.Helper()
	var out []agentEvent
	for _, ev := range a.Events.Since(mark, bridge.ChannelAgentEvent) {
		var e agentEvent
		ev.Decode(t, &e)
		if terminalID == "" || e.TerminalID == terminalID {
			out = append(out, e)
		}
	}
	return out
}

func (a *realApp) waitAgentEvent(t *testing.T, mark int, terminalID, name string, timeout time.Duration) agentEvent {
	t.Helper()
	deadline := time.Now().Add(timeout)
	for time.Now().Before(deadline) {
		for _, e := range a.agentEvents(t, mark, terminalID) {
			if e.Event == name {
				return e
			}
		}
		time.Sleep(250 * time.Millisecond)
	}
	t.Fatalf("no %s hook event for terminal %s within %s; saw %+v", name, terminalID, timeout, a.agentEvents(t, mark, terminalID))
	return agentEvent{}
}

func (a *realApp) openAgent(t *testing.T, id, cwd, command string) {
	t.Helper()
	if _, err := a.W.Terminal.Open(terminal.OpenArgs{
		TerminalID: id, WindowKey: window, Cwd: cwd, Cols: 120, Rows: 40,
		Command: command, LaunchKind: terminal.LaunchKindAgent,
	}); err != nil {
		t.Fatalf("Terminal.Open %s: %v", id, err)
	}
	t.Cleanup(func() { _ = a.W.Terminal.Close(terminal.CloseArgs{TerminalID: id}) })
}

// typeLine types text, then Enter after a beat so the TUI treats it as a submit.
func (a *realApp) typeLine(t *testing.T, id, text string) {
	t.Helper()
	write := func(s string) {
		if err := a.W.Terminal.Write(terminal.WriteArgs{TerminalID: id, Data: base64.StdEncoding.EncodeToString([]byte(s))}); err != nil {
			t.Fatalf("Terminal.Write: %v", err)
		}
	}
	write(text)
	time.Sleep(500 * time.Millisecond)
	write("\r")
}

func writeFile(t *testing.T, path, body string) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(body), 0o644); err != nil {
		t.Fatal(err)
	}
}

func flowRepo(t *testing.T) string {
	t.Helper()
	dir := t.TempDir()
	if resolved, err := filepath.EvalSymlinks(dir); err == nil {
		dir = resolved
	}
	repo := filepath.Join(dir, "proj")
	if err := os.MkdirAll(repo, 0o755); err != nil {
		t.Fatal(err)
	}
	for _, args := range [][]string{{"init", "-q", "-b", "main"}, {"-c", "user.name=T", "-c", "user.email=t@example.com", "commit", "-q", "--allow-empty", "-m", "base"}} {
		cmd := exec.Command("git", args...)
		cmd.Dir = repo
		if out, err := cmd.CombinedOutput(); err != nil {
			t.Fatalf("git %v: %v\n%s", args, err, out)
		}
	}
	return repo
}

var ansiSeq = regexp.MustCompile("\x1b\\[[0-9;?]*[ -/]*[@-~]|\x1b\\][^\x07]*\x07")

// screenTail is the last n bytes of a terminal's output since mark, escape codes stripped: what a
// stuck session was showing.
func (a *realApp) screenTail(t *testing.T, mark int, terminalID string, n int) string {
	t.Helper()
	var b strings.Builder
	for _, ev := range a.Events.Since(mark, bridge.ChannelTerminal) {
		var e terminal.Event
		ev.Decode(t, &e)
		if e.TerminalID != terminalID || e.Data == "" {
			continue
		}
		if raw, err := base64.StdEncoding.DecodeString(e.Data); err == nil {
			b.Write(raw)
		}
	}
	return tail(ansiSeq.ReplaceAllString(b.String(), ""), n)
}

// waitScreen polls cond until timeout, then fails with the terminal's screen: what a session that
// never acted was showing.
func (a *realApp) waitScreen(t *testing.T, timeout time.Duration, mark int, terminalID, what string, cond func() bool) {
	t.Helper()
	for deadline := time.Now().Add(timeout); !cond(); time.Sleep(250 * time.Millisecond) {
		if time.Now().After(deadline) {
			t.Fatalf("%s not met within %s; hook events %+v\nscreen:\n%s", what, timeout, a.agentEvents(t, mark, terminalID), a.screenTail(t, mark, terminalID, 2500))
		}
	}
}
