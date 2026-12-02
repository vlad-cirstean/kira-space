package dbmcpflow

import (
	"encoding/hex"
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/appsettings"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

const execScenario = "dbmcp-exec"

func execCall(command, effect string, outside bool) map[string]any {
	a := map[string]any{"command": command, "intent": "flow test", "effect": effect}
	if outside {
		a["outsideSubset"] = true
	}
	return a
}

func (k *execFixture) kubectlArgs(t *testing.T, n int) string {
	t.Helper()
	b, err := os.ReadFile(filepath.Join(k.app.FakeDir, "kubectl-"+string(rune('0'+n))+".args"))
	if err != nil {
		t.Fatalf("kubectl call %d not recorded: %v", n, err)
	}
	return string(b)
}

func TestExecTool(t *testing.T) {
	k := newExecFixture(t)
	k.app.Scenario(fakeagent.Scenario{Kubectl: []fakeagent.KubectlRule{
		{Match: "version --client", Stdout: "Client Version: v1.31.0\nKustomize Version: v5.4.2\n"},
		{Match: "-o json", Stdout: `{"items":[{"metadata":{"name":"web-1"}},{"metadata":{"name":"web-2"}}]}`},
		{Match: "get pods", Stdout: "NAME READY\nweb-1 1/1\n"},
		{Match: "delete pod", Stdout: "pod \"web-1\" deleted\n"},
		{Match: "scale", Stdout: "deployment.apps/web scaled\n"},
	}})
	srv := flowharness.HTTP(t)
	if _, err := k.app.W.Kept.Put(keptvars.Put{Scope: externalScope, Name: "tok", Value: json.RawMessage(`"tok-exec-secret"`), Secret: true, Source: keptSource}); err != nil {
		t.Fatal(err)
	}

	off, err := k.sess.ListTools(ctx, nil)
	if err != nil {
		t.Fatal(err)
	}
	for _, tool := range off.Tools {
		if tool.Name == "exec" {
			t.Fatal("exec is listed while the Settings switch is off")
		}
	}
	on := true
	if _, err := k.app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecTool: &on}}}); err != nil {
		t.Fatal(err)
	}
	sess := k.externalSession(t)

	t.Run("read", func(t *testing.T) {
		res := callTool(t, sess, "exec", execCall("kubectl get pods -n default --context kind-dev", "read", false))
		if res.IsError {
			t.Fatalf("read failed: %s", text(res))
		}
		out := decodeResult[struct {
			ExitCode int    `json:"exitCode"`
			Stdout   string `json:"stdout"`
		}](t, res)
		if out.ExitCode != 0 || !strings.Contains(out.Stdout, "web-1") {
			t.Fatalf("read = %+v", out)
		}
		if got := k.kubectlArgs(t, 1); !strings.Contains(got, "get\npods") || !strings.Contains(got, "kind-dev") {
			t.Fatalf("kubectl argv = %q", got)
		}
		if k.queueLen(t) != 0 {
			t.Fatal("a read on an allow cluster parked an approval")
		}
		k.contractExec(t, "read", out)
	})

	t.Run("confirm", func(t *testing.T) {
		args := execCall("kubectl get pods -n default --context kind-dev", "read", false)
		args["confirm"] = "check the pods before the rollout"
		ch := callToolAsync(sess, "exec", args)
		p := k.pending(t)
		if p.Item.Kind != approvals.KindExecRun || p.Item.Reason != "confirm" || p.Item.AgentNote != "check the pods before the rollout" {
			t.Fatalf("item = %s reason %q note %q, want an exec.run confirm card on an allowed read", p.Item.Kind, p.Item.Reason, p.Item.AgentNote)
		}
		k.contractExec(t, "readCard", p.Item)
		k.answerItems(t, true, p.Item.ID)
		if res := wait(t, ch); res.IsError {
			t.Fatalf("confirmed read = %s", text(res))
		}
	})

	t.Run("destructive", func(t *testing.T) {
		ch := callToolAsync(sess, "exec", execCall("kubectl delete pod web-1 -n default --context kind-dev", "destructive", false))
		p := k.pending(t)
		if p.Item.Kind != approvals.KindExecRun || p.Class != "destructive" {
			t.Fatalf("item = kind %s class %s, want exec.run destructive", p.Item.Kind, p.Class)
		}
		st := firstStage(t, p.Item.Payload)
		if st.View == nil || st.Raw != "kubectl delete pod web-1 -n default --context kind-dev" {
			t.Fatalf("stage raw %q view %v", st.Raw, st.View)
		}
		if got := fieldText(field(t, st.View, "action")) + " " + fieldText(field(t, st.View, "kind")) + " " + fieldText(field(t, st.View, "name")); got != "delete pod web-1" {
			t.Fatalf("head fields = %q", got)
		}
		if ns := field(t, st.View, "namespace"); fieldText(ns) != "default" || hasField(st.View, "context") {
			t.Fatalf("namespace %+v, context field %v: the context belongs to the header", ns, hasField(st.View, "context"))
		}
		k.contractExec(t, "destructive", p.Item)
		k.answerItems(t, true, p.Item.ID)
		res := wait(t, ch)
		if res.IsError || !strings.Contains(text(res), "deleted") {
			t.Fatalf("destructive = %q", text(res))
		}
	})

	t.Run("scale", func(t *testing.T) {
		ch := callToolAsync(sess, "exec", execCall("kubectl scale deployment/orders-api --replicas 3 -n default --context kind-dev", "write", false))
		p := k.pending(t)
		st := firstStage(t, p.Item.Payload)
		if st.View == nil {
			t.Fatalf("no view: %s", p.Item.Payload)
		}
		if f := field(t, st.View, "replicas"); fieldText(f) != "3" || fieldNote(f) != "" {
			t.Fatalf("--replicas 3 = %+v, want the value 3 without a note", f)
		}
		if got := fieldOrder(st.View); got != "action resource namespace replicas" {
			t.Fatalf("card order = %q", got)
		}
		if got := strings.Join(rawLines(st.View), "\n"); got != "kubectl scale deployment/orders-api\n--replicas 3\n-n default\n--context kind-dev" {
			t.Fatalf("raw lines = %q", got)
		}
		if got := fieldGroup(field(t, st.View, "resource")) + " " + fieldGroup(field(t, st.View, "namespace")); got != "subject/kind target/" {
			t.Fatalf("groups = %q, want the resource a kind subject and the namespace a target", got)
		}
		k.contractExec(t, "scale", p.Item)
		k.answerItems(t, false, p.Item.ID)
		if res := wait(t, ch); !res.IsError {
			t.Fatalf("denied scale ran: %s", text(res))
		}
		ch = callToolAsync(sess, "exec", execCall("kubectl scale deployment/orders-api --replicas 0 -n default --context kind-dev", "write", false))
		p = k.pending(t)
		if f := field(t, firstStage(t, p.Item.Payload).View, "replicas"); !strings.Contains(fieldNote(f), "Scales to zero") {
			t.Fatalf("--replicas 0 note = %q", fieldNote(f))
		} else if valueTone(f, 0) != execcmd.ToneError {
			t.Fatalf("--replicas 0 tone = %q, want error", valueTone(f, 0))
		}
		k.answerItems(t, false, p.Item.ID)
		if res := wait(t, ch); !res.IsError {
			t.Fatalf("denied scale ran: %s", text(res))
		}
	})

	// cardOrder raises a confirm card for a command whose flags are in an order unlike the card's, checks the
	// field ids in card order and the groups named in groups ("id=group" pairs), and denies it.
	cardOrder := func(t *testing.T, key, cmd, effect, want string, groups map[string]string, opts ...flowharness.ContractOption) {
		t.Helper()
		call := execCall(cmd, effect, false)
		call["confirm"] = "show the card"
		ch := callToolAsync(sess, "exec", call)
		p := k.pending(t)
		st := firstStage(t, p.Item.Payload)
		if st.View == nil || fieldOrder(st.View) != want {
			t.Fatalf("%s card order = %q, want %q", cmd, fieldOrder(st.View), want)
		}
		for id, g := range groups {
			if got := field(t, st.View, id).Group; got != g {
				t.Fatalf("%s: field %s group %q, want %q", cmd, id, got, g)
			}
		}
		k.contractExec(t, key, p.Item, opts...)
		k.answerItems(t, false, p.Item.ID)
		if res := wait(t, ch); !res.IsError {
			t.Fatalf("denied %s ran: %s", cmd, text(res))
		}
	}

	t.Run("cardOrderKubectlGet", func(t *testing.T) {
		cardOrder(t, "cardOrderKubectlGet", "kubectl get pods --show-labels -o wide -A -l app=web --context kind-dev", "read",
			"action kind selector allNamespaces output showLabels", map[string]string{"selector": "target", "allNamespaces": "target", "output": "output"})
	})

	t.Run("cardOrderKubectlExec", func(t *testing.T) {
		cardOrder(t, "cardOrderKubectlExec", "kubectl exec -c app web-1 -n default --context kind-dev -- ls /", "write",
			"action pod namespace container command", nil)
	})

	t.Run("cardOrderCurl", func(t *testing.T) {
		cardOrder(t, "cardOrderCurl", "curl -L --max-time 5 "+srv.URL+"/echo", "read", "maxTime followRedirects", nil,
			flowharness.Replace(srv.URL, "<http>"), flowharness.Replace(srv.Addr, "<addr>"))
	})

	t.Run("curlWrite", func(t *testing.T) {
		cmd := "curl -X POST " + srv.URL + "/echo -H 'Authorization: Bearer {{secret.tok}}' --json '{\"a\":1}'"
		ch := callToolAsync(sess, "exec", execCall(cmd, "write", false))
		p := k.pending(t)
		if p.Item.Kind != approvals.KindExecRun || strings.Contains(string(p.Item.Payload), "tok-exec-secret") {
			t.Fatalf("item = %s %s", p.Item.Kind, p.Item.Payload)
		}
		st := firstStage(t, p.Item.Payload)
		if st.View == nil || !hasPart(st.View, execcmd.KindVar, "{{secret.tok}}") || !strings.Contains(st.Raw, "{{secret.tok}}") {
			t.Fatalf("curl stage raw %q view %v, want the secret reference kept as a name", st.Raw, st.View)
		}
		k.contractExec(t, "curlWrite", p.Item, flowharness.Replace(srv.URL, "<http>"), flowharness.Replace(srv.Addr, "<addr>"))
		k.answerItems(t, true, p.Item.ID)
		res := wait(t, ch)
		if res.IsError {
			t.Fatalf("curl = %s", text(res))
		}
		var seen string
		for _, r := range srv.Requests() {
			if r.Method == "POST" && r.Path == "/echo" {
				seen = r.Header.Get("Authorization")
			}
		}
		if seen != "Bearer tok-exec-secret" {
			t.Fatalf("server saw Authorization %q, want the resolved secret", seen)
		}
	})

	t.Run("curlLiteralKey", func(t *testing.T) {
		cmd := "curl -X POST " + srv.URL + "/literal -H 'X-Api-Key: sk-live123456' --json '{\"a\":1}'"
		ch := callToolAsync(sess, "exec", execCall(cmd, "write", false))
		p := k.pending(t)
		st := firstStage(t, p.Item.Payload)
		// The request box lists the header as the agent sent it; the command view masks it.
		viewJSON, _ := json.Marshal(st)
		if st.View == nil || strings.Contains(string(viewJSON), "sk-live123456") || !hasPart(st.View, execcmd.KindMasked, "••••") || !strings.Contains(st.Raw, "••••") {
			t.Fatalf("literal key stage: raw %q view %s", st.Raw, viewJSON)
		}
		k.contractExec(t, "curlLiteralKey", p.Item, flowharness.Replace(srv.URL, "<http>"), flowharness.Replace(srv.Addr, "<addr>"))
		k.answerItems(t, false, p.Item.ID)
		if res := wait(t, ch); !res.IsError {
			t.Fatalf("denied curl ran: %s", text(res))
		}
	})

	// setRules applies one exec rule list; the call is a contract the Exec pane spec replays.
	setRules := func(t *testing.T, key string, rules []execrules.Rule) {
		t.Helper()
		args := bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecRules: &rules}}}
		if _, err := k.app.W.Settings.Set(args); err != nil {
			t.Fatal(err)
		}
		if key != "" {
			k.contractExec(t, "args:SettingsService.Set#"+key, args)
		}
	}
	rule := func(action, tool string, verbs, targets, effects []string) execrules.Rule {
		return execrules.Rule{Action: execcmd.Action(action), Tool: tool, Verbs: verbs, Targets: targets, Effects: effects}
	}
	anyOf := []string{"*"}

	t.Run("curlDenyRule", func(t *testing.T) {
		setRules(t, "curlDenyRule", []execrules.Rule{rule("deny", "curl", anyOf, []string{"127.0.0.1"}, anyOf)})
		t.Cleanup(func() { setRules(t, "", []execrules.Rule{}) })
		before := len(srv.Requests())
		res := callTool(t, sess, "exec", execCall("curl "+srv.URL+"/denied", "read", false))
		if !res.IsError || !strings.Contains(text(res), "is denied by the curl rule") {
			t.Fatalf("deny rule = error %v %q", res.IsError, text(res))
		}
		if k.queueLen(t) != 0 || len(srv.Requests()) != before {
			t.Fatal("a denied curl raised an approval or reached the server")
		}
		k.contractExec(t, "curlDenyRule", map[string]string{"error": text(res)}, flowharness.Replace(srv.Addr, "<addr>"))
	})

	t.Run("curlAllowRule", func(t *testing.T) {
		setRules(t, "curlAllowRule", []execrules.Rule{rule("allow", "curl", []string{"POST"}, []string{"127.0.0.1"}, anyOf)})
		t.Cleanup(func() { setRules(t, "", []execrules.Rule{}) })
		res := callTool(t, sess, "exec", execCall("curl -X POST "+srv.URL+"/allowed --json '{\"a\":1}'", "write", false))
		if res.IsError {
			t.Fatalf("allowed write failed: %s", text(res))
		}
		if k.queueLen(t) != 0 {
			t.Fatal("an allow rule still raised an approval")
		}
		hit := false
		for _, r := range srv.Requests() {
			hit = hit || r.Method == "POST" && r.Path == "/allowed"
		}
		if !hit {
			t.Fatal("the allowed POST never reached the server")
		}
	})

	t.Run("curlAskRule", func(t *testing.T) {
		setRules(t, "curlAskRule", []execrules.Rule{rule("ask", "curl", []string{"GET"}, []string{"127.0.0.1"}, anyOf)})
		t.Cleanup(func() { setRules(t, "", []execrules.Rule{}) })
		k.setDefault(t, "allow")
		t.Cleanup(func() { k.setDefault(t, "ask") })
		ch := callToolAsync(sess, "exec", execCall("curl "+srv.URL+"/asked", "read", false))
		p := k.pending(t)
		if p.Item.Kind != approvals.KindExecRun {
			t.Fatalf("item = %s, want an exec.run card despite apiApproval never", p.Item.Kind)
		}
		k.contractExec(t, "curlAskRule", p.Item, flowharness.Replace(srv.URL, "<http>"), flowharness.Replace(srv.Addr, "<addr>"))
		k.answerItems(t, true, p.Item.ID)
		if res := wait(t, ch); res.IsError {
			t.Fatalf("asked curl = %s", text(res))
		}
	})

	t.Run("curlEnv", func(t *testing.T) {
		k.base = srv.URL
		envID := k.apiEnv(t, "127.0.0.1", false)
		cmd := "curl -X POST " + srv.URL + "/envcheck -H 'Authorization: Bearer {{token}}' --json '{\"a\":1}'"
		args := execCall(cmd, "write", false)
		args["environmentId"] = envID
		ch := callToolAsync(sess, "exec", args)
		p := k.pending(t)
		if strings.Contains(string(p.Item.Payload), apiSecret) {
			t.Fatalf("card payload carries the environment secret: %s", p.Item.Payload)
		}
		k.contractExec(t, "curlEnv", p.Item, flowharness.Replace(srv.URL, "<http>"), flowharness.Replace(srv.Addr, "<addr>"))
		k.answerItems(t, true, p.Item.ID)
		res := wait(t, ch)
		if res.IsError || strings.Contains(text(res), apiSecret) {
			t.Fatalf("curl with environment = error %v %q", res.IsError, text(res))
		}
		seen := ""
		for _, r := range srv.Requests() {
			if r.Path == "/envcheck" {
				seen = r.Header.Get("Authorization")
			}
		}
		if seen != "Bearer "+apiSecret {
			t.Fatalf("server saw Authorization %q, want the environment secret", seen)
		}
		bad := execCall("curl "+srv.URL+"/x", "read", false)
		bad["environmentId"] = "nope"
		if res := callTool(t, sess, "exec", bad); !res.IsError || !strings.Contains(text(res), `no environment "nope"`) {
			t.Fatalf("unknown environment = error %v %q", res.IsError, text(res))
		}
		kube := execCall("kubectl get pods -n default --context kind-dev", "read", false)
		kube["environmentId"] = envID
		if res := callTool(t, sess, "exec", kube); !res.IsError || !strings.Contains(text(res), "environmentId applies to curl only") {
			t.Fatalf("kubectl with environmentId = error %v %q", res.IsError, text(res))
		}
	})

	selectCard := func(t *testing.T, args map[string]any, key string) *mcp.CallToolResult {
		t.Helper()
		ch := callToolAsync(sess, "exec", args)
		p := k.pending(t)
		if !strings.Contains(string(p.Item.Payload), `"select":`) {
			t.Fatalf("card payload has no select line: %s", p.Item.Payload)
		}
		k.contractExec(t, key, p.Item, flowharness.Replace(srv.URL, "<http>"), flowharness.Replace(srv.Addr, "<addr>"))
		k.answerItems(t, true, p.Item.ID)
		return wait(t, ch)
	}
	type selected struct {
		Select struct {
			Mode       string `json:"mode"`
			InputBytes int    `json:"inputBytes"`
			Truncated  bool   `json:"truncated"`
		} `json:"select"`
		Output any    `json:"output"`
		Note   string `json:"note"`
		Status int    `json:"status"`
	}

	t.Run("selectJSON", func(t *testing.T) {
		args := execCall("kubectl get pods -n default --context kind-dev", "read", false)
		args["select"] = ".items[].metadata.name"
		res := callTool(t, sess, "exec", args)
		if res.IsError {
			t.Fatalf("select failed: %s", text(res))
		}
		out := decodeResult[selected](t, res)
		names, _ := out.Output.([]any)
		if out.Select.Mode != "json" || len(names) != 2 || names[0] != "web-1" || names[1] != "web-2" {
			t.Fatalf("select = %+v", out)
		}
		ops := k.opsRecent(t)
		if len(ops) == 0 || ops[0].Command == nil || !strings.HasSuffix(*ops[0].Command, "-o json") {
			t.Fatalf("newest op = %+v, want the argv with -o json", ops[0])
		}
		k.contractExec(t, "selectJSON", out)
	})

	t.Run("selectText", func(t *testing.T) {
		body := hex.EncodeToString([]byte("started\nERROR disk full\nok\nERROR again\n"))
		args := execCall("curl -X POST '"+srv.URL+"/raw?hex="+body+"&ct=text/plain'", "write", false)
		args["select"] = `split("\n") | map(select(test("ERROR")))`
		res := selectCard(t, args, "selectText")
		if res.IsError {
			t.Fatalf("select failed: %s", text(res))
		}
		out := decodeResult[selected](t, res)
		lines, _ := out.Output.([]any)
		if out.Select.Mode != "text" || len(lines) != 2 || lines[0] != "ERROR disk full" || out.Status != 200 {
			t.Fatalf("select = %+v", out)
		}
		k.contractExec(t, "selectTextResult", out)
	})

	t.Run("selectTail", func(t *testing.T) {
		args := execCall("curl -X POST '"+srv.URL+"/lines?n=300000'", "write", false)
		args["select"] = `split("\n") | map(select(. != "")) | [first, last]`
		res := selectCard(t, args, "selectTail")
		if res.IsError {
			t.Fatalf("select failed: %s", text(res))
		}
		out := decodeResult[selected](t, res)
		got, _ := out.Output.([]any)
		if !out.Select.Truncated || len(got) != 2 || got[1] != "line 0300000" || got[0] == "line 0000001" || out.Select.InputBytes > 2<<20 {
			t.Fatalf("select = %+v, want the last lines kept and the first dropped", out)
		}
		if !strings.Contains(out.Note, "last lines kept") {
			t.Fatalf("note = %q", out.Note)
		}
	})

	t.Run("selectHint", func(t *testing.T) {
		args := execCall("curl -X POST '"+srv.URL+"/lines?n=3'", "write", false)
		args["select"] = ".foo"
		res := selectCard(t, args, "selectHint")
		if !res.IsError || !strings.Contains(text(res), `response is text, not JSON; use split("\n") to work with lines`) {
			t.Fatalf("select = error %v %q, want the text hint", res.IsError, text(res))
		}
	})

	t.Run("keepLogin", func(t *testing.T) {
		const token = "t-123"
		args := execCall("curl -X POST "+srv.URL+"/login --json '{\"user\":\"kira\"}'", "write", false)
		args["keep"] = map[string]string{"login": ".token"}
		ch := callToolAsync(sess, "exec", args)
		p := k.pending(t)
		if !strings.Contains(string(p.Item.Payload), `"keeps":["login"]`) || strings.Contains(string(p.Item.Payload), token) {
			t.Fatalf("card payload = %s, want the kept name and no token", p.Item.Payload)
		}
		k.contractExec(t, "keepLogin", p.Item, flowharness.Replace(srv.URL, "<http>"), flowharness.Replace(srv.Addr, "<addr>"))
		k.answerItems(t, true, p.Item.ID)
		res := wait(t, ch)
		if res.IsError || strings.Contains(text(res), token) || !strings.Contains(text(res), `"tempSet":[{"name":"login"`) {
			t.Fatalf("login = error %v %q, want a kept summary and no token", res.IsError, text(res))
		}
		if m, ok := k.app.W.Kept.Meta(externalScope, "login"); !ok || !m.Secret {
			t.Fatalf("kept login = %+v, %v, want a secret", m, ok)
		}

		use := execCall("curl -X POST "+srv.URL+"/echo -H 'Authorization: Bearer {{secret.login}}' --json '{\"a\":1}'", "write", false)
		ch = callToolAsync(sess, "exec", use)
		p = k.pending(t)
		if strings.Contains(string(p.Item.Payload), token) {
			t.Fatalf("use card carries the token: %s", p.Item.Payload)
		}
		k.answerItems(t, true, p.Item.ID)
		if res := wait(t, ch); res.IsError || strings.Contains(text(res), token) {
			t.Fatalf("use = error %v %q", res.IsError, text(res))
		}
		seen := ""
		for _, r := range srv.Requests() {
			if r.Method == "POST" && r.Path == "/echo" && r.Header.Get("Authorization") == "Bearer "+token {
				seen = r.Header.Get("Authorization")
			}
		}
		if seen == "" {
			t.Fatal("the server never saw the kept token")
		}
		for _, op := range k.opsRecent(t) {
			if op.Command != nil && strings.Contains(*op.Command, token) {
				t.Fatalf("op row carries the token: %s", *op.Command)
			}
		}
	})

	t.Run("keepNull", func(t *testing.T) {
		args := execCall("curl -X POST "+srv.URL+"/login --json '{\"user\":\"kira\"}'", "write", false)
		args["keep"] = map[string]string{"gone": ".missing"}
		ch := callToolAsync(sess, "exec", args)
		k.answerItems(t, true, k.pending(t).Item.ID)
		res := wait(t, ch)
		if res.IsError || !strings.Contains(text(res), `"tempNotSet":[{"name":"gone"`) {
			t.Fatalf("keep null = error %v %q, want a refusal naming gone", res.IsError, text(res))
		}
		if _, ok := k.app.W.Kept.Meta(externalScope, "gone"); ok {
			t.Fatal("a null value was stored")
		}
	})

	t.Run("selectOutside", func(t *testing.T) {
		args := execCall("kubectl get pods --bogus --context kind-dev", "read", true)
		args["select"] = "."
		if res := callTool(t, sess, "exec", args); !res.IsError || !strings.Contains(text(res), "select and keep apply to commands in the exec list only") {
			t.Fatalf("outside select = error %v %q", res.IsError, text(res))
		}
		args["select"] = "input"
		if res := callTool(t, sess, "exec", args); !res.IsError || !strings.Contains(text(res), "not valid jq") {
			t.Fatalf("bad select = error %v %q", res.IsError, text(res))
		}
	})

	t.Run("refusals", func(t *testing.T) {
		cases := []struct {
			name, cmd, effect, want string
			outside                 bool
		}{
			{"grammar", "kubectl get pods --bogus -n default --context kind-dev", "read", "Form: kubectl --context CTX [-n NS] get KIND", false},
			{"effect", "kubectl delete pod web-1 -n default --context kind-dev", "read", "effect", false},
			{"reduction", "kubectl get pods $(id) --context kind-dev", "read", "command substitution", true},
			{"pipe", "kubectl get pods --context kind-dev | head", "read", "", false},
		}
		for _, c := range cases {
			res := callTool(t, sess, "exec", execCall(c.cmd, c.effect, c.outside))
			if !res.IsError || !strings.Contains(text(res), c.want) {
				t.Errorf("%s = error %v %q, want an error containing %q", c.name, res.IsError, text(res), c.want)
			}
		}
		if k.queueLen(t) != 0 {
			t.Fatal("a refusal parked an approval")
		}
	})

	t.Run("outside", func(t *testing.T) {
		ch := callToolAsync(sess, "exec", execCall("kubectl get pods --bogus --context kind-dev", "read", true))
		p := k.pending(t)
		if p.Item.Kind != approvals.KindExecRun || !strings.Contains(string(p.Item.Payload), `"outside":true`) {
			t.Fatalf("item = %s %s, want an outside exec.run", p.Item.Kind, p.Item.Payload)
		}
		if n := cardNotes(t, p.Item.Payload); len(n) != 0 {
			t.Fatalf("notes = %v, want none for --bogus", n)
		}
		k.contractExec(t, "outside", p.Item)
		k.answerItems(t, false, p.Item.ID)
		if res := wait(t, ch); !res.IsError {
			t.Fatalf("denied outside command ran: %s", text(res))
		}
	})

	t.Run("outsideNotes", func(t *testing.T) {
		ch := callToolAsync(sess, "exec", execCall("kubectl delete pod web-1 --grace-period=0 --force --context kind-dev", "destructive", true))
		p := k.pending(t)
		var flags []string
		for _, n := range cardNotes(t, p.Item.Payload) {
			flags = append(flags, n.Flag)
			if n.Tone != execcmd.ToneError {
				t.Fatalf("note %s tone = %q, want error", n.Flag, n.Tone)
			}
		}
		if strings.Join(flags, ",") != "--grace-period,--force" {
			t.Fatalf("notes = %v, want --grace-period and --force", flags)
		}
		assertNoteArgs(t, p.Item.Payload, "--grace-period", "--force")
		var op viewPayload
		if err := json.Unmarshal(p.Item.Payload, &op); err != nil || op.View == nil {
			t.Fatalf("outside payload has no view: %v %s", err, p.Item.Payload)
		}
		const cmd = "kubectl delete pod web-1 --grace-period=0 --force --context kind-dev"
		if got := strings.Join(rawLines(op.View), "\n"); got != "kubectl delete pod web-1\n--grace-period=0\n--force\n--context kind-dev" || op.Raw != cmd {
			t.Fatalf("outside view lines %q raw %q, want the formatted view and the verbatim command", got, op.Raw)
		}
		k.contractExec(t, "outsideNotes", p.Item)
		k.answerItems(t, false, p.Item.ID)
		if res := wait(t, ch); !res.IsError {
			t.Fatalf("denied outside command ran: %s", text(res))
		}
	})
	kubeRules := func(t *testing.T, key string, rules ...execrules.Rule) {
		setRules(t, key, rules)
		t.Cleanup(func() { setRules(t, "", []execrules.Rule{}) })
	}
	kubeTarget := []string{"kind-dev"}

	t.Run("ruleDenyKube", func(t *testing.T) {
		kubeRules(t, "ruleDenyKube", rule("deny", "kubectl", []string{"delete"}, kubeTarget, anyOf))
		ran := len(k.opsRecent(t))
		res := callTool(t, sess, "exec", execCall("kubectl delete pod web-1 -n default --context kind-dev", "destructive", false))
		if !res.IsError || !strings.Contains(text(res), `kubectl delete on context kind-dev (destructive) is denied by the exec rule "deny kubectl delete on kind-dev"`) {
			t.Fatalf("deny rule = error %v %q", res.IsError, text(res))
		}
		if k.queueLen(t) != 0 || len(k.opsRecent(t)) != ran {
			t.Fatal("a denied command raised an approval or ran")
		}
		k.contractExec(t, "ruleDenyKube", map[string]string{"error": text(res)})
	})

	t.Run("ruleAllowKubeWrite", func(t *testing.T) {
		kubeRules(t, "ruleAllowKubeWrite", rule("allow", "kubectl", []string{"scale"}, []string{"kind-*"}, []string{"write"}))
		res := callTool(t, sess, "exec", execCall("kubectl scale deployment web --replicas=2 -n default --context kind-dev", "write", false))
		if res.IsError || !strings.Contains(text(res), "scaled") {
			t.Fatalf("allowed write = error %v %q", res.IsError, text(res))
		}
		if k.queueLen(t) != 0 {
			t.Fatal("an allow rule still raised an approval")
		}
		k.contractExec(t, "ruleAllowKubeWrite", map[string]string{"stdout": "scaled"})
	})

	t.Run("ruleAskBeatsDefault", func(t *testing.T) {
		kubeRules(t, "ruleAskBeatsDefault", rule("ask", "kubectl", []string{"get"}, kubeTarget, anyOf))
		ch := callToolAsync(sess, "exec", execCall("kubectl get pods -n default --context kind-dev", "read", false))
		p := k.pending(t)
		if p.Item.Kind != approvals.KindExecRun {
			t.Fatalf("item = %s, want an exec.run card for an ask rule over the allow default", p.Item.Kind)
		}
		k.answerItems(t, true, p.Item.ID)
		if res := wait(t, ch); res.IsError {
			t.Fatalf("asked read = %s", text(res))
		}
	})

	t.Run("ruleDenyBeatsAllow", func(t *testing.T) {
		kubeRules(t, "ruleDenyBeatsAllow", rule("allow", "kubectl", anyOf, anyOf, anyOf), rule("deny", "kubectl", []string{"delete"}, anyOf, anyOf))
		res := callTool(t, sess, "exec", execCall("kubectl delete pod web-1 -n default --context kind-dev", "destructive", false))
		if !res.IsError || !strings.Contains(text(res), "is denied by the exec rule") {
			t.Fatalf("delete = error %v %q, want a deny", res.IsError, text(res))
		}
		if res := callTool(t, sess, "exec", execCall("kubectl get pods -n default --context kind-dev", "read", false)); res.IsError || k.queueLen(t) != 0 {
			t.Fatalf("get = error %v %q queue %d, want it to run unasked", res.IsError, text(res), k.queueLen(t))
		}
	})

	t.Run("defaultDeny", func(t *testing.T) {
		defaults := map[string]execcmd.Levels{"kubectl": {Read: execcmd.Ask, Write: execcmd.Ask, Destructive: execcmd.Deny}}
		args := bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecDefaults: &defaults}}}
		if _, err := k.app.W.Settings.Set(args); err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() {
			k.setDefaults(t, nil)
		})
		k.contractExec(t, "args:SettingsService.Set#defaultDeny", args)
		res := callTool(t, sess, "exec", execCall("kubectl delete pod web-1 -n default --context kind-dev", "destructive", false))
		if !res.IsError || !strings.Contains(text(res), "kubectl destructive commands are denied by default in Settings (Studio MCP, Exec)") {
			t.Fatalf("default deny = error %v %q", res.IsError, text(res))
		}
		if k.queueLen(t) != 0 {
			t.Fatal("a default-denied command raised an approval")
		}
		k.contractExec(t, "defaultDeny", map[string]string{"error": text(res)})
	})

	t.Run("rulesInvalid", func(t *testing.T) {
		tx, err := k.app.W.Settings.Deps.Repos.Settings.DB.Begin()
		if err != nil {
			t.Fatal(err)
		}
		if err := appsettings.UpsertLeaf(tx, "dbMcp.execRules", map[string]int{"x": 1}); err != nil {
			t.Fatal(err)
		}
		if err := tx.Commit(); err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() { setRules(t, "", []execrules.Rule{}) })
		all, err := k.app.W.Settings.GetAll()
		if err != nil || !all.DbMcp.ExecRulesInvalid {
			t.Fatalf("settings = %+v, %v, want execRulesInvalid", all.DbMcp, err)
		}
		res := callTool(t, sess, "exec", execCall("kubectl get pods -n default --context kind-dev", "read", false))
		if !res.IsError || !strings.Contains(text(res), "the exec rules in Settings could not be read; ask the user to replace them") {
			t.Fatalf("invalid rules = error %v %q", res.IsError, text(res))
		}
		k.contractExec(t, "rulesInvalid", map[string]any{"error": text(res), "invalid": all.DbMcp.ExecRulesInvalid})
	})

	t.Run("unknownDeny", func(t *testing.T) {
		deny := "deny"
		set := func(v string) bridge.SettingsSetArgs {
			args := bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecUnknown: &v}}}
			if _, err := k.app.W.Settings.Set(args); err != nil {
				t.Fatal(err)
			}
			return args
		}
		k.contractExec(t, "args:SettingsService.Set#execUnknown", set(deny))
		t.Cleanup(func() { _ = set("ask") })
		res := callTool(t, sess, "exec", execCall("kubectl get pods --bogus --context kind-dev", "read", true))
		if !res.IsError || !strings.Contains(text(res), "outside the exec list (curl, docker, gh, git, kubectl) are denied in Settings") {
			t.Fatalf("unknown deny = error %v %q", res.IsError, text(res))
		}
		if k.queueLen(t) != 0 {
			t.Fatal("a denied outside command raised an approval")
		}
		k.contractExec(t, "unknownDeny", map[string]string{"error": text(res)})
	})

	t.Run("cliList", func(t *testing.T) {
		res, err := k.app.W.DbMcp.ExecTools(ctx, bridge.ExecToolsArgs{})
		if err != nil {
			t.Fatal(err)
		}
		by := map[string]bridge.ExecTool{}
		for _, tool := range res.Tools {
			by[tool.Binary] = tool
		}
		curl, kubectl := by["curl"], by["kubectl"]
		// docker and gh depend on the machine's PATH here; TestExecCLI covers them.
		res.Tools = []bridge.ExecTool{curl, kubectl}
		if len(by) < 2 || kubectl.Binary == "" || !curl.Builtin || curl.Status.Kind != "builtin" || curl.Target != "host" {
			t.Fatalf("tools = %+v, want builtin curl and kubectl", res.Tools)
		}
		if kubectl.Status.Kind != "ok" || kubectl.Status.Version != "1.31.0" || kubectl.Target != "name" || len(kubectl.Setup.Steps) == 0 {
			t.Fatalf("kubectl = %+v, want installed 1.31.0", kubectl)
		}
		probed := false
		for n := 1; n < 10 && !probed; n++ {
			if b, err := os.ReadFile(filepath.Join(k.app.FakeDir, "kubectl-"+string(rune('0'+n))+".args")); err == nil {
				probed = strings.Contains(string(b), "version\n--client")
			}
		}
		if !probed {
			t.Fatal("kubectl was never asked for its version")
		}
		k.contractExec(t, "cliList", res, flowharness.Replace(k.app.BinDir, "<bin>"))
	})

	t.Run("cliMissing", func(t *testing.T) {
		prev := k.app.W.DbMcp.ExecEnv
		empty := t.TempDir()
		k.app.W.DbMcp.ExecEnv = func() execcmd.Env { return execcmd.Env{Path: empty} }
		t.Cleanup(func() { k.app.W.DbMcp.ExecEnv = prev })
		res, err := k.app.W.DbMcp.ExecTools(ctx, bridge.ExecToolsArgs{})
		if err != nil {
			t.Fatal(err)
		}
		var shown []bridge.ExecTool
		for _, tool := range res.Tools {
			if tool.Binary == "curl" || tool.Binary == "kubectl" {
				shown = append(shown, tool)
			}
			if tool.Binary == "kubectl" && (tool.Status.Kind != "notFound" || tool.Status.Reason == "") {
				t.Fatalf("kubectl status = %+v, want notFound with a reason", tool.Status)
			}
		}
		res.Tools = shown
		k.contractExec(t, "cliMissing", res)
	})

	kinds := map[string]int{}
	for _, r := range k.opsRecent(t) {
		if r.Category == "exec" {
			kinds[r.Kind]++
		}
	}
	if kinds["kubectl"] < 2 {
		t.Errorf("op kinds = %v, want exec rows for the kubectl runs", kinds)
	}
}

func (k *execFixture) contractExec(t *testing.T, key string, got any, extra ...flowharness.ContractOption) {
	t.Helper()
	opts := append([]flowharness.ContractOption{
		flowharness.Replace(k.cfg, "<kubeconfig>"),
		flowharness.Mask("id", "clusterId", "requestId", "connectionId", "expiresAtMs", "createdAt", "expiresAt", "startedAt", "durationMs"),
	}, extra...)
	k.app.Contract(t, execScenario, key, got, opts...)
}
