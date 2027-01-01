package dbmcpflow

import (
	"encoding/json"
	"fmt"
	"net/url"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/execrules"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

// TestExecCurl: curl through exec keeps what api_request guaranteed; UI half:
// tests/ui/studio/approvals-exec.spec.ts (contract dbmcp-exec-curl).
func TestExecCurl(t *testing.T) {
	const scenario = "dbmcp-exec-curl"
	call := func(sess *mcp.ClientSession, envID, command string) *mcp.CallToolResult {
		return callTool(t, sess, "exec", execCurlArgs(envID, command))
	}
	bearer := hdr("Authorization", "Bearer {{token}}")

	t.Run("blockedHost", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		res := call(sess, envID, curlCmd("GET", srv.AltURL+"/echo", bearer))
		if !res.IsError || !strings.Contains(text(res), `"token"`) || !strings.Contains(text(res), "localhost") {
			t.Fatalf("blocked host = %q, want an error naming token and localhost", text(res))
		}
		if f.queueLen(t) != 0 || len(srv.Requests()) != 0 {
			t.Fatalf("queue %d, requests %d, want none", f.queueLen(t), len(srv.Requests()))
		}
	})

	t.Run("redirectBlocked", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		f.allowCurl(t)
		res := call(sess, envID, curlCmd("GET", srv.URL+"/redirect?to="+srv.AltURL+"/echo", "-L", bearer))
		if !res.IsError || !strings.Contains(text(res), "redirect to localhost") || !strings.Contains(text(res), "blocked") {
			t.Fatalf("redirect = %q, want a blocked redirect to localhost", text(res))
		}
		if got := srv.Requests(); len(got) != 1 {
			t.Fatalf("server saw %d requests, want the first hop only", len(got))
		}
		noSecret(t, "the error", text(res))
		// Without -L the redirect is returned, not followed.
		out := decodeResult[apiResult](t, call(sess, envID, curlCmd("GET", srv.URL+"/redirect?to="+srv.AltURL+"/echo", bearer)))
		if out.Status < 300 || out.Status > 399 || len(srv.Requests()) != 2 {
			t.Fatalf("no -L = %+v, requests %d, want the 3xx and one more request", out, len(srv.Requests()))
		}
	})

	// `> FILE` takes the response body as it takes kubectl's stdout; a failed write is an error.
	t.Run("redirectToFile", func(t *testing.T) {
		f := newFixture(t)
		srv, _, envID := f.execSetup(t, "127.0.0.1", false)
		f.allowCurl(t)
		sess, release := f.studioSession(t, "curl-redirect-file")
		defer release()
		// A redirect raises the effect to write.
		toFile := func(target string) *mcp.CallToolResult {
			args := execCurlArgs(envID, curlCmd("GET", srv.URL+"/echo", bearer)+" > "+target)
			args["effect"] = "write"
			return callTool(t, sess, "exec", args)
		}
		res := toFile("echo.json")
		if res.IsError {
			t.Fatalf("curl > file = %s", text(res))
		}
		got, err := os.ReadFile(filepath.Join(f.app.Work, "echo.json"))
		if err != nil || !strings.Contains(string(got), "/echo") {
			t.Fatalf("echo.json = %q (%v), want the response body", got, err)
		}
		if out := decodeResult[apiResult](t, res); out.Body != "" || out.Status != 200 {
			t.Fatalf("result = %s, want status 200 and no body: the file took it", text(res))
		}
		if err := os.Mkdir(filepath.Join(f.app.Work, "taken"), 0o755); err != nil {
			t.Fatal(err)
		}
		res = toFile("taken")
		if !res.IsError || !strings.Contains(text(res), "was not written") {
			t.Fatalf("curl > directory = error %v %q, want a visible write failure", res.IsError, text(res))
		}
	})

	t.Run("redirectNoCredential", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		f.allowCurl(t)
		res := call(sess, envID, curlCmd("GET", srv.URL+"/redirect?to="+srv.AltURL+"/echo", "-L"))
		if out := decodeResult[apiResult](t, res); out.Status != 200 || len(srv.Requests()) != 2 {
			t.Fatalf("result = %s, requests %d, want 200 after the redirect", text(res), len(srv.Requests()))
		}
	})

	t.Run("redirectStripsHeaders", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1, localhost", false)
		f.allowCurl(t)
		res := call(sess, envID, curlCmd("GET", srv.URL+"/redirect?to="+srv.AltURL+"/echo", "-L", bearer, hdr("X-Api-Key", "plain-key")))
		if out := decodeResult[apiResult](t, res); out.Status != 200 {
			t.Fatalf("result = %s, want 200", text(res))
		}
		noSecret(t, "the result", text(res))
		reqs := srv.Requests()
		if len(reqs) != 2 {
			t.Fatalf("server saw %d requests, want 2", len(reqs))
		}
		if reqs[0].Header.Get("X-Api-Key") != "plain-key" || reqs[0].Header.Get("Authorization") != "Bearer "+apiSecret {
			t.Errorf("first hop lost headers: %v", reqs[0].Header)
		}
		last := reqs[1]
		if !strings.HasPrefix(last.Host, "localhost:") {
			t.Fatalf("last host = %q, want localhost", last.Host)
		}
		for _, h := range []string{"Authorization", "X-Api-Key"} {
			if v := last.Header.Get(h); v != "" {
				t.Errorf("cross-host hop kept %s = %q", h, v)
			}
		}
	})

	t.Run("unavailable", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		other := call(sess, envID, curlCmd("GET", "{{base_url}}/echo", hdr("X-A", "{{other}}")))
		missing := call(sess, envID, curlCmd("GET", "{{base_url}}/echo", hdr("X-A", "{{missing}}")))
		if !other.IsError || !missing.IsError || !strings.Contains(text(other), "not available to agents") {
			t.Fatalf("other = %q, missing = %q, want the not-available error", text(other), text(missing))
		}
		if strings.ReplaceAll(text(other), "other", "x") != strings.ReplaceAll(text(missing), "missing", "x") {
			t.Errorf("an unavailable and a nonexistent variable differ: %q vs %q", text(other), text(missing))
		}
		dyn := call(sess, envID, curlCmd("GET", "{{base_url}}/echo", hdr("X-A", "{{$uuid}}")))
		if !dyn.IsError || !strings.Contains(text(dyn), "dynamic values are not supported") {
			t.Fatalf("dynamic = %q, want the dynamic refusal", text(dyn))
		}
		if f.queueLen(t) != 0 || len(srv.Requests()) != 0 {
			t.Fatal("a refused request raised an item or reached the server")
		}
	})

	t.Run("deniedAndReplanned", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		args := execCurlArgs(envID, curlCmd("GET", "{{base_url}}/echo", bearer))

		pending := callToolAsync(sess, "exec", args)
		f.answer(t, false, f.pending(t).RequestID)
		if out := wait(t, pending); !out.IsError || !strings.Contains(text(out), "denied by the user") {
			t.Fatalf("denied = %q, want a denial", text(out))
		}

		pending = callToolAsync(sess, "exec", args)
		req := f.pending(t)
		f.writeDev(t, "example.com", false)
		f.answer(t, true, req.RequestID)
		if out := wait(t, pending); !out.IsError || !strings.Contains(text(out), "cannot be sent") {
			t.Fatalf("after the host edit = %q, want a blocked error", text(out))
		}
		if len(srv.Requests()) != 0 {
			t.Fatalf("server saw %d requests, want none", len(srv.Requests()))
		}
	})

	t.Run("variableChanged", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		pending := callToolAsync(sess, "exec", execCurlArgs(envID, curlCmd("GET", "{{base_url}}/echo")))
		req := f.pending(t)
		f.base = srv.URL + "/moved"
		f.writeDev(t, "127.0.0.1", false)
		f.answer(t, true, req.RequestID)
		if out := wait(t, pending); !out.IsError || !strings.Contains(text(out), "environment changed") {
			t.Fatalf("after the variable edit = %q, want an environment-changed error", text(out))
		}
		if len(srv.Requests()) != 0 {
			t.Fatalf("server saw %d requests, want none", len(srv.Requests()))
		}
	})

	t.Run("offWhileWaiting", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		pending := callToolAsync(sess, "exec", execCurlArgs(envID, curlCmd("GET", "{{base_url}}/echo")))
		req := f.pending(t)
		f.setExecTool(t, false)
		f.answer(t, true, req.RequestID)
		if out := wait(t, pending); !out.IsError || !strings.Contains(text(out), "turned off") {
			t.Fatalf("exec switched off while waiting = %q, want a refusal", text(out))
		}
		if len(srv.Requests()) != 0 {
			t.Fatalf("server saw %d requests, want none", len(srv.Requests()))
		}
	})

	t.Run("denyWhileWaiting", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		pending := callToolAsync(sess, "exec", execCurlArgs(envID, curlCmd("GET", "{{base_url}}/echo")))
		req := f.pending(t)
		f.patchRules(t, []execrules.Rule{curlRule("deny", []string{"*"}, []string{"*"})})
		f.answer(t, true, req.RequestID)
		if out := wait(t, pending); !out.IsError {
			t.Fatalf("approved after a deny rule = %q, want a refusal", text(out))
		}
		if len(srv.Requests()) != 0 {
			t.Fatalf("server saw %d requests, want none", len(srv.Requests()))
		}
	})

	t.Run("listEnvironments", func(t *testing.T) {
		f := newFixture(t)
		_, sess, envID := f.execSetup(t, "127.0.0.1", false)
		f.app.WriteEnvironmentFile(t, "plain.environment.yaml", []byte("name: Plain\nvariables:\n  - name: a\n    value: b\n"))
		res := callTool(t, sess, "list", map[string]any{"what": []string{"environments"}})
		var out struct {
			Environments []struct {
				ID, Name  string
				Review    []string
				Variables []struct {
					Name   string
					Secret bool
					Hosts  []string
				}
			}
		}
		if err := json.Unmarshal([]byte(text(res)), &out); err != nil {
			t.Fatal(err)
		}
		if len(out.Environments) != 1 || out.Environments[0].ID != envID || out.Environments[0].Name != "Dev" {
			t.Fatalf("environments = %s, want only Dev", text(res))
		}
		var names []string
		for _, v := range out.Environments[0].Variables {
			names = append(names, fmt.Sprintf("%s:%t:%v", v.Name, v.Secret, v.Hosts))
		}
		if got := strings.Join(names, ","); got != "base_url:false:[],token:true:[127.0.0.1]" {
			t.Fatalf("variables = %s", got)
		}
		noSecret(t, "the listing", text(res))
		f.setExecTool(t, false)
		if res := callTool(t, sess, "list", map[string]any{"what": []string{"environments"}}); !res.IsError && strings.Contains(text(res), "Dev") {
			t.Fatalf("environments listed with exec off: %s", text(res))
		}
	})

	t.Run("responseCaps", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		f.allowCurl(t)
		big := decodeResult[apiResult](t, call(sess, envID, curlCmd("GET", srv.URL+"/bytes?n=200000")))
		if big.Binary || !big.Truncated || big.BodyBytes != 200000 || len(big.Body) != 64<<10 {
			t.Fatalf("large body = %d bytes shown, %+v, want 64 KiB of 200000, truncated", len(big.Body), big.Truncated)
		}
		small := decodeResult[apiResult](t, call(sess, envID, curlCmd("GET", srv.URL+"/bytes?n=200000", "--max-filesize 1000")))
		if !small.Truncated || len(small.Body) > 1000 {
			t.Fatalf("--max-filesize 1000 = %d bytes shown, truncated %v, want at most 1000", len(small.Body), small.Truncated)
		}
		if res := call(sess, envID, curlCmd("GET", srv.URL+"/slow?ms=5000", "--max-time 1")); !res.IsError {
			t.Fatalf("slow = %q, want a timeout error", text(res))
		}
	})

	t.Run("bodies", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		record := func(key, command string) approvals.Item {
			t.Helper()
			pending := callToolAsync(sess, "exec", execCurlArgs(envID, command))
			req := f.pending(t)
			f.app.Contract(t, scenario, "item#"+key, req.Item, append([]wireapp.ContractOption{flowtest.Mask("createdAt", "expiresAt", "cwd", "environment.id")}, urlMasks(srv.URL)...)...)
			f.answer(t, false, req.RequestID)
			if out := wait(t, pending); !out.IsError {
				t.Fatalf("denied %s = %q, want an error", key, text(out))
			}
			return req.Item
		}
		record("json", curlCmd("POST", "{{base_url}}/echo", bearer, "--data "+sq(`{"name":"kira","tags":["a","b"]}`)))
		record("form", curlCmd("POST", "{{base_url}}/echo", "-F grant_type=client_credentials", "-F scope=read"))
		record("urlencoded", curlCmd("POST", "{{base_url}}/echo", "--data-urlencode "+sq("q=a b&c")))
		del := record("delete", curlCmd("DELETE", "{{base_url}}/echo?id=7"))
		if del.Operation.Tone != "danger" {
			t.Fatalf("DELETE tone = %q, want danger", del.Operation.Tone)
		}
		if len(srv.Requests()) != 0 {
			t.Fatalf("server saw %d requests, want none", len(srv.Requests()))
		}

		// Sent: urlencoded and multipart bodies reach the server as the form.
		f.allowCurl(t)
		decodeResult[apiResult](t, call(sess, envID, curlCmd("POST", "{{base_url}}/echo", "--data-urlencode "+sq("q=a b&c"), "-F x=y")))
	})

	t.Run("hostPort", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		other := rig.HTTP(t)
		u, err := url.Parse(srv.URL)
		if err != nil {
			t.Fatal(err)
		}
		f.setDefault(t, "deny")
		f.patchRules(t, []execrules.Rule{curlRule("allow", []string{"127.0.0.1:" + u.Port()}, []string{"GET"})})
		if out := decodeResult[apiResult](t, call(sess, envID, curlCmd("GET", srv.URL+"/echo"))); out.Status != 200 || f.queueLen(t) != 0 {
			t.Fatalf("GET on the allowed port = %+v, queue %d, want 200 without approval", out, f.queueLen(t))
		}
		res := call(sess, envID, curlCmd("GET", other.URL+"/echo"))
		if !res.IsError || !strings.Contains(text(res), "not allowed by the curl rules") || f.queueLen(t) != 0 || len(other.Requests()) != 0 {
			t.Fatalf("GET on another port = %q, other server saw %d, want a refusal and no request", text(res), len(other.Requests()))
		}
	})

	t.Run("tlsVerified", func(t *testing.T) {
		f := newFixture(t)
		srv := rig.HTTPS(t)
		f.base = srv.URL
		f.writeDev(t, "127.0.0.1", false)
		f.setExecTool(t, true)
		f.allowCurl(t)
		envs, err := f.app.W.Environments.List()
		if err != nil || len(envs) != 1 {
			t.Fatalf("EnvironmentList = %+v, %v", envs, err)
		}
		sess, err := f.connect(t, f.token(t))
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() { _ = sess.Close() })
		res := call(sess, envs[0].ID, curlCmd("GET", "{{base_url}}/echo"))
		low := strings.ToLower(text(res))
		if !res.IsError || !(strings.Contains(low, "certificate") || strings.Contains(low, "tls") || strings.Contains(low, "x509")) {
			t.Fatalf("untrusted https = %q, want a TLS error", text(res))
		}
		if got := srv.Requests(); len(got) != 0 {
			t.Fatalf("server saw %d requests, want none past a failed handshake", len(got))
		}
		if k := callTool(t, sess, "exec", execCall("curl -k https://127.0.0.1/", "read", false)); !k.IsError || f.queueLen(t) != 0 {
			t.Fatalf("curl -k = %q, want a refusal with no card", text(k))
		}
	})

	t.Run("selectMasked", func(t *testing.T) {
		f := newFixture(t)
		srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
		f.allowCurl(t)
		args := execCurlArgs(envID, curlCmd("GET", "{{base_url}}/echo", bearer))
		args["select"] = "tostring"
		res := callTool(t, sess, "exec", args)
		if res.IsError || strings.Contains(text(res), apiSecret) || !strings.Contains(text(res), "{{token}}") {
			t.Fatalf("select on a masked body = %q, want the secret masked before select", text(res))
		}
		if got := srv.Requests(); len(got) != 1 || got[0].Header.Get("Authorization") != "Bearer "+apiSecret {
			t.Fatalf("server saw %+v, want the real credential", got)
		}
	})
}
