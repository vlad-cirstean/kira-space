package dbmcpflow

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

const secretJSON = `{"apiVersion":"v1","kind":"Secret","metadata":{"name":"db","namespace":"default","annotations":{"kubectl.kubernetes.io/last-applied-configuration":"{\"data\":{\"pw\":\"c3VwZXI=\"}}"}},"data":{"pw":"c3VwZXI="},"type":"Opaque"}`

// TestExecKube covers kubectl reached through exec after the cluster module: contexts, per-context rules,
// Secret redaction, api-resources and the op row of a run.
func TestExecKube(t *testing.T) {
	k := newExecFixture(t)
	k.app.Scenario(fakeagent.Scenario{Kubectl: []fakeagent.KubectlRule{
		{Match: "config get-contexts", Stdout: "kind-dev\nprod-eu\n"},
		{Match: "api-resources", Stdout: "NAME SHORTNAMES APIVERSION NAMESPACED KIND\npods po v1 true Pod\n"},
		{Match: "get secret db gone", Stdout: `{"apiVersion":"v1","kind":"List","items":[` + secretJSON + `]}`, Stderr: `Error from server (NotFound): secrets "gone" not found`, Exit: 1},
		{Match: "get secret db", Stdout: secretJSON},
		{Match: "get pods", Stdout: "NAME READY\nweb-1 1/1\n"},
		{Match: "logs big", Stdout: strings.Repeat("log line\n", 400000)},
	}})
	on := true
	if _, err := k.app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecTool: &on}}}); err != nil {
		t.Fatal(err)
	}
	sess := k.externalSession(t)
	setRules := func(t *testing.T, rules []execrules.Rule) {
		t.Helper()
		if _, err := k.app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecRules: &rules}}}); err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() {
			empty := []execrules.Rule{}
			_, _ = k.app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecRules: &empty}}})
		})
	}
	anyOf := []string{"*"}

	t.Run("contexts", func(t *testing.T) {
		res := callTool(t, sess, "exec", execCall("kubectl config get-contexts", "read", false))
		if res.IsError {
			t.Fatalf("get-contexts = %s", text(res))
		}
		out := decodeResult[struct {
			Stdout string `json:"stdout"`
		}](t, res)
		if !strings.Contains(out.Stdout, "prod-eu") || k.queueLen(t) != 0 {
			t.Fatalf("contexts = %q, queue %d, want both contexts without a prompt", out.Stdout, k.queueLen(t))
		}
		k.app.Contract(t, "dbmcp-exec-kube", "contexts", out)
	})

	t.Run("perContext", func(t *testing.T) {
		setRules(t, []execrules.Rule{
			{Action: execcmd.Allow, Tool: "kubectl", Verbs: []string{"get"}, Targets: []string{"kind-dev"}, Effects: []string{"read"}},
			{Action: execcmd.Ask, Tool: "kubectl", Verbs: anyOf, Targets: []string{"prod-*"}, Effects: anyOf},
		})
		if res := callTool(t, sess, "exec", execCall("kubectl get pods -n default --context kind-dev", "read", false)); res.IsError || k.queueLen(t) != 0 {
			t.Fatalf("allowed context = error %v %q queue %d", res.IsError, text(res), k.queueLen(t))
		}
		ch := callToolAsync(sess, "exec", execCall("kubectl get pods -n default --context prod-eu", "read", false))
		p := k.pending(t)
		if p.Item.Kind != approvals.KindExecRun {
			t.Fatalf("prod context item = %s, want exec.run", p.Item.Kind)
		}
		k.answerItems(t, false, p.Item.ID)
		if res := wait(t, ch); !res.IsError {
			t.Fatal("a denied prod read still ran")
		}
	})

	t.Run("secretRedacted", func(t *testing.T) {
		setRules(t, []execrules.Rule{{Action: execcmd.Allow, Tool: "kubectl", Verbs: anyOf, Targets: anyOf, Effects: anyOf}})
		const cmd = "kubectl get secret db -n default --context kind-dev -o yaml"
		res := callTool(t, sess, "exec", execCall(cmd, "read", false))
		if res.IsError {
			t.Fatalf("get secret = %s", text(res))
		}
		out := decodeResult[struct {
			Stdout string `json:"stdout"`
		}](t, res).Stdout
		if strings.Contains(out, "c3VwZXI=") || !strings.Contains(out, execcmd.Redacted) {
			t.Fatalf("secret output leaked or lacks the marker: %s", out)
		}
		sel := execCall(cmd, "read", false)
		sel["select"] = ".data.pw"
		if res := callTool(t, sess, "exec", sel); res.IsError || strings.Contains(text(res), "c3VwZXI=") {
			t.Fatalf("select over a secret = error %v %q", res.IsError, text(res))
		}
		if res := callTool(t, sess, "exec", execCall("kubectl describe secret db -n default --context kind-dev", "read", false)); !res.IsError || !strings.Contains(text(res), "describe secret is not supported") {
			t.Fatalf("describe secret = error %v %q", res.IsError, text(res))
		}
		if res := callTool(t, sess, "exec", execCall("kubectl get secret db -n default --context kind-dev -o jsonpath={.data.pw}", "read", false)); !res.IsError {
			t.Fatalf("jsonpath over a secret ran: %q", text(res))
		}
		for _, form := range []string{"-A -o yaml", "--output=yaml"} {
			res := callTool(t, sess, "exec", execCall("kubectl get secret db --context kind-dev "+form, "read", false))
			if res.IsError {
				t.Fatalf("%s = %q", form, text(res))
			}
			got := decodeResult[struct {
				Stdout string `json:"stdout"`
			}](t, res).Stdout
			if strings.Contains(got, "c3VwZXI=") || !strings.Contains(got, execcmd.Redacted) {
				t.Fatalf("%s leaked or lacks the marker: %q", form, got)
			}
		}
		inTask, release := k.studioSession(t, "exec-kube-redirect")
		defer release()
		redir := execCall(cmd+" > s.json", "write", false)
		if res := callTool(t, inTask, "exec", redir); !res.IsError || !strings.Contains(text(res), "redirect cannot take Secret output") {
			t.Fatalf("redirect of a secret ran: error %v %q", res.IsError, text(res))
		}
		k.app.Contract(t, "dbmcp-exec-kube", "secretRedacted", map[string]string{"result": out})
	})

	// kubectl prints the Secrets it found and exits 1 for the missing name: the values stay redacted.
	t.Run("secretRedactedOnFailure", func(t *testing.T) {
		setRules(t, []execrules.Rule{{Action: execcmd.Allow, Tool: "kubectl", Verbs: anyOf, Targets: anyOf, Effects: anyOf}})
		res := callTool(t, sess, "exec", execCall("kubectl get secret db gone -n default --context kind-dev -o json", "read", false))
		if res.IsError {
			t.Fatalf("get secret = %s", text(res))
		}
		out := decodeResult[struct {
			ExitCode int    `json:"exitCode"`
			Stdout   string `json:"stdout"`
			Stderr   string `json:"stderr"`
		}](t, res)
		if out.ExitCode != 1 || !strings.Contains(out.Stderr, "NotFound") || strings.Contains(text(res), "c3VwZXI=") || !strings.Contains(out.Stdout, execcmd.Redacted) {
			t.Fatalf("failed secret get = %s, want exit 1, the error and a redacted List", text(res))
		}
	})

	// A raw command is judged by what it reaches: flags that move the target make it unreadable, and a flag the
	// table does not know may swallow the verb, so a verb-specific deny still applies.
	t.Run("outsideHonorsDenyRules", func(t *testing.T) {
		setRules(t, []execrules.Rule{
			{Action: execcmd.Deny, Tool: "kubectl", Verbs: anyOf, Targets: []string{"prod-*"}, Effects: anyOf},
			{Action: execcmd.Deny, Tool: "kubectl", Verbs: []string{"delete"}, Targets: []string{"stage-1"}, Effects: anyOf},
		})
		for _, c := range []struct{ cmd, want string }{
			{"kubectl --context dev --cluster prod-1 --user prod-1-admin delete pod web", "the target of this raw command cannot be read"},
			{"kubectl --context dev --kubeconfig /tmp/prod.yaml delete pod web", "the target of this raw command cannot be read"},
			{"kubectl --context stage-1 --insecure-skip-tls-verify delete pod get", `denied by the exec rule`},
		} {
			res := callTool(t, sess, "exec", execCall(c.cmd, "destructive", true))
			if !res.IsError || !strings.Contains(text(res), c.want) || k.queueLen(t) != 0 {
				t.Fatalf("%s = error %v %q (queue %d), want %q and no card", c.cmd, res.IsError, text(res), k.queueLen(t), c.want)
			}
		}
	})

	t.Run("oneRedirectOnly", func(t *testing.T) {
		inTask, release := k.studioSession(t, "exec-kube-two-redirects")
		defer release()
		res := callTool(t, inTask, "exec", execCall("kubectl get pods -n default --context kind-dev > a.txt > b.txt", "write", false))
		if !res.IsError || !strings.Contains(text(res), "only one > or >> redirect is allowed") {
			t.Fatalf("two redirects = error %v %q, want a refusal", res.IsError, text(res))
		}
	})

	// The file takes the output, so select has nothing to read: refused before the command runs.
	t.Run("selectWithRedirectRefused", func(t *testing.T) {
		inTask, release := k.studioSession(t, "exec-kube-select-redirect")
		defer release()
		call := execCall("kubectl get pods -n default --context kind-dev > pods.json", "write", false)
		call["select"] = ".items"
		res := callTool(t, inTask, "exec", call)
		if !res.IsError || !strings.Contains(text(res), "select and keep read the response, which a redirect takes") {
			t.Fatalf("select with a redirect = error %v %q, want a refusal", res.IsError, text(res))
		}
		if _, err := os.Stat(filepath.Join(k.app.Work, "pods.json")); err == nil {
			t.Fatal("pods.json was written by a refused call")
		}
	})

	t.Run("longRedirectRefused", func(t *testing.T) {
		setRules(t, []execrules.Rule{{Action: execcmd.Allow, Tool: "kubectl", Verbs: anyOf, Targets: anyOf, Effects: anyOf}})
		inTask, release := k.studioSession(t, "exec-kube-long")
		defer release()
		res := callTool(t, inTask, "exec", execCall("kubectl logs big -n default --context kind-dev > big.log", "write", false))
		if !res.IsError || !strings.Contains(text(res), "is not written") {
			t.Fatalf("redirect of 3 MiB = error %v %q, want a refusal", res.IsError, text(res))
		}
		if _, err := os.Stat(filepath.Join(k.app.Work, "big.log")); err == nil {
			t.Fatal("big.log holds the tail of a cut stream")
		}
	})

	t.Run("clusterRefused", func(t *testing.T) {
		res := callTool(t, sess, "exec", execCall("kubectl get secret db --context kind-dev -Aoyaml", "read", false))
		if !res.IsError || !strings.Contains(text(res), "write each flag as its own word (-A -o yaml)") {
			t.Fatalf("-Aoyaml = error %v %q, want the one-flag-per-word refusal", res.IsError, text(res))
		}
	})

	// One typed view: the card carries the command, its redirect and the kinds it creates, nothing twice.
	t.Run("oneView", func(t *testing.T) {
		setRules(t, nil)
		manifest := "kind: Deployment\nmetadata:\n  name: api\n---\nkind: Service\nmetadata:\n  name: api\n"
		if err := os.WriteFile(filepath.Join(k.app.Work, "k.yaml"), []byte(manifest), 0o600); err != nil {
			t.Fatal(err)
		}
		inTask, release := k.studioSession(t, "exec-kube-oneview")
		defer release()
		ch := callToolAsync(inTask, "exec", execCall("kubectl apply -f k.yaml -n default --context kind-dev > out.txt", "write", false))
		p := k.pending(t)
		var card map[string]any
		if err := json.Unmarshal(p.Item.Payload, &card); err != nil {
			t.Fatal(err)
		}
		for _, gone := range []string{"summary", "details", "context", "repo", "stages"} {
			if _, ok := card[gone]; ok {
				t.Errorf("payload still carries %q: %s", gone, p.Item.Payload)
			}
		}
		st := firstStage(t, p.Item.Payload)
		if st.View == nil || !strings.HasSuffix(st.View.Raw, " > out.txt") {
			t.Fatalf("stage = %+v, want the redirect in the view", st)
		}
		if out := fieldText(field(t, st.View, "writesTo")); out != "out.txt" {
			t.Fatalf("writesTo = %q", out)
		}
		facts, _ := card["facts"].([]any)
		if len(facts) != 1 || !strings.Contains(fmt.Sprint(facts[0]), "Creates or updates: Deployment, Service.") {
			t.Fatalf("facts = %v", card["facts"])
		}
		k.contractExec(t, "oneView", p.Item)
		k.answerItems(t, false, p.Item.ID)
		if res := wait(t, ch); !res.IsError {
			t.Fatalf("denied apply ran: %s", text(res))
		}
	})

	t.Run("apiResources", func(t *testing.T) {
		res := callTool(t, sess, "exec", execCall("kubectl api-resources --context kind-dev", "read", false))
		if res.IsError || !strings.Contains(text(res), "Pod") {
			t.Fatalf("api-resources = error %v %q", res.IsError, text(res))
		}
	})

	t.Run("opRows", func(t *testing.T) {
		before, err := k.app.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 200})
		if err != nil {
			t.Fatal(err)
		}
		callTool(t, sess, "exec", execCall("kubectl get pods -n default --context kind-dev", "read", false))
		after, err := k.app.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 200})
		if err != nil {
			t.Fatal(err)
		}
		if len(after) != len(before)+1 {
			t.Fatalf("a run wrote %d op rows, want 1", len(after)-len(before))
		}
		row := after[0]
		if row.Category != "exec" || row.Kind != "kubectl" || row.Command == nil || !strings.HasPrefix(*row.Command, "kubectl get pods") {
			t.Fatalf("op row = kind %q command %v, want an exec row for the kubectl command", row.Kind, row.Command)
		}
	})
}
