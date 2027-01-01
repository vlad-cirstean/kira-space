package dbmcpflow

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scriptruns"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/testx"
)

type scriptRunResult struct {
	RunID      string `json:"runId"`
	OpID       string `json:"opId"`
	State      string `json:"state"`
	ExitCode   *int   `json:"exitCode"`
	DurationMs int64  `json:"durationMs"`
	LogLines   int    `json:"logLines"`
	Lines      []struct {
		Seq    int    `json:"seq"`
		Stream string `json:"stream"`
		Text   string `json:"text"`
	} `json:"lines"`
	Matched   *int   `json:"matched"`
	Truncated bool   `json:"truncated"`
	Next      string `json:"next"`
	Mode      string `json:"mode"`
	Note      string `json:"note"`
}

func (f *fixture) createScript(t *testing.T, fields scripts.CustomScriptFields, secrets map[string]*string) scripts.CustomScript {
	t.Helper()
	rec, err := f.app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: fields, SecretValues: secrets})
	if err != nil {
		t.Fatalf("create script %q: %v", fields.Name, err)
	}
	return rec
}

func allowMCP(description string) *scripts.MCPAccess {
	return &scripts.MCPAccess{Enabled: true, Run: scripts.MCPRunAllow, Description: description}
}

func callTool(t *testing.T, sess *mcp.ClientSession, name string, args map[string]any) *mcp.CallToolResult {
	t.Helper()
	res, err := sess.CallTool(ctx, &mcp.CallToolParams{Name: name, Arguments: args})
	if err != nil {
		t.Fatalf("%s: %v", name, err)
	}
	return res
}

func callToolAsync(sess *mcp.ClientSession, name string, args map[string]any) chan callOutcome {
	ch := make(chan callOutcome, 1)
	go func() {
		res, err := sess.CallTool(ctx, &mcp.CallToolParams{Name: name, Arguments: args})
		ch <- callOutcome{res, err}
	}()
	return ch
}

func decodeResult[T any](t *testing.T, res *mcp.CallToolResult) T {
	t.Helper()
	if res.IsError {
		t.Fatalf("tool error: %s", text(res))
	}
	var out T
	if err := json.Unmarshal([]byte(text(res)), &out); err != nil {
		t.Fatalf("result JSON %q: %v", text(res), err)
	}
	return out
}

// decodeTool decodes a tool result as T; isErrFmt is the failure text for an error result, with one
// %q for the result text.
func decodeTool[T any](t *testing.T, res *mcp.CallToolResult, isErrFmt string) T {
	t.Helper()
	if res.IsError {
		t.Fatalf(isErrFmt, text(res))
	}
	var out T
	if err := json.Unmarshal([]byte(text(res)), &out); err != nil {
		t.Fatalf("result %q: %v", text(res), err)
	}
	return out
}

// listedConnections is the connections of the list tool, each decoded as T.
func listedConnections[T any](t *testing.T, sess *mcp.ClientSession) []T {
	t.Helper()
	res := callTool(t, sess, "list", map[string]any{"what": []string{"connections"}})
	return decodeResult[struct {
		Connections []T `json:"connections"`
	}](t, res).Connections
}

func lineTexts(r scriptRunResult) []string {
	out := make([]string, 0, len(r.Lines))
	for _, l := range r.Lines {
		out = append(out, l.Text)
	}
	return out
}

