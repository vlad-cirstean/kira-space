package dbmcpflow

import (
	"encoding/json"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

const execReviewScenario = "exec-review"

func (f *fixture) recordExecReview(t *testing.T, key, srvURL string, req pendingReq, held bridge.DbMcpPendingResponse) {
	t.Helper()
	opts := []flowharness.ContractOption{flowharness.Mask("createdAt", "expiresAt", "cwd", "environment.id"), flowharness.Replace(srvURL, "http://127.0.0.1:<port>")}
	f.app.Contract(t, execReviewScenario, "ApprovalsService.List#"+key, []approvals.Item{req.Item}, opts...)
	held.Text, held.Raw = stable(held.Text), stable(held.Raw)
	f.app.Contract(t, execReviewScenario, "DbMcpService.PendingResponse#"+key, held, opts...)
	f.app.Contract(t, execReviewScenario, "args:ApprovalsService.Answer#"+key, approvals.AnswerArgs{IDs: []string{req.Item.ID}, Approve: true})
}

// TestExecReview: a held exec output raises one exec.response item without its text; Send returns the exact
// text the user saw. UI half: tests/ui/studio/approvals-exec-review.spec.ts (contract exec-review).
func TestExecReview(t *testing.T) {
	reviewAll := execcmd.ReviewClasses{Read: true, Write: true, Destructive: true}

	t.Run("curlSetting", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		f.allowCurl(t)
		f.setExecReview(t, "curl", reviewAll)

		h := f.startExecHeld(t, sess, execCurlArgs(envID, curlCmd("GET", execUsersURL(srv.URL))))
		p := f.execReviewItem(t, h.req.Item)
		if p.Tool != "curl" || p.Effect != "read" || p.Reason != "setting" || p.IsError || p.Response == nil || p.Response.Status != 200 ||
			p.Response.Host != "127.0.0.1" || p.Response.Class != "read" {
			t.Fatalf("payload = %s, want a curl read held by setting", h.req.Item.Payload)
		}
		var shown apiResult
		if err := json.Unmarshal([]byte(h.held.Text), &shown); err != nil || shown.Status != 200 || !strings.Contains(shown.Body, "a@x.test") || p.Bytes != len(h.held.Text) {
			t.Fatalf("held text = %s (%v), want the masked result", h.held.Text, err)
		}
		list, _ := json.Marshal(f.list(t))
		for _, leak := range []string{"a@x.test", "Ann", apiSecret} {
			if strings.Contains(string(list), leak) {
				t.Errorf("the approvals list carries %q", leak)
			}
		}
		f.recordExecReview(t, "curl", srv.URL, h.req, h.held)
		res := f.finish(t, h, true)
		if res.IsError || text(res) != h.held.Text {
			t.Fatalf("result = %s, want exactly the held text", text(res))
		}
		f.app.Contract(t, execReviewScenario, "result#curl", stable(text(res)), flowharness.Replace(srv.URL, "http://127.0.0.1:<port>"))
	})

	t.Run("curlSelect", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		f.allowCurl(t)
		f.setExecReview(t, "curl", reviewAll)
		args := execCurlArgs(envID, curlCmd("GET", execUsersURL(srv.URL)))
		args["select"] = "[.users[].name]"
		h := f.startExecHeld(t, sess, args)
		if !strings.Contains(h.held.Text, `Ann`) || strings.Contains(h.held.Text, "a@x.test") {
			t.Fatalf("held text = %s, want the filtered result", h.held.Text)
		}
		if res := f.finish(t, h, true); res.IsError || text(res) != h.held.Text {
			t.Fatalf("result = %s, want exactly the held text", text(res))
		}
	})

	t.Run("withhold", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		f.allowCurl(t)
		f.setExecReview(t, "curl", reviewAll)
		h := f.startExecHeld(t, sess, execCurlArgs(envID, curlCmd("POST", srv.URL+"/echo", "--data "+sq(`{"a":1}`))))
		res := f.finish(t, h, false)
		if !res.IsError || !strings.Contains(text(res), "withheld the response") || !strings.Contains(text(res), "Do not resend") || strings.Contains(text(res), apiSecret) {
			t.Fatalf("withheld = %q, want a withheld write that says not to resend", text(res))
		}
		if got := srv.Requests(); len(got) != 1 {
			t.Fatalf("server saw %d requests, want the one that ran", len(got))
		}
	})

	t.Run("settings", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, _ := f.execSetup(t, "127.0.0.1", false)
		f.allowCurl(t)
		f.writeDev(t, "127.0.0.1", false)
		envText := "name: Dev\ncolor: green\nagentReview:\n  read: send\n  write: review\nvariables:\n  - name: base_url\n    value: " + srv.URL + "\n    agent: true\n"
		f.app.WriteAPIFile(t, devFile, []byte(envText))
		envs, err := f.app.W.ApiFiles.EnvironmentList()
		if err != nil || len(envs) != 1 {
			t.Fatalf("EnvironmentList = %+v, %v", envs, err)
		}
		envID := envs[0].ID
		f.setExecReview(t, "curl", execcmd.ReviewClasses{Read: true})
		m := map[string]execcmd.ReviewClasses{"curl": {Read: true}}
		f.app.Contract(t, execReviewScenario, "args:SettingsService.Set#review", bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{ExecReview: &m}}})

		held := func(args map[string]any) bool {
			t.Helper()
			pending := callToolAsync(sess, "exec", args)
			var hold bool
			select {
			case <-time.After(1500 * time.Millisecond):
				hold = f.queueLen(t) == 1
			case out := <-pending:
				pending <- out
			}
			if hold {
				f.answerItems(t, true, f.list(t)[0].ID)
			}
			if res := wait(t, pending); res.IsError {
				t.Fatalf("%s = %q", args["command"], text(res))
			}
			return hold
		}
		get := execCurlArgs(envID, curlCmd("GET", "{{base_url}}/echo"))
		post := execCurlArgs(envID, curlCmd("POST", "{{base_url}}/echo", "--data "+sq(`{"a":1}`)))
		if held(get) || !held(post) {
			t.Fatal("env read send, write review: want GET sent and POST held")
		}
		// No environment: the app leaf decides; read reviews, write does not.
		bare := func(method string) map[string]any {
			cmd := curlCmd(method, srv.URL+"/echo")
			if method == "POST" {
				cmd += " --data " + sq(`{"a":1}`)
			}
			return execCurlArgs("", cmd)
		}
		if !held(bare("GET")) || held(bare("POST")) {
			t.Fatal("no environment, leaf read only: want GET held and POST sent")
		}
		f.setExecReview(t, "curl", execcmd.ReviewClasses{})
		if held(bare("GET")) {
			t.Fatal("leaf off: want nothing held")
		}
		res := callTool(t, sess, "list", map[string]any{"what": []string{"environments"}})
		if !strings.Contains(text(res), `"review":["write"]`) {
			t.Fatalf("listing = %s, want the environment's write review", text(res))
		}
	})

	t.Run("requested", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		args := execCurlArgs(envID, curlCmd("GET", execUsersURL(srv.URL)))
		pending := callToolAsync(sess, "exec", args)
		req := f.pending(t)
		var offer struct{ ReviewOffered, ReviewResult bool }
		if err := json.Unmarshal(req.Item.Payload, &offer); err != nil || !offer.ReviewOffered || offer.ReviewResult {
			t.Fatalf("offer = %+v (%v), want review offered and not on", offer, err)
		}
		opts := []flowharness.ContractOption{flowharness.Mask("createdAt", "expiresAt", "cwd", "environment.id"), flowharness.Replace(srv.URL, "http://127.0.0.1:<port>")}
		f.app.Contract(t, execReviewScenario, "ApprovalsService.List#reviewOffered", []approvals.Item{req.Item}, opts...)
		answer := approvals.AnswerArgs{IDs: []string{req.Item.ID}, Approve: true, Options: map[string]json.RawMessage{req.Item.ID: json.RawMessage(`{"reviewResult":true}`)}}
		f.app.Contract(t, execReviewScenario, "args:ApprovalsService.Answer#reviewOffered", answer)
		if res, err := f.app.W.ApprovalsSvc.Answer(answer); err != nil || res[0].Error != "" {
			t.Fatalf("answer = %+v (%v)", res, err)
		}
		testxWaitResponse(t, f)
		resp := f.pending(t)
		if p := f.execReviewItem(t, resp.Item); p.Reason != "requested" {
			t.Fatalf("payload = %s, want reason requested", resp.Item.Payload)
		}
		f.answer(t, true, resp.RequestID)
		if res := wait(t, pending); res.IsError {
			t.Fatalf("sent = %q", text(res))
		}

		// Without the tick the output goes straight back.
		pending = callToolAsync(sess, "exec", args)
		f.answerItems(t, true, f.pending(t).Item.ID)
		if res := wait(t, pending); res.IsError || f.queueLen(t) != 0 {
			t.Fatalf("unticked = %q, queue %d, want no response item", text(res), f.queueLen(t))
		}

		// The agent's own review argument holds the output with no tick; an allow rule still reviews.
		f.allowCurl(t)
		args["review"] = true
		h := f.startExecHeld(t, sess, args)
		if p := f.execReviewItem(t, h.req.Item); p.Reason != "requested" {
			t.Fatalf("review arg payload = %s, want reason requested", h.req.Item.Payload)
		}
		if res := f.finish(t, h, true); res.IsError {
			t.Fatalf("sent = %q", text(res))
		}

		// Already on by settings: shown on and locked, the response item follows by setting.
		f.setExecReview(t, "curl", execcmd.ReviewClasses{Read: true})
		delete(args, "review")
		pending = callToolAsync(sess, "exec", args)
		h2 := f.startExecHeldFromQueue(t)
		if p := f.execReviewItem(t, h2.req.Item); p.Reason != "setting" {
			t.Fatalf("payload = %s, want reason setting", h2.req.Item.Payload)
		}
		f.answerItems(t, true, h2.req.Item.ID)
		wait(t, pending)
	})

	t.Run("keepHeld", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		f.allowCurl(t)
		f.setExecReview(t, "curl", reviewAll)
		args := execCurlArgs(envID, curlCmd("GET", execUsersURL(srv.URL)))
		args["keep"] = map[string]string{"first": ".users[0].email"}

		h := f.startExecHeld(t, sess, args)
		if _, ok := f.keptValue(t, "first"); ok {
			t.Fatal("a value was stored before the user sent the result")
		}
		if len(h.held.Keep) != 1 || h.held.Keep[0].Name != "first" || !h.held.Keep[0].Secret || h.held.Keep[0].Preview != "" {
			t.Fatalf("held keep = %+v, want one secret value with no preview", h.held.Keep)
		}
		if res := f.finish(t, h, false); !res.IsError {
			t.Fatalf("withheld = %q, want a refusal", text(res))
		}
		if _, ok := f.keptValue(t, "first"); ok {
			t.Fatal("a withheld result stored its keep values")
		}

		h = f.startExecHeld(t, sess, args)
		res := f.finish(t, h, true)
		if res.IsError || !strings.Contains(text(res), `"tempSet"`) || strings.Contains(text(res), "a@x.test") {
			t.Fatalf("sent = %q, want tempSet without the value", text(res))
		}
		if e, ok := f.keptValue(t, "first"); !ok || !e.Secret {
			t.Fatalf("stored = %+v ok=%v, want the secret after the user sent the result", e, ok)
		}
	})

	t.Run("recheck", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		f.allowCurl(t)
		f.setExecReview(t, "curl", reviewAll)
		h := f.startExecHeld(t, sess, execCurlArgs(envID, curlCmd("GET", execUsersURL(srv.URL))))
		f.setExecTool(t, false)
		if res := f.finish(t, h, true); !res.IsError || !strings.Contains(text(res), "turned off") {
			t.Fatalf("sent after exec was turned off = %q, want it withheld", text(res))
		}
	})
}

