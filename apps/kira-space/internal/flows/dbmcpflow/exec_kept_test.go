package dbmcpflow

import (
	"encoding/json"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/keptvars"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// execKept stores a value as an earlier exec call would have.
func (f *fixture) execKept(t *testing.T, scope, name, value string) keptvars.Meta {
	t.Helper()
	src := keptvars.Source{Kind: keptvars.SourceScript, MCP: "exec", Tool: "exec", Request: "GET {{base_url}}/users", Client: "claude-code"}
	m, err := f.put(t, testseam.KeepVariableArgs{Scope: scope, Name: name, Value: json.RawMessage(value), Source: src})
	if err != nil {
		t.Fatalf("keep %s: %v", name, err)
	}
	return m
}

// TestExecKept: temporary variables through exec curl.
func TestExecKept(t *testing.T) {
	const scenario = "approvals-exec-kept"
	postKind := func(kind string) func(envID, url string) map[string]any {
		return func(envID, url string) map[string]any {
			return execCurlArgs(envID, curlCmd("POST", url, hdr("Content-Type", "application/json"), "--data", sq(`{"ids": {{`+kind+`.ids}}, "n": 3}`)))
		}
	}
	postIDs := postKind("plain")

	t.Run("chain", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		f.allowCurl(t)
		keep := execCurlArgs(envID, curlCmd("GET", execUsersURL(srv.URL)))
		keep["keep"] = map[string]string{"ids": ".users | map(.id)"}
		res := callTool(t, sess, "exec", keep)
		if res.IsError || !strings.Contains(text(res), `"tempSet":[{"name":"ids","type":"array","items":2`) || strings.Contains(text(res), "9007199254740993") {
			t.Fatalf("keep = error %v %q, want a summary without the ids", res.IsError, text(res))
		}
		if e, ok := f.keptEntry(t, externalScope, "ids"); !ok || string(e.Value) != keptIDs || e.Source.Tool != "exec" || e.Source.MCP != "exec" {
			t.Fatalf("stored = %+v ok=%v, want the exact ids with exec as source", e.Meta, ok)
		}
		f.setExecAsk(t)
		meta, _ := f.keptEntry(t, externalScope, "ids")
		pending := callToolAsync(sess, "exec", postKind("secret")(envID, "{{base_url}}/echo"))
		req := f.pending(t)
		var pl struct {
			Request struct {
				Kept []struct {
					ID, Name, Type, Preview string
					Items                   int
				}
			}
		}
		if err := json.Unmarshal(req.Item.Payload, &pl); err != nil {
			t.Fatal(err)
		}
		if k := pl.Request.Kept; len(k) != 1 || k[0].ID != meta.ID || k[0].Type != "array" || k[0].Items != 2 || k[0].Preview != "" {
			t.Fatalf("kept = %+v, want the secret ids list without a preview", k)
		}
		f.app.Contract(t, scenario, "ApprovalsService.List", []approvals.Item{req.Item}, f.execKeptOpts(srv.URL, meta.ID)...)
		f.app.Contract(t, scenario, "args:ApprovalsService.Answer", approvals.AnswerArgs{IDs: []string{req.Item.ID}, Approve: true})
		f.answer(t, true, req.RequestID)
		if out := wait(t, pending); out.IsError {
			t.Fatalf("chained call = %q", text(out))
		}
		var body string
		for _, r := range srv.Requests() {
			if r.Path == "/echo" {
				body = string(r.Body)
			}
		}
		if body != `{"ids": `+keptIDs+`, "n": 3}` {
			t.Fatalf("server saw %q, want the exact ids inserted", body)
		}
	})

	t.Run("goneWhileWaiting", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		meta := f.execKept(t, externalScope, "ids", "[1]")
		pending := callToolAsync(sess, "exec", postIDs(envID, "{{base_url}}/echo"))
		f.items(t, 1)
		if _, err := f.app.W.KeptVars.Clear(bridge.KeptClearArgs{IDs: []string{meta.ID}}); err != nil {
			t.Fatal(err)
		}
		out := wait(t, pending)
		if !out.IsError || !strings.Contains(text(out), `"ids"`) || !strings.Contains(text(out), "cleared by the user") {
			t.Fatalf("result = %q, want a cleared-while-waiting error naming ids", text(out))
		}
		testx.WaitUntil(t, 10*time.Second, func() bool { return f.queueLen(t) == 0 })
		if len(srv.Requests()) != 0 {
			t.Fatalf("server saw %d requests, want none", len(srv.Requests()))
		}
	})

	t.Run("refusals", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		f.execKept(t, externalScope, "ids", "[1,2]")
		f.execKept(t, externalScope, "word", `"a"`)
		f.execKept(t, externalScope, "multi", `"a\nb"`)
		cases := map[string]struct{ cmd, want string }{
			"unknown":       {curlCmd("POST", "{{base_url}}/echo", "--data", sq(`{"a": {{plain.nope}}}`)), `no temporary variable "nope"`},
			"host":          {curlCmd("GET", "http://{{plain.word}}/echo"), "URL must be absolute"},
			"list in query": {curlCmd("GET", "{{base_url}}/echo?x={{plain.ids}}"), "is a list"},
			"quoted":        {curlCmd("POST", "{{base_url}}/echo", "--data", sq(`{"a": "{{plain.word}}"}`)), "without quotes"},
			"line break":    {curlCmd("GET", "{{base_url}}/echo", hdr("X-A", "{{plain.multi}}")), "line break"},
			"pipeline":      {curlCmd("GET", "{{base_url}}/echo?x={{plain.word | base64}}"), "no transforms"},
		}
		for name, c := range cases {
			res := callTool(t, sess, "exec", execCurlArgs(envID, c.cmd))
			if !res.IsError || !strings.Contains(text(res), c.want) {
				t.Errorf("%s = %q, want an error containing %q", name, text(res), c.want)
			}
		}
		if f.queueLen(t) != 0 || len(srv.Requests()) != 0 {
			t.Fatalf("queue %d, requests %d, want none", f.queueLen(t), len(srv.Requests()))
		}
	})

	t.Run("scope", func(t *testing.T) {
		f := newFixture(t)
		_, sess, envID := f.execSetup(t, "127.0.0.1", false)
		f.execKept(t, "session:other", "secretive", `"x"`)
		f.execKept(t, externalScope, "mine", `"y"`)
		res := callTool(t, sess, "exec", execCurlArgs(envID, curlCmd("GET", "{{base_url}}/echo?x={{secret.secretive}}")))
		if !res.IsError || !strings.Contains(text(res), `no temporary variable "secretive"`) {
			t.Fatalf("other scope = %q, want not found", text(res))
		}
		list := text(callTool(t, sess, "list", map[string]any{"what": []string{"temp"}}))
		if !strings.Contains(list, `"mine"`) || strings.Contains(list, "secretive") {
			t.Fatalf("list = %s, want only the caller's variable", list)
		}
	})

	t.Run("listTool", func(t *testing.T) {
		f := newFixture(t)
		_, sess, _ := f.execSetup(t, "127.0.0.1", false)
		f.execKept(t, externalScope, "ids", "[11,12,13]")
		res := callTool(t, sess, "list", map[string]any{"what": []string{"temp"}})
		var out struct {
			Temp []struct {
				Name             string
				Type             string
				Items            int
				ExpiresInSeconds int
				Source           struct{ Kind, Tool string }
			}
		}
		if err := json.Unmarshal([]byte(text(res)), &out); err != nil {
			t.Fatal(err)
		}
		if len(out.Temp) != 1 || out.Temp[0].Name != "ids" || out.Temp[0].Type != "array" || out.Temp[0].Items != 3 ||
			out.Temp[0].ExpiresInSeconds < 3500 || out.Temp[0].Source.Tool != "exec" {
			t.Fatalf("variables = %+v", out.Temp)
		}
		for _, leak := range []string{"11,12,13", "base_url", "claude-code"} {
			if strings.Contains(text(res), leak) {
				t.Errorf("the listing holds %q: %s", leak, text(res))
			}
		}
	})

	t.Run("allowRule", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", true)
		f.allowCurl(t)
		f.execKept(t, externalScope, "page", "2")
		res := callTool(t, sess, "exec", execCurlArgs(envID, curlCmd("GET", "{{base_url}}/echo?page={{plain.page}}")))
		if res.IsError || f.queueLen(t) != 0 {
			t.Fatalf("allowed read = error %v %q, queue %d, want a send with no card", res.IsError, text(res), f.queueLen(t))
		}
		if got := srv.Requests(); len(got) != 1 || got[0].Query != "page=2" {
			t.Fatalf("server saw %+v, want page=2", got)
		}
	})

	t.Run("undeclaredRef", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		f.allowCurl(t)
		// keep names must be plain; an expression reading an undeclared name fails closed.
		bad := execCurlArgs(envID, curlCmd("GET", execUsersURL(srv.URL)))
		bad["keep"] = map[string]string{"ids.x": ".users"}
		if res := callTool(t, sess, "exec", bad); !res.IsError {
			t.Fatalf("keep with a path name = %q, want a refusal", text(res))
		}
		if _, ok := f.keptEntry(t, externalScope, "ids.x"); ok {
			t.Error("a refused keep stored a value")
		}
	})

	t.Run("smuggledRef", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		f.allowCurl(t)
		f.execKept(t, externalScope, "evil", `"Bearer {{token}}"`)
		res := callTool(t, sess, "exec", execCurlArgs(envID, curlCmd("GET", srv.URL+"/echo", hdr("Authorization", "{{plain.evil}}"))))
		if res.IsError {
			return
		}
		for _, r := range srv.Requests() {
			if got := r.Header.Get("Authorization"); strings.Contains(got, apiSecret) {
				t.Fatalf("server saw the environment secret through a kept value: %q", got)
			}
		}
	})

	t.Run("secretStaysHidden", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		f.allowCurl(t)
		const secret = "s3cr3t-kept-value"
		if _, err := f.put(t, testseam.KeepVariableArgs{Scope: externalScope, Name: "tok", Value: json.RawMessage(`"` + secret + `"`), Secret: true,
			Source: keptvars.Source{Kind: keptvars.SourceScript, MCP: "exec", Tool: "exec", Request: "x", Client: "claude-code"}}); err != nil {
			t.Fatal(err)
		}
		res := callTool(t, sess, "exec", execCurlArgs(envID, curlCmd("GET", srv.URL+"/echo", hdr("X-T", "{{secret.tok}}"))))
		if res.IsError || strings.Contains(text(res), secret) {
			t.Fatalf("secret use = error %v %q, want the value absent", res.IsError, text(res))
		}
	})
}

// setExecAsk makes every curl request ask again after allowCurl.
func (f *fixture) setExecAsk(t *testing.T) {
	t.Helper()
	f.setExecRules(t, []execrules.Rule{}...)
}

func (f *fixture) execKeptOpts(srvURL, id string) []wireapp.ContractOption {
	return append(append(f.e2eOpts(srvURL), urlMasks(srvURL)[1]), flowtest.Replace(id, "kv_ids"))
}