// TestDbMcpScriptRunAndLogs: agents run MCP-enabled scripts and read their output; UI half
// tests/ui/automations-mcp.spec.ts.
func TestDbMcpScriptRunAndLogs(t *testing.T) {
	f := newFixture(t)
	sess, err := f.connect(t, f.token(t))
	if err != nil {
		t.Fatal(err)
	}
	defer sess.Close()

	hidden := f.createScript(t, scripts.CustomScriptFields{Name: "hidden", Command: "sleep 60"}, nil)
	f.createScript(t, scripts.CustomScriptFields{
		Name: "fails", Command: "printf 'one\\ntwo\\nERR three\\n'; exit 3", MCP: allowMCP("Prints three lines and fails."),
	}, nil)
	f.createScript(t, scripts.CustomScriptFields{Name: "slow", Command: "sleep 30", MCP: allowMCP("")}, nil)
	f.createScript(t, scripts.CustomScriptFields{Name: "smart", Kind: scripts.KindSmart, Command: "do it", Smart: &scripts.Smart{}}, nil)

	listed := callTool(t, sess, "list", map[string]any{"what": []string{"scripts"}})
	var list struct {
		Scripts []struct {
			ScriptID    string `json:"scriptId"`
			Description string `json:"description"`
			Approval    string `json:"approval"`
		} `json:"scripts"`
	}
	list = decodeResult[struct {
		Scripts []struct {
			ScriptID    string `json:"scriptId"`
			Description string `json:"description"`
			Approval    string `json:"approval"`
		} `json:"scripts"`
	}](t, listed)
	if len(list.Scripts) != 2 || list.Scripts[0].ScriptID != "fails" || list.Scripts[1].ScriptID != "slow" ||
		list.Scripts[0].Description != "Prints three lines and fails." || list.Scripts[0].Approval != "allow" {
		t.Fatalf("list (what: scripts) = %s, want fails and slow only", text(listed))
	}

	unknown := callTool(t, sess, "run_script", map[string]any{"scriptId": "hidden"})
	missing := callTool(t, sess, "run_script", map[string]any{"scriptId": "nope"})
	if !unknown.IsError || !strings.Contains(text(unknown), `no script "hidden" exposed`) ||
		!strings.Contains(text(missing), `no script "nope" exposed`) {
		t.Fatalf("hidden = %q, unknown = %q, want the same refusal", text(unknown), text(missing))
	}
	if res := callTool(t, sess, "run_script", map[string]any{"scriptId": "smart"}); !res.IsError {
		t.Fatalf("run_script smart = %q, want a refusal", text(res))
	}

	res := callTool(t, sess, "run_script", map[string]any{"scriptId": "fails", "waitSeconds": 10})
	run := decodeResult[scriptRunResult](t, res)
	if run.State != "failed" || run.ExitCode == nil || *run.ExitCode != 3 || run.LogLines != 3 || run.OpID != "run:"+run.RunID {
		t.Fatalf("run_script fails = %s", text(res))
	}
	if !slices.Equal(lineTexts(run), []string{"one", "two", "ERR three"}) || run.Next != "" || strings.Contains(text(res), "lastError") {
		t.Fatalf("run_script fails = %s, want the 3 output lines inline", text(res))
	}
	runs, err := f.app.W.ScriptRuns.List(scriptruns.ListArgs{})
	if err != nil || len(runs) == 0 || runs[0].ID != run.RunID || runs[0].Trigger != scriptruns.TriggerMCP {
		t.Fatalf("runs = %+v (%v), want the agent run first with trigger mcp", runs, err)
	}

	logs := func(args map[string]any) scriptRunResult {
		args["runId"] = run.RunID
		return decodeResult[scriptRunResult](t, callTool(t, sess, "run_script", args))
	}
	tail := logs(map[string]any{"lines": 2})
	if !slices.Equal(lineTexts(tail), []string{"two", "ERR three"}) || tail.LogLines != 3 || !tail.Truncated {
		t.Fatalf("tail 2 = %+v, want two, ERR three of 3", tail)
	}
	if !strings.Contains(tail.Note, "raise lines") || !strings.Contains(tail.Note, `from: "head"`) {
		t.Fatalf("tail 2 note = %q, want advice to raise lines or read the head", tail.Note)
	}
	if res := callTool(t, sess, "run_script", map[string]any{"scriptId": "fails", "lines": 2}); !res.IsError || !strings.Contains(text(res), "apply when reading a run with runId") {
		t.Fatalf("start with lines = %q, want a refusal", text(res))
	}
	head := logs(map[string]any{"from": "head", "lines": 1})
	if !slices.Equal(lineTexts(head), []string{"one"}) {
		t.Fatalf("head 1 = %+v, want one", head)
	}
	filtered := logs(map[string]any{"contains": "ERR"})
	if !slices.Equal(lineTexts(filtered), []string{"ERR three"}) || filtered.Matched == nil || *filtered.Matched != 1 || filtered.LogLines != 3 {
		t.Fatalf("contains ERR = %+v, want one matched line of 3", filtered)
	}
	over, err := sess.CallTool(ctx, &mcp.CallToolParams{Name: "run_script", Arguments: map[string]any{"runId": run.RunID, "lines": 501}})
	if err == nil && !over.IsError {
		t.Fatalf("lines 501 = %q, want the schema to refuse", text(over))
	}

	started := decodeResult[scriptRunResult](t, callTool(t, sess, "run_script", map[string]any{"scriptId": "slow", "waitSeconds": 1}))
	if started.State != "running" || started.Next == "" || len(started.Lines) != 0 {
		t.Fatalf("run_script slow = %+v, want running after the wait, no lines, a next hint", started)
	}
	entry := waitListed(t, sess, func(o listedOp) bool { return o.OpID == "run:"+started.RunID })
	if entry.Source != "mcp" || entry.Type != "scriptRun" || entry.Name != "slow" {
		t.Fatalf("listed run = %+v, want source mcp", entry)
	}
	if again := callTool(t, sess, "run_script", map[string]any{"scriptId": "slow", "waitSeconds": 0}); !again.IsError || !strings.Contains(text(again), "already running") {
		t.Fatalf("second run_script slow = %q, want the already-running refusal", text(again))
	}

	if _, err := f.app.W.Terminal.Open(terminal.OpenArgs{
		TerminalID: "hidden-run", WindowKey: "w1", Cols: 80, Rows: 24, LaunchKind: terminal.LaunchKindScript, ScriptID: hidden.ID,
	}); err != nil {
		t.Fatal(err)
	}
	var hiddenRun string
	testx.WaitUntil(t, 20*time.Second, func() bool {
		all, _ := f.app.W.ScriptRuns.List(scriptruns.ListArgs{})
		for _, r := range all {
			if r.TerminalID == "hidden-run" && r.State == "running" {
				hiddenRun = r.ID
				return true
			}
		}
		return false
	})
	for _, o := range listOps(t, sess) {
		if o.OpID == "run:"+hiddenRun {
			t.Fatalf("operations leaks the run of a hidden script: %+v", o)
		}
	}
	if res := cancelOp(t, sess, "run:"+hiddenRun); !res.IsError || !strings.Contains(text(res), "no running operation") {
		t.Fatalf("cancel of a hidden script's run = %q, want the unknown-id text", text(res))
	}
	if res := callTool(t, sess, "run_script", map[string]any{"runId": hiddenRun}); !res.IsError {
		t.Fatalf("run_script (runId) of a hidden script's run = %q, want a refusal", text(res))
	}
	if err := f.app.W.ScriptRuns.Stop(scriptruns.IDArgs{ID: hiddenRun}); err != nil {
		t.Fatal(err)
	}

	if res := cancelOp(t, sess, "run:"+started.RunID); res.IsError || !strings.Contains(text(res), `"stopped":true`) {
		t.Fatalf("operations cancel = %q", text(res))
	}
	done := decodeResult[scriptRunResult](t, callTool(t, sess, "run_script", map[string]any{"runId": started.RunID, "waitSeconds": 5}))
	if done.State != "cancelled" {
		t.Fatalf("run_script (runId) after cancel = %+v, want cancelled", done)
	}
}

