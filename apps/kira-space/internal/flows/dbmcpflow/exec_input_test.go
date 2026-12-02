package dbmcpflow

import (
	"encoding/json"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
	"github.com/kirathecat/kira-studio/internal/approvals"
)

// execKeyArgs asks the user for apikey and sends it as a header.
func execKeyArgs(envID, url string) map[string]any {
	args := execCurlArgs(envID, curlCmd("GET", url, hdr("X-Api-Key", "{{secret.apikey}}")))
	args["inputs"] = []string{"apikey"}
	return args
}

// TestExecInput: exec curl declares an input, the card asks for it, the typed value is kept as a secret
// bound to the request's origin, sent in the header, masked in the result and absent from every log.
// UI half: tests/ui/studio/approvals-exec-input.spec.ts.
func TestExecInput(t *testing.T) {
	const scenario = "approvals-exec-input"

	t.Run("supplied", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)

		pending := callToolAsync(sess, "exec", execKeyArgs(envID, "{{base_url}}/echo"))
		req := f.pending(t)
		var pl struct {
			Request inputPayload
		}
		if err := json.Unmarshal(req.Item.Payload, &pl); err != nil {
			t.Fatal(err)
		}
		pr := pl.Request
		if req.Item.Kind != approvals.KindExecRun || len(pr.Inputs) != 1 || pr.Inputs[0].State != "needed" || pr.Inputs[0].Origin != srv.URL {
			t.Fatalf("inputs = %+v, want one needed input bound to %s", pr.Inputs, srv.URL)
		}
		if len(pr.Kept) != 1 || !pr.Kept[0].Pending || pr.Kept[0].ID != "" || !pr.Kept[0].Secret {
			t.Fatalf("kept = %+v, want one pending secret use with no id", pr.Kept)
		}
		opts := []flowharness.ContractOption{
			flowharness.Mask("createdAt", "expiresAt", "cwd", "environment.id"), flowharness.Replace(srv.URL, "http://127.0.0.1:<port>"),
		}
		f.app.Contract(t, scenario, "ApprovalsService.List", []approvals.Item{req.Item}, opts...)
		f.app.Contract(t, scenario, "args:ApprovalsService.Answer", inputAnswer(req.Item.ID, typedSecret))

		bare, err := f.app.W.ApprovalsSvc.Answer(approvals.AnswerArgs{IDs: []string{req.Item.ID}, Approve: true})
		if err != nil || len(bare) != 1 || bare[0].Error == "" || f.queueLen(t) != 1 {
			t.Fatalf("approve without a value = %+v, %v, queue %d, want a refusal and the item staying", bare, err, f.queueLen(t))
		}
		res, err := f.app.W.ApprovalsSvc.Answer(inputAnswer(req.Item.ID, "  "+typedSecret+" "))
		if err != nil || len(res) != 1 || res[0].Error != "" {
			t.Fatalf("answer = %+v, %v", res, err)
		}
		out := wait(t, pending)
		if out.IsError {
			t.Fatalf("result = %s", text(out))
		}
		var got struct {
			Status int
			Body   string
			Inputs []struct {
				Name, Status     string
				ExpiresInSeconds int
			}
		}
		if err := json.Unmarshal([]byte(text(out)), &got); err != nil || got.Status != 200 {
			t.Fatalf("result = %s (%v)", text(out), err)
		}
		if len(got.Inputs) != 1 || got.Inputs[0].Name != "apikey" || got.Inputs[0].Status != "supplied" || got.Inputs[0].ExpiresInSeconds < 3500 {
			t.Fatalf("inputs = %+v, want apikey supplied", got.Inputs)
		}
		if strings.Contains(text(out), typedSecret) || !strings.Contains(got.Body, "{{secret.apikey}}") {
			t.Fatalf("result = %s, want the echoed value masked as its reference", text(out))
		}
		if seen := srv.Requests(); len(seen) != 1 || seen[0].Header.Get("X-Api-Key") != typedSecret {
			t.Fatalf("server saw %+v, want the trimmed typed value", seen)
		}
		e, ok := f.keptValue(t, "apikey")
		if !ok || !e.Secret || e.Source.Kind != keptvars.SourceUser || e.Source.Tool != "exec" || e.Origin != srv.URL || string(e.Value) != `"`+typedSecret+`"` {
			t.Fatalf("stored = %+v ok=%v, want a secret user entry from exec bound to %s", e, ok, srv.URL)
		}
		list := text(callTool(t, sess, "list", map[string]any{"what": []string{"temp"}}))
		if !strings.Contains(list, `"apikey"`) || !strings.Contains(list, `"secret":true`) || strings.Contains(list, typedSecret) {
			t.Fatalf("listing = %s, want the name and secret flag, no value", list)
		}
		f.noValueAnywhere(t, typedSecret)

		// A held value: the card shows it stored, and approving without typing sends it again.
		again := callToolAsync(sess, "exec", execKeyArgs(envID, "{{base_url}}/echo"))
		req2 := f.pending(t)
		var pl2 struct {
			Request inputPayload
		}
		if err := json.Unmarshal(req2.Item.Payload, &pl2); err != nil {
			t.Fatal(err)
		}
		if p2 := pl2.Request; len(p2.Inputs) != 1 || p2.Inputs[0].State != "stored" || p2.Inputs[0].KeptID != e.ID || len(p2.Kept) != 1 || p2.Kept[0].Pending {
			t.Fatalf("second payload = %+v, want a stored input with its entry", p2)
		}
		f.app.Contract(t, scenario, "ApprovalsService.List#stored", []approvals.Item{req2.Item}, append(opts, flowharness.Replace(e.ID, "kv_apikey"))...)
		f.answer(t, true, req2.RequestID)
		if r := wait(t, again); r.IsError || !strings.Contains(text(r), `"reused"`) || strings.Contains(text(r), typedSecret) {
			t.Fatalf("second result = %s, want reused and no value", text(r))
		}
		if seen := srv.Requests(); len(seen) != 2 || seen[1].Header.Get("X-Api-Key") != typedSecret {
			t.Fatalf("server saw %d requests, want the held value sent again", len(seen))
		}
	})

	t.Run("denied", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		pending := callToolAsync(sess, "exec", execKeyArgs(envID, "{{base_url}}/echo"))
		req := f.pending(t)
		opts, _ := json.Marshal(map[string]any{"inputs": map[string]string{"apikey": typedSecret}})
		if _, err := f.app.W.ApprovalsSvc.Answer(approvals.AnswerArgs{
			IDs: []string{req.Item.ID}, Approve: false, Options: map[string]json.RawMessage{req.Item.ID: opts},
		}); err != nil {
			t.Fatal(err)
		}
		if out := wait(t, pending); !out.IsError || strings.Contains(text(out), typedSecret) || !strings.Contains(text(out), "no value was set") {
			t.Fatalf("result = %s, want a denial that says no value was set", text(out))
		}
		if _, ok := f.keptValue(t, "apikey"); ok || len(srv.Requests()) != 0 {
			t.Fatalf("kept %v, requests %d, want nothing stored or sent", ok, len(srv.Requests()))
		}
	})

	t.Run("refusals", func(t *testing.T) {
		f := newFixture(t)
		_, sess, envID := f.execSetup(t, "127.0.0.1", false)
		f.keep(t, externalScope, "apikey", `"script-made"`)
		if res := callTool(t, sess, "exec", execKeyArgs(envID, "{{base_url}}/echo")); !res.IsError || !strings.Contains(text(res), "apikey") {
			t.Fatalf("declared over a script's entry = %q, want a refusal naming it", text(res))
		}
		unused := execCurlArgs(envID, curlCmd("GET", "{{base_url}}/echo"))
		unused["inputs"] = []string{"unused"}
		if res := callTool(t, sess, "exec", unused); !res.IsError {
			t.Fatalf("unused input = %q, want a refusal", text(res))
		}
		kube := execCall("kubectl get pods --context kind-dev", "read", false)
		kube["inputs"] = []string{"x"}
		if res := callTool(t, sess, "exec", kube); !res.IsError || !strings.Contains(text(res), "curl only") {
			t.Fatalf("inputs on kubectl = %q, want a refusal", text(res))
		}
		if f.queueLen(t) != 0 {
			t.Fatalf("queue = %d, want no card", f.queueLen(t))
		}
	})

	t.Run("confirm", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		f.allowCurl(t)
		args := execCurlArgs(envID, curlCmd("GET", "{{base_url}}/echo"))
		args["confirm"] = "this reads a page the user asked about"
		pending := callToolAsync(sess, "exec", args)
		req := f.pending(t)
		if req.Item.Reason != "confirm" || req.Item.AgentNote != "this reads a page the user asked about" {
			t.Fatalf("item = reason %q note %q, want a confirm card carrying the agent's reason", req.Item.Reason, req.Item.AgentNote)
		}
		f.answer(t, true, req.RequestID)
		if out := decodeResult[apiResult](t, wait(t, pending)); out.Status != 200 || len(srv.Requests()) != 1 {
			t.Fatalf("result = %+v, requests %d, want 200 after the confirm", out, len(srv.Requests()))
		}
		args["confirm"] = strings.Repeat("x", 400)
		if res := callTool(t, sess, "exec", args); !res.IsError || !strings.Contains(text(res), "confirm is one sentence") {
			t.Fatalf("long confirm = %q, want a refusal", text(res))
		}
	})
}
