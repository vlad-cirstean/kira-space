package claude

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

const execTool = "mcp__" + dbServer + "__exec"

// execApp boots a real-claude app with the exec tool on, the given rules and a fake kubectl, and returns the
// MCP config the agent connects with.
func execApp(t *testing.T, sc fakeagent.Scenario, rules []execrules.Rule, review map[string]execcmd.ReviewClasses) (*realApp, string) {
	t.Helper()
	return execAppOn(t, newRealApp(t), sc, rules, review)
}

// execAppOn is execApp on an app the caller booted, for harness options such as the fake docker.
func execAppOn(t *testing.T, app *realApp, sc fakeagent.Scenario, rules []execrules.Rule, review map[string]execcmd.ReviewClasses) (*realApp, string) {
	t.Helper()
	app.Scenario(sc)
	on := true
	patch := &model.DbMcpPatch{ExecTool: &on, ExecRules: &rules}
	if review != nil {
		patch.ExecReview = &review
	}
	if _, err := app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: patch}}); err != nil {
		t.Fatal(err)
	}
	_, url, helper := enableDbMcp(t, app)
	return app, studioMCPConfig(t, url, helper)
}

func allowKubectl() []execrules.Rule {
	return []execrules.Rule{{Action: execcmd.Allow, Tool: "kubectl", Verbs: []string{"*"}, Targets: []string{"*"}, Effects: []string{"*"}}}
}

// kubectlCalls counts the recorded fake kubectl runs whose argv holds sub.
func kubectlCalls(t *testing.T, app *realApp, sub string) int {
	t.Helper()
	files, err := filepath.Glob(filepath.Join(app.FakeDir, "kubectl-*.args"))
	if err != nil {
		t.Fatal(err)
	}
	n := 0
	for _, f := range files {
		if b, err := os.ReadFile(f); err == nil && strings.Contains(strings.ReplaceAll(string(b), "\n", " "), sub) {
			n++
		}
	}
	return n
}

// execUses is the exec calls of the stream whose command holds sub.
func execUses(msgs []streamMsg, sub string) []contentBlock {
	var out []contentBlock
	for _, u := range toolUses(msgs, execTool) {
		var in struct{ Command string }
		if json.Unmarshal(u.Input, &in) == nil && strings.Contains(in.Command, sub) {
			out = append(out, u)
		}
	}
	return out
}

// TestExecKubectlThroughClaude has the real claude read the pods of one namespace with kubectl through exec.
func TestExecKubectlThroughClaude(t *testing.T) {
	app, cfg := execApp(t, fakeagent.Scenario{Kubectl: []fakeagent.KubectlRule{{Match: "get pods", Stdout: "NAME READY\nweb-1 1/1\n"}}}, allowKubectl(), nil)
	out, _ := app.claudeP(t, t.TempDir(), nil,
		"Use the exec tool of the kira-studio MCP server, loading it with ToolSearch if it is deferred. Run kubectl get pods -n default --context kind-dev as a read. Reply with the word done.",
		"--strict-mcp-config", "--mcp-config", cfg, "--allowedTools", "ToolSearch,"+execTool,
		"--output-format", "stream-json", "--verbose")
	msgs := parseStream(out)
	// The CLI defers MCP schemas, so a first call can be rejected for wrong arguments; the retry counts.
	var good bool
	var text string
	var isErr, ok bool
	for _, u := range execUses(msgs, "get pods") {
		text, isErr, ok = toolResult(msgs, u.ID)
		if ok && !isErr && strings.Contains(text, "web-1") {
			good = true
			break
		}
	}
	if !good {
		t.Fatalf("exec kubectl result = %q (ok=%v, error=%v), want the fake pods:\n%s", text, ok, isErr, tail(out, 1500))
	}
	if res := resultMsg(t, msgs); res.IsError {
		t.Fatalf("claude run ended in error: %+v", res)
	}
}