// TestDbMcpScriptApproval: a prompt-mode script waits for the user and a changed script is refused;
// UI half tests/ui/dbmcp-approval-script.spec.ts.
func TestDbMcpScriptApproval(t *testing.T) {
	f := newFixture(t)
	sess, err := f.connect(t, f.token(t))
	if err != nil {
		t.Fatal(err)
	}
	defer sess.Close()

	const secret = "s3cr3t-val-91"
	f.createScript(t, scripts.CustomScriptFields{
		Name: "ask", Command: `echo "region=$KIRA_PARAM_REGION token=$KIRA_PARAM_TOKEN"`,
		Params: []scripts.Param{
			{Name: "region", Type: "select", Options: []string{"eu", "us"}, Default: []string{"eu"}},
			{Name: "token", Type: "text", Secret: true},
		},
		MCP: &scripts.MCPAccess{Enabled: true, Run: scripts.MCPRunPrompt, Description: "Echoes the region and a token."},
	}, map[string]*string{"token": new(secret)})

	args := map[string]any{"scriptId": "ask", "params": map[string]any{"region": "eu"}, "waitSeconds": 10}
	if res := callTool(t, sess, "run_script", map[string]any{"scriptId": "ask", "params": map[string]any{"token": "x"}}); !res.IsError || !strings.Contains(text(res), "token") {
		t.Fatalf("run_script with a secret param = %q, want a refusal naming it", text(res))
	}
	if len(f.list(t)) != 0 {
		t.Fatal("a refused secret param raised an approval")
	}

	pending := callToolAsync(sess, "run_script", args)
	req := f.pending(t)
	it := req.Item
	if it.Kind != approvals.KindScriptRun || it.Origin.Client != "Claude Code 2.1.318" || it.Target.Name != "ask" {
		t.Fatalf("pending = %+v, want a script.run item from Claude Code 2.1.318", it)
	}
	var pl struct {
		Command string
		Env     []struct {
			Name, Value   string
			Secret, Saved bool
		}
	}
	if err := json.Unmarshal(it.Payload, &pl); err != nil {
		t.Fatal(err)
	}
	var tokenOK bool
	for _, e := range pl.Env {
		if e.Name == "KIRA_PARAM_TOKEN" {
			tokenOK = e.Secret && e.Saved && e.Value == ""
		}
	}
	if !strings.Contains(pl.Command, "KIRA_PARAM_REGION") || !tokenOK {
		t.Fatalf("script payload = %s, want the command and a masked saved token", it.Payload)
	}
	// Contract dbmcp-approval-script: tests/ui/dbmcp-approval-script.spec.ts renders this item.
	f.app.Contract(t, "dbmcp-approval-script", "ApprovalsService.List", []approvals.Item{it}, flowtest.Mask("createdAt", "expiresAt", "cwd", "location"))
	f.app.Contract(t, "dbmcp-approval-script", "args:ApprovalsService.Answer", approvals.AnswerArgs{IDs: []string{it.ID}, Approve: false})

	f.answer(t, false, req.RequestID)
	out := wait(t, pending)
	if !out.IsError || !strings.Contains(text(out), "denied by the user") {
		t.Fatalf("denied run_script = %q, want a denial", text(out))
	}

	pending = callToolAsync(sess, "run_script", args)
	req = f.pending(t)
	view, err := f.app.W.CustomScripts.File(bridge.CustomScriptsFileArgs{File: "ask.yaml"})
	if err != nil {
		t.Fatal(err)
	}
	edited := strings.Replace(view.Text, "region=", "area=", 1)
	if edited == view.Text {
		t.Fatalf("file lacks the command text:\n%s", view.Text)
	}
	if _, err := f.app.W.CustomScripts.SaveFile(bridge.CustomScriptsSaveFileArgs{File: "ask.yaml", Text: edited, BaseHash: view.Hash}); err != nil {
		t.Fatal(err)
	}
	f.answer(t, true, req.RequestID)
	out = wait(t, pending)
	if !out.IsError || !strings.Contains(text(out), "changed since the preview") {
		t.Fatalf("run_script after an edit = %q, want the changed-since-preview refusal", text(out))
	}

	pending = callToolAsync(sess, "run_script", args)
	f.answer(t, true, f.pending(t).RequestID)
	res := wait(t, pending)
	run := decodeResult[scriptRunResult](t, res)
	if run.State != "done" {
		t.Fatalf("approved run = %s, want done", text(res))
	}
	if strings.Contains(text(res), secret) || !strings.Contains(text(res), "area=eu token="+scripts.SecretMask) {
		t.Fatalf("run = %s, want the masked token and never the value", text(res))
	}
}

