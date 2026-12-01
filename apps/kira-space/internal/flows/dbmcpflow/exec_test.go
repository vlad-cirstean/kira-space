package dbmcpflow

import (
	"encoding/hex"
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apiaccess"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/kubernetes"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/approvals"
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

func (k *kubeFixture) kubectlArgs(t *testing.T, n int) string {
	t.Helper()
	b, err := os.ReadFile(filepath.Join(k.app.FakeDir, "kubectl-"+string(rune('0'+n))+".args"))
	if err != nil {
		t.Fatalf("kubectl call %d not recorded: %v", n, err)
	}
	return string(b)
}

func execAllow() kubernetes.McpSettings {
	return kubernetes.McpSettings{Enabled: true, Approval: "allow", Review: "inherit", Exec: execDefaults}
}

func TestExecTool(t *testing.T) {
	k := newKubeFixture(t)
	k.app.Scenario(fakeagent.Scenario{Kubectl: []fakeagent.KubectlRule{
		{Match: "-o json", Stdout: `{"items":[{"metadata":{"name":"web-1"}},{"metadata":{"name":"web-2"}}]}`},
		{Match: "get pods", Stdout: "NAME READY\nweb-1 1/1\n"},
		{Match: "delete pod", Stdout: "pod \"web-1\" deleted\n"},
		{Match: "scale", Stdout: "deployment.apps/web scaled\n"},
	}})
	k.setMcp(t, "kind-dev", on("allow"))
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

	t.Run("destructive", func(t *testing.T) {
		ch := callToolAsync(sess, "exec", execCall("kubectl delete pod web-1 -n default --context kind-dev", "destructive", false))
		p := k.pending(t)
		if p.Item.Kind != approvals.KindExecRun || p.Class != "destructive" {
			t.Fatalf("item = kind %s class %s, want exec.run destructive", p.Item.Kind, p.Class)
		}
		k.contractExec(t, "destructive", p.Item)
		k.answerItems(t, true, p.Item.ID)
		res := wait(t, ch)
		if res.IsError || !strings.Contains(text(res), "deleted") {
			t.Fatalf("destructive = %q", text(res))
		}
	})

	t.Run("curlWrite", func(t *testing.T) {
		cmd := "curl -X POST --url " + srv.URL + "/echo -H 'Authorization: Bearer {{secret.tok}}' --json '{\"a\":1}'"
		ch := callToolAsync(sess, "exec", execCall(cmd, "write", false))
		p := k.pending(t)
		if p.Item.Kind != approvals.KindExecRun || strings.Contains(string(p.Item.Payload), "tok-exec-secret") {
			t.Fatalf("item = %s %s", p.Item.Kind, p.Item.Payload)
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

	setRules := func(t *testing.T, rules []apiaccess.Rule) {
		t.Helper()
		if _, err := k.app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{APIRules: &rules}}}); err != nil {
			t.Fatal(err)
		}
	}

	t.Run("curlDenyRule", func(t *testing.T) {
		setRules(t, []apiaccess.Rule{{Effect: "deny", Hosts: []string{"127.0.0.1"}, Methods: []string{"*"}}})
		t.Cleanup(func() { setRules(t, nil) })
		before := len(srv.Requests())
		res := callTool(t, sess, "exec", execCall("curl --url "+srv.URL+"/denied", "read", false))
		if !res.IsError || !strings.Contains(text(res), "is denied by the API access rule") {
			t.Fatalf("deny rule = error %v %q", res.IsError, text(res))
		}
		if k.queueLen(t) != 0 || len(srv.Requests()) != before {
			t.Fatal("a denied curl raised an approval or reached the server")
		}
		k.contractExec(t, "curlDenyRule", map[string]string{"error": text(res)}, flowharness.Replace(srv.Addr, "<addr>"))
	})

	t.Run("curlAllowRule", func(t *testing.T) {
		setRules(t, []apiaccess.Rule{{Effect: "allow", Hosts: []string{"127.0.0.1"}, Methods: []string{"POST"}}})
		t.Cleanup(func() { setRules(t, nil) })
		res := callTool(t, sess, "exec", execCall("curl -X POST --url "+srv.URL+"/allowed --json '{\"a\":1}'", "write", false))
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

	t.Run("curlEnv", func(t *testing.T) {
		k.base = srv.URL
		envID := k.apiEnv(t, "127.0.0.1", false)
		cmd := "curl -X POST --url " + srv.URL + "/envcheck -H 'Authorization: Bearer {{token}}' --json '{\"a\":1}'"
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
		bad := execCall("curl --url "+srv.URL+"/x", "read", false)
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
		args := execCall("curl -X POST --url '"+srv.URL+"/raw?hex="+body+"&ct=text/plain'", "write", false)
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
		args := execCall("curl -X POST --url '"+srv.URL+"/lines?n=300000'", "write", false)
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
		args := execCall("curl -X POST --url '"+srv.URL+"/lines?n=3'", "write", false)
		args["select"] = ".foo"
		res := selectCard(t, args, "selectHint")
		if !res.IsError || !strings.Contains(text(res), `response is text, not JSON; use split("\n") to work with lines`) {
			t.Fatalf("select = error %v %q, want the text hint", res.IsError, text(res))
		}
	})

	t.Run("keepLogin", func(t *testing.T) {
		const token = "t-123"
		args := execCall("curl -X POST --url "+srv.URL+"/login --json '{\"user\":\"kira\"}'", "write", false)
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

		use := execCall("curl -X POST --url "+srv.URL+"/echo -H 'Authorization: Bearer {{secret.login}}' --json '{\"a\":1}'", "write", false)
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
		args := execCall("curl -X POST --url "+srv.URL+"/login --json '{\"user\":\"kira\"}'", "write", false)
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
		if res := callTool(t, sess, "exec", args); !res.IsError || !strings.Contains(text(res), "select and keep apply to kubectl and curl only") {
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
			{"grammar", "kubectl get pods --bogus -n default --context kind-dev", "read", "Supported:", false},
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
		k.contractExec(t, "outside", p.Item)
		k.answerItems(t, false, p.Item.ID)
		if res := wait(t, ch); !res.IsError {
			t.Fatalf("denied outside command ran: %s", text(res))
		}
	})
	levels := func(l kubernetes.ExecLevels) kubernetes.McpSettings {
		m := execAllow()
		m.Exec = l
		return m
	}

	t.Run("kubeLevelDeny", func(t *testing.T) {
		k.setMcp(t, "kind-dev", levels(kubernetes.ExecLevels{Read: "allow", Write: "prompt", Destructive: "deny"}))
		t.Cleanup(func() { k.setMcp(t, "kind-dev", execAllow()) })
		ran := len(k.opsRecent(t))
		res := callTool(t, sess, "exec", execCall("kubectl delete pod web-1 -n default --context kind-dev", "destructive", false))
		if !res.IsError || !strings.Contains(text(res), "denies destructive commands through exec") {
			t.Fatalf("deny level = error %v %q", res.IsError, text(res))
		}
		if k.queueLen(t) != 0 || len(k.opsRecent(t)) != ran {
			t.Fatal("a denied command raised an approval or ran")
		}
		k.contractExec(t, "kubeLevelDeny", map[string]string{"error": text(res)})
	})

	t.Run("kubeLevelAllowWrite", func(t *testing.T) {
		k.setMcp(t, "kind-dev", levels(kubernetes.ExecLevels{Read: "allow", Write: "allow", Destructive: "prompt"}))
		t.Cleanup(func() { k.setMcp(t, "kind-dev", execAllow()) })
		res := callTool(t, sess, "exec", execCall("kubectl scale deployment web --replicas=2 -n default --context kind-dev", "write", false))
		if res.IsError || !strings.Contains(text(res), "scaled") {
			t.Fatalf("allowed write = error %v %q", res.IsError, text(res))
		}
		if k.queueLen(t) != 0 {
			t.Fatal("an allow level still raised an approval")
		}
		k.contractExec(t, "kubeLevelAllowWrite", map[string]string{"stdout": "scaled"})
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
		if !res.IsError || !strings.Contains(text(res), "outside the kubectl and curl subset are denied in Settings") {
			t.Fatalf("unknown deny = error %v %q", res.IsError, text(res))
		}
		if k.queueLen(t) != 0 {
			t.Fatal("a denied outside command raised an approval")
		}
		k.contractExec(t, "unknownDeny", map[string]string{"error": text(res)})
	})

	kinds := map[string]int{}
	for _, r := range k.opsRecent(t) {
		kinds[r.Kind]++
	}
	if kinds["kubernetes"] < 2 {
		t.Errorf("op kinds = %v, want kubernetes rows for the kubectl runs", kinds)
	}
}

func (k *kubeFixture) contractExec(t *testing.T, key string, got any, extra ...flowharness.ContractOption) {
	t.Helper()
	opts := append([]flowharness.ContractOption{
		flowharness.Replace(k.fake.URL, "<kube>"), flowharness.Replace(k.cfg, "<kubeconfig>"),
		flowharness.Mask("id", "clusterId", "requestId", "connectionId", "expiresAtMs", "createdAt", "expiresAt", "startedAt", "durationMs"),
	}, extra...)
	k.app.Contract(t, execScenario, key, got, opts...)
}
