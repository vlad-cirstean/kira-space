package dbmcpflow

import (
	"encoding/json"
	"reflect"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/approvals"
)

// Backend half of tests/ui/studio/e2e-review-request.spec.ts (contract e2e-review-request): a held result of
// a curl call, a database read and a kubectl command carries the request the prompt showed. The UI half
// opens the Request section of each review and compares it to the card.

const reviewRequestKey = "e2e-review-request"

// fields decodes the named top-level keys of an item payload.
func fields(t *testing.T, it approvals.Item, keys ...string) map[string]any {
	t.Helper()
	var all map[string]any
	if err := json.Unmarshal(it.Payload, &all); err != nil {
		t.Fatal(err)
	}
	out := map[string]any{}
	for _, k := range keys {
		out[k] = all[k]
	}
	return out
}

// nestedFields decodes the named keys of the object at the dotted path inside an item payload.
func nestedFields(t *testing.T, it approvals.Item, path string, keys ...string) map[string]any {
	t.Helper()
	var all map[string]any
	if err := json.Unmarshal(it.Payload, &all); err != nil {
		t.Fatal(err)
	}
	cur := all
	for _, p := range strings.Split(path, ".") {
		next, ok := cur[p].(map[string]any)
		if !ok {
			t.Fatalf("payload has no object at %q: %s", path, it.Payload)
		}
		cur = next
	}
	out := map[string]any{}
	for _, k := range keys {
		out[k] = cur[k]
	}
	return out
}

func sameFields(t *testing.T, what string, card, held map[string]any) {
	t.Helper()
	if !reflect.DeepEqual(card, held) {
		t.Fatalf("%s: held request %v, want the prompt's %v", what, held, card)
	}
}

func TestE2EReviewRequestExec(t *testing.T) {
	captureLog(t)
	f := newFixture(t)
	srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
	f.setExecReview(t, "curl", execcmd.ReviewClasses{Read: true, Write: true, Destructive: true})
	opts := append(f.e2eOpts(srv.URL), urlMasks(srv.URL)...)

	args := execCurlArgs(envID, curlCmd("POST", loginURL(srv.URL), hdr("X-Trace", "t-1"), hdr("Authorization", "Bearer {{token}}"), "--data "+sq(`{"a":1}`)))
	pending := callToolAsync(sess, "exec", args)
	card := f.pending(t)
	f.app.Contract(t, reviewRequestKey, "ApprovalsService.List#exec-card", []approvals.Item{card.Item}, opts...)
	f.answerItems(t, true, card.Item.ID)
	h := f.startExecHeldFromQueue(t)
	h.pending = pending

	sameFields(t, "exec method and url", nestedFields(t, card.Item, "request", "method", "url"), nestedFields(t, h.req.Item, "response", "method", "url"))
	sameFields(t, "exec headers, body and variables", nestedFields(t, card.Item, "request", "headers", "body", "variables"),
		nestedFields(t, h.req.Item, "response.request", "headers", "body", "variables"))

	sized := append(slices.Clip(opts), flowharness.Mask("rawBytes", "bytes"))
	f.app.Contract(t, reviewRequestKey, "ApprovalsService.List#exec", []approvals.Item{h.req.Item}, sized...)
	f.app.Contract(t, reviewRequestKey, "DbMcpService.PendingResponse#exec", stableHeld(h.held), opts...)
	f.finish(t, h, false)
}

func TestE2EReviewRequestDB(t *testing.T) {
	captureLog(t)
	f := newFixture(t)
	sess := f.session(t)
	f.mcpSet(t, map[string]string{"read": "prompt", "write": "prompt", "ddl": "deny", "review.read": "review"})
	opts := scriptChainOpts(f, flowharness.Mask("rawBytes", "bytes"))

	pending := callToolAsync(sess, "run_query", f.queryScriptArgs(scriptStmt, "read", keepIDsScript))
	card := f.pending(t)
	if card.Stage != "query" {
		t.Fatalf("pending = %+v, want the query card first", card)
	}
	f.app.Contract(t, reviewRequestKey, "ApprovalsService.List#db-card", []approvals.Item{card.Item}, opts...)
	f.answer(t, true, card.RequestID)
	h := f.startHeldFromQueue(t)

	sameFields(t, "db statement",
		fields(t, card.Item, "statement", "params", "placeholders", "kept"),
		fields(t, h.req.Item, "statement", "params", "placeholders", "kept"))
	f.app.Contract(t, reviewRequestKey, "ApprovalsService.List#db", []approvals.Item{h.req.Item}, opts...)
	f.app.Contract(t, reviewRequestKey, "DbMcpService.PendingResponse#db", stableHeld(h.held), opts...)
	f.answer(t, false, h.req.RequestID)
	wait(t, pending)
}

func TestE2EReviewRequestKubectl(t *testing.T) {
	captureLog(t)
	k := newKubeFixture(t)
	k.app.Scenario(fakeagentScenario())
	k.setMcp(t, "kind-dev", on("allow"))
	k.setExecTool(t, true)
	k.patchRules(t, []execrules.Rule{{Action: execcmd.Ask, Tool: "kubectl", Verbs: []string{"*"}, Targets: []string{"kind-dev"}, Effects: []string{"*"}}})
	sess := k.externalSession(t)
	k.setExecReview(t, "kubectl", execcmd.ReviewClasses{Read: true, Write: true, Destructive: true})
	opts := []flowharness.ContractOption{
		flowharness.Replace(k.fake.URL, "<kube>"), flowharness.Replace(k.cfg, "<kubeconfig>"),
		flowharness.Mask("id", "clusterId", "requestId", "connectionId", "expiresAtMs", "expiresAt", "createdAt", "startedAt", "durationMs", "cwd", "hash", "rawBytes", "bytes"),
	}

	pending := callToolAsync(sess, "exec", execCall("kubectl get pods -n default --context kind-dev", "read", false))
	card := k.pending(t)
	k.app.Contract(t, reviewRequestKey, "ApprovalsService.List#kubectl-card", []approvals.Item{card.Item}, opts...)
	k.answerItems(t, true, card.Item.ID)
	h := k.startExecHeldFromQueue(t)

	var cardArgv, heldCommand []string
	var cp struct{ Stages [][]struct{ Argv []string } }
	var hp struct{ Command []string }
	if err := json.Unmarshal(card.Item.Payload, &cp); err != nil || len(cp.Stages) == 0 || len(cp.Stages[0]) == 0 {
		t.Fatalf("card payload = %s (%v)", card.Item.Payload, err)
	}
	cardArgv = cp.Stages[0][0].Argv
	if err := json.Unmarshal(h.req.Item.Payload, &hp); err != nil {
		t.Fatal(err)
	}
	heldCommand = hp.Command
	if len(cardArgv) == 0 || !slices.Equal(cardArgv, heldCommand) {
		t.Fatalf("held command %v, want the prompt's %v", heldCommand, cardArgv)
	}
	k.app.Contract(t, reviewRequestKey, "ApprovalsService.List#kubectl", []approvals.Item{h.req.Item}, opts...)
	k.app.Contract(t, reviewRequestKey, "DbMcpService.PendingResponse#kubectl", stableHeld(h.held), opts...)
	k.answerItems(t, false, h.req.Item.ID)
	wait(t, pending)
}