func testxWaitResponse(t *testing.T, f *fixture) {
	t.Helper()
	deadline := time.Now().Add(10 * time.Second)
	for f.stageNow(t) != "response" {
		if time.Now().After(deadline) {
			t.Fatal("no response item")
		}
		time.Sleep(20 * time.Millisecond)
	}
}

// TestExecReviewKube: a kubectl result is held, withheld, or refused when its context is denied meanwhile.
func TestExecReviewKube(t *testing.T) {
	k := newKubeFixture(t)
	k.app.Scenario(fakeagentScenario())
	k.setMcp(t, "kind-dev", on("allow"))
	k.setExecTool(t, true)
	sess := k.externalSession(t)
	k.setExecReview(t, "kubectl", execcmd.ReviewClasses{Read: true, Write: true, Destructive: true})
	read := execCall("kubectl get pods -n default --context kind-dev", "read", false)

	t.Run("kubectlRead", func(t *testing.T) {
		h := k.startExecHeld(t, sess, read)
		p := k.execReviewItem(t, h.req.Item)
		if p.Tool != "kubectl" || p.Context != "kind-dev" || p.Reason != "setting" || p.ExitCode == nil || *p.ExitCode != 0 || p.Response != nil || len(p.Command) == 0 {
			t.Fatalf("payload = %s, want a kubectl read held by setting", h.req.Item.Payload)
		}
		if !strings.Contains(h.held.Text, "web-1") || p.Bytes != len(h.held.Text) {
			t.Fatalf("held text = %q, want the pod list", h.held.Text)
		}
		k.recordExecReview(t, "kubectl", "", h.req, h.held)
		if res := k.finish(t, h, true); res.IsError || text(res) != h.held.Text {
			t.Fatalf("result = %s, want exactly the held text", text(res))
		}
	})

	t.Run("kubectlWithhold", func(t *testing.T) {
		h := k.startExecHeld(t, sess, read)
		res := k.finish(t, h, false)
		if !res.IsError || !strings.Contains(text(res), "withheld the result") || strings.Contains(text(res), "web-1") {
			t.Fatalf("withheld = %q, want a withheld result with no data", text(res))
		}
	})

	t.Run("denyWhileWaiting", func(t *testing.T) {
		h := k.startExecHeld(t, sess, read)
		rules := []execrules.Rule{{Action: execcmd.Deny, Tool: "kubectl", Verbs: []string{"*"}, Targets: []string{"kind-dev"}, Effects: []string{"*"}}}
		k.patchRules(t, rules)
		res := k.finish(t, h, true)
		if !res.IsError || strings.Contains(text(res), "web-1") || !strings.Contains(text(res), "denied it") {
			t.Fatalf("sent after a deny rule = %q, want it withheld", text(res))
		}
	})
}

func fakeagentScenario() fakeagent.Scenario {
	return fakeagent.Scenario{Kubectl: []fakeagent.KubectlRule{{Match: "get pods", Stdout: "NAME READY\nweb-1 1/1\n"}}}
}