// TestDbMcpScriptLongRunning: an mcp.mode long script returns a run id at once; output reads while
// it runs.
func TestDbMcpScriptLongRunning(t *testing.T) {
	f := newFixture(t)
	sess, err := f.connect(t, f.token(t))
	if err != nil {
		t.Fatal(err)
	}
	defer sess.Close()

	stop := filepath.Join(t.TempDir(), "stop")
	long := allowMCP("Serves until stopped.")
	long.Mode = scripts.MCPModeLong
	f.createScript(t, scripts.CustomScriptFields{
		Name: "serve", Command: "echo started; while [ ! -f '" + stop + "' ]; do sleep 0.1; done; echo bye; exit 4", MCP: long,
	}, nil)
	f.createScript(t, scripts.CustomScriptFields{Name: "quick", Command: "echo hi", MCP: allowMCP("")}, nil)

	list := decodeResult[struct {
		Scripts []struct {
			ScriptID string `json:"scriptId"`
			Mode     string `json:"mode"`
		} `json:"scripts"`
	}](t, callTool(t, sess, "list", map[string]any{"what": []string{"scripts"}}))
	modes := map[string]string{}
	for _, sc := range list.Scripts {
		modes[sc.ScriptID] = sc.Mode
	}
	if len(modes) != 2 || modes["quick"] != "short" || modes["serve"] != "long" {
		t.Fatalf("list (what: scripts) = %+v, want quick short and serve long", list.Scripts)
	}

	began := time.Now()
	res := callTool(t, sess, "run_script", map[string]any{"scriptId": "serve"})
	run := decodeResult[scriptRunResult](t, res)
	if d := time.Since(began); d > 5*time.Second {
		t.Fatalf("run_script of a long script took %v, want it to return at once", d)
	}
	if run.State != "running" || run.Mode != "long" || run.OpID != "run:"+run.RunID || !strings.Contains(run.Next, "operations") {
		t.Fatalf("run_script serve = %s", text(res))
	}

	var polled scriptRunResult
	testx.WaitUntil(t, 20*time.Second, func() bool {
		began := time.Now()
		polled = decodeResult[scriptRunResult](t, callTool(t, sess, "run_script", map[string]any{"runId": run.RunID}))
		if d := time.Since(began); d > 5*time.Second {
			t.Fatalf("run_script (runId) of a long script took %v, want it to return at once", d)
		}
		return slices.Equal(lineTexts(polled), []string{"started"})
	})
	if polled.State != "running" || polled.Mode != "long" || polled.Next == "" {
		t.Fatalf("run_script (runId) while running = %+v, want running with the output so far", polled)
	}

	// Contract dbmcp-script-long: tests/ui/studio/dbmcp-script-long.spec.ts renders the settings
	// row and the run while it runs, then after it ended.
	runs, err := f.app.W.ScriptRuns.List(scriptruns.ListArgs{})
	if err != nil || len(runs) == 0 || runs[0].ID != run.RunID || runs[0].State != "running" || runs[0].Trigger != scriptruns.TriggerMCP {
		t.Fatalf("runs = %+v (%v), want the agent run first, running, trigger mcp", runs, err)
	}
	runMasks := []wireapp.ContractOption{flowtest.Mask("createdAt", "startedAt", "finishedAt", "id", "cwd"), flowtest.Replace(stop, "<stop>")}
	snap, err := f.app.W.CustomScripts.List()
	if err != nil {
		t.Fatal(err)
	}
	f.app.Contract(t, "dbmcp-script-long", "CustomScriptsService.List#long", snap, flowtest.Mask("createdAt"), flowtest.Replace(stop, "<stop>"))
	f.app.Contract(t, "dbmcp-script-long", "ScriptRunsService.List#running", runs, runMasks...)
	page, err := f.app.W.ScriptRuns.ReadLog(scriptruns.ReadLogArgs{ID: run.RunID})
	if err != nil {
		t.Fatal(err)
	}
	f.app.Contract(t, "dbmcp-script-long", "ScriptRunsService.ReadLog#running", page, runMasks...)

	if err := os.WriteFile(stop, nil, 0o600); err != nil {
		t.Fatal(err)
	}
	done := decodeResult[scriptRunResult](t, callTool(t, sess, "run_script", map[string]any{"runId": run.RunID, "waitSeconds": 10}))
	if done.State != "failed" || done.ExitCode == nil || *done.ExitCode != 4 || done.Next != "" ||
		!slices.Equal(lineTexts(done), []string{"started", "bye"}) {
		t.Fatalf("run_script (runId) after the stop = %+v, want failed, exit 4, started and bye", done)
	}
	ended, err := f.app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: run.RunID})
	if err != nil {
		t.Fatal(err)
	}
	f.app.Contract(t, "dbmcp-script-long", "ScriptRunsService.Get#ended", ended, runMasks...)
}

