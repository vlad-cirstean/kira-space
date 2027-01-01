package dbmcpflow

import (
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

const execKubeSelectKey = "e2e-exec-kube-select"

// TestE2EExecKubeSelect: kubectl output narrowed with select, kept with keep, then read by a later
// curl as {{secret.pod}}; UI half: tests/ui/studio/e2e-exec-kube-select.spec.ts.
func TestE2EExecKubeSelect(t *testing.T) {
	k := newExecFixture(t)
	k.captureLog(t)
	k.app.Scenario(fakeagent.Scenario{Kubectl: []fakeagent.KubectlRule{
		{Match: "get pods", Stdout: `{"items":[{"metadata":{"name":"web-1"}},{"metadata":{"name":"web-2"}}]}`},
	}})
	srv, sess, envID := k.execSetup(t, "127.0.0.1", false)
	rules := []execrules.Rule{{Action: "ask", Tool: "kubectl", Verbs: []string{"*"}, Targets: []string{"*"}, Effects: []string{"*"}}}
	if _, err := k.app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecRules: &rules}}}); err != nil {
		t.Fatal(err)
	}
	opts := append(k.e2eOpts(srv.URL), urlMasks(srv.URL)[1])

	t.Run("a pod list is narrowed and its first name kept", func(t *testing.T) {
		args := execCall("kubectl get pods -n default --context kind-dev -o json", "read", false)
		args["select"] = ".items | map(.metadata.name)"
		args["keep"] = map[string]string{"pod": ".items[0].metadata.name"}
		pending := callToolAsync(sess, "exec", args)
		req := k.pending(t)
		if req.Item.Kind != approvals.KindExecRun || !strings.Contains(string(req.Item.Payload), `"keeps":["pod"]`) {
			t.Fatalf("item = %s %s, want an exec.run card naming the keep", req.Item.Kind, req.Item.Payload)
		}
		k.app.Contract(t, execKubeSelectKey, "ApprovalsService.List#list", []approvals.Item{req.Item}, opts...)
		k.app.Contract(t, execKubeSelectKey, "args:ApprovalsService.Answer#list", approvals.AnswerArgs{IDs: []string{req.Item.ID}, Approve: true})
		k.answerItems(t, true, req.Item.ID)
		res := wait(t, pending)
		if res.IsError || !strings.Contains(text(res), "web-2") || !strings.Contains(text(res), `"tempSet":[{"name":"pod"`) {
			t.Fatalf("list = error %v %q, want the selected names and a kept summary", res.IsError, text(res))
		}
		if e, ok := k.keptValue(t, "pod"); !ok || !e.Secret || string(e.Value) != `"web-1"` {
			t.Fatalf("pod = %+v ok=%v, want a secret web-1", e.Meta, ok)
		}
	})

	t.Run("a later curl reads the pod without the agent seeing it", func(t *testing.T) {
		k.patchRules(t, []execrules.Rule{})
		args := execCurlArgs(envID, curlCmd("GET", srv.URL+"/echo", hdr("X-Pod", "{{secret.pod}}")))
		pending := callToolAsync(sess, "exec", args)
		req := k.pending(t)
		ro := slices.Concat(opts, []wireapp.ContractOption{flowtest.Replace(k.keptID(t, externalScope, "pod"), "kv_pod")})
		k.app.Contract(t, execKubeSelectKey, "ApprovalsService.List#curl", []approvals.Item{req.Item}, ro...)
		k.answerItems(t, true, req.Item.ID)
		res := wait(t, pending)
		if res.IsError || strings.Contains(text(res), "web-1") {
			t.Fatalf("curl = error %v %q, want a result with the pod masked", res.IsError, text(res))
		}
		seen := srv.Requests()
		if last := seen[len(seen)-1]; last.Header.Get("X-Pod") != "web-1" {
			t.Fatalf("server saw %+v, want the pod name in the header", last)
		}
	})
}