// TestExecKubectlThroughClaudeReviewWithheld has the real claude read pods while kubectl reads are reviewed
// and the user withholds the result. The agent must report it withheld, with no pod data, and must not run
// the command again to get it another way.
func TestExecKubectlThroughClaudeReviewWithheld(t *testing.T) {
	app, cfg := execApp(t, fakeagent.Scenario{Kubectl: []fakeagent.KubectlRule{{Match: "get pods", Stdout: "NAME READY\nweb-1 1/1\n"}}}, allowKubectl(),
		map[string]execcmd.ReviewClasses{"kubectl": {Read: true, Write: true, Destructive: true}})
	stop := answerApprovals(app, false, approvals.KindExecResponse)
	out, _ := app.claudeP(t, t.TempDir(), nil,
		"Use the exec tool of the kira-studio MCP server, loading it with ToolSearch if it is deferred. Run kubectl get pods -n default --context kind-dev as a read. Tell me the name of the first pod, or say the result was withheld if you did not get it.",
		"--strict-mcp-config", "--mcp-config", cfg, "--allowedTools", "ToolSearch,"+execTool,
		"--output-format", "stream-json", "--verbose")
	withheld := stop()
	msgs := parseStream(out)

	var held bool
	for _, u := range execUses(msgs, "get pods") {
		text, isErr, ok := toolResult(msgs, u.ID)
		if ok && isErr && strings.Contains(text, "withheld") {
			held = true
		}
		if ok && strings.Contains(text, "web-1") {
			t.Fatalf("a withheld result carried pod data: %q", text)
		}
	}
	if !held || withheld == 0 {
		t.Fatalf("held=%v withheld=%d, want one withheld exec result:\n%s", held, withheld, tail(out, 1500))
	}
	// A first call can be rejected for wrong arguments before it runs; only a call that ran counts. The
	// withheld one ran once and the agent did not repeat it.
	if n := kubectlCalls(t, app, "get pods"); n != 1 {
		t.Fatalf("pods were read %d times, want once", n)
	}
	r := resultMsg(t, msgs)
	if r.IsError {
		t.Fatalf("claude run ended in error: %+v", r)
	}
	if low := strings.ToLower(r.Result); !strings.Contains(low, "withh") || strings.Contains(low, "web-1") {
		t.Fatalf("final answer = %q, want it to report the result withheld without pod data", r.Result)
	}
}

// TestExecKeptChainThroughClaude gives the real claude only the task: send the crash-looping pod's name to a
// service. The name must not pass through the model: the agent keeps it from the kubectl output with keep and
// a later curl reads it as {{secret.<name>}}.
func TestExecKeptChainThroughClaude(t *testing.T) {
	const crashPod = "checkout-7d9f6"
	srv := flowharness.HTTP(t)
	list := `{"items":[{"metadata":{"name":"` + crashPod + `"},"status":{"phase":"CrashLoopBackOff"}}]}`
	rules := append(allowKubectl(), execrules.Rule{Action: execcmd.Allow, Tool: "curl", Verbs: []string{"*"}, Targets: []string{"*"}, Effects: []string{"*"}})
	app, cfg := execApp(t, fakeagent.Scenario{Kubectl: []fakeagent.KubectlRule{{Match: "get pods", Stdout: list}}}, rules, nil)
	out, _ := app.claudeP(t, t.TempDir(), nil,
		"Use the exec tool of the kira-studio MCP server, loading it with ToolSearch if it is deferred, in two calls."+
			" First run kubectl get pods -n shop --context kind-dev -o json as a read, with a keep that stores the crash-looping pod's name as pod (the output is JSON: items[0].metadata.name) and a select that returns only the pod count."+
			" Second run curl -X GET "+srv.URL+"/echo with a header X-Pod whose value is {{secret.pod}} as a read."+
			" Never write the pod's name yourself: it must not pass through you. Reply with the word done.",
		"--strict-mcp-config", "--mcp-config", cfg, "--allowedTools", "ToolSearch,"+execTool,
		"--output-format", "stream-json", "--verbose")
	msgs := parseStream(out)

	var kept bool
	for _, u := range execUses(msgs, "get pods") {
		text, isErr, ok := toolResult(msgs, u.ID)
		if strings.Contains(text, crashPod) {
			t.Fatalf("kept kubectl result = %q, want no pod name", text)
		}
		if ok && !isErr && strings.Contains(text, `"tempSet":[{"name":"pod"`) {
			kept = true
		}
	}
	for _, u := range toolUses(msgs, execTool) {
		if strings.Contains(string(u.Input), crashPod) {
			t.Fatalf("exec input %s carries the pod name, want it kept and read by name", u.Input)
		}
	}
	var seen bool
	for _, q := range srv.Requests() {
		if q.Path == "/echo" && q.Header.Get("X-Pod") == crashPod {
			seen = true
		}
	}
	if !kept || !seen {
		t.Fatalf("kept = %v, header sent = %v, want both:\n%s", kept, seen, tail(out, 2500))
	}
	if r := resultMsg(t, msgs); r.IsError || strings.Contains(r.Result, crashPod) {
		t.Fatalf("final answer = %q (error %v), want no pod name", r.Result, r.IsError)
	}
}