// J-BC-026: head and tail reads of 500 lines repeat and drop no line at the page edge.
func TestDbMcpScriptLogPaging(t *testing.T) {
	f := newFixture(t)
	sess, err := f.connect(t, f.token(t))
	if err != nil {
		t.Fatal(err)
	}
	defer sess.Close()
	for _, n := range []int{500, 501, 1000} {
		name := fmt.Sprintf("seq%d", n)
		f.createScript(t, scripts.CustomScriptFields{Name: name, Command: fmt.Sprintf("seq 1 %d", n), MCP: allowMCP("")}, nil)
		started := decodeResult[scriptRunResult](t, callTool(t, sess, "run_script", map[string]any{"scriptId": name, "waitSeconds": 20}))
		if started.State != "done" || started.LogLines != n {
			t.Fatalf("n=%d: run = %+v", n, started)
		}
		page := func(from string) scriptRunResult {
			return decodeResult[scriptRunResult](t, callTool(t, sess, "run_script", map[string]any{"runId": started.RunID, "from": from, "lines": 500}))
		}
		head, tail := page("head"), page("tail")
		if len(head.Lines) != 500 || len(tail.Lines) != min(n, 500) || head.Truncated != (n > 500) || tail.Truncated != (n > 500) {
			t.Fatalf("n=%d: head %d truncated %v, tail %d truncated %v", n, len(head.Lines), head.Truncated, len(tail.Lines), tail.Truncated)
		}
		seen := map[int]int{}
		for _, l := range append(append([]struct {
			Seq    int    `json:"seq"`
			Stream string `json:"stream"`
			Text   string `json:"text"`
		}{}, head.Lines...), tail.Lines...) {
			seen[l.Seq]++
		}
		for seq := 1; seq <= n; seq++ {
			if seen[seq] == 0 || (n <= 1000 && n > 500 && seq > n-500 && seq <= 500 && seen[seq] != 2) {
				t.Fatalf("n=%d: line %d seen %d times", n, seq, seen[seq])
			}
		}
		if head.Lines[0].Text != "1" || tail.Lines[len(tail.Lines)-1].Text != fmt.Sprint(n) {
			t.Fatalf("n=%d: head starts %q, tail ends %q", n, head.Lines[0].Text, tail.Lines[len(tail.Lines)-1].Text)
		}
	}
}
