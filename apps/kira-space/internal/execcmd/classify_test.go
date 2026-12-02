package execcmd

import (
	"errors"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func classify(t *testing.T, src, worktree string) (Plan, error) {
	t.Helper()
	s, err := Parse(src, worktree)
	if err != nil {
		t.Fatalf("parse %q: %v", src, err)
	}
	return Classify(s, RenderCtx{Worktree: worktree})
}

func TestClassifyKubectl(t *testing.T) {
	wt := t.TempDir()
	if err := os.WriteFile(filepath.Join(wt, "d.yaml"), []byte("kind: Deployment\nmetadata:\n  name: api\n---\nkind: Service\nmetadata:\n  name: api\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	cases := []struct {
		src     string
		effect  Effect
		summary string
		prompt  bool
	}{
		{"kubectl --context dev get pods -n web", Read, "Get pods in web", false},
		{"kubectl get pods --context dev -A -o wide", Read, "Get pods in all namespaces", false},
		{"kubectl --context dev describe pod/api-1 -n web", Read, "Describe pod/api-1 in web", false},
		{"kubectl --context dev logs api-1 -n web --tail=50 --since 5m", Read, "Read logs of api-1 in web", false},
		{"kubectl --context dev top pod -n web", Read, "Show pod usage in web", false},
		{"kubectl --context dev rollout status deployment/api -n web", Read, "Status rollout of deployment api in web", false},
		{"kubectl --context dev rollout restart deployment/api -n web", Write, "Restart rollout of deployment api in web", false},
		{"kubectl --context dev scale deployment/api --replicas=3 -n web", Write, "Scale deployment api to 3 in web", false},
		{"kubectl --context dev apply -f d.yaml -n web", Write, "Apply d.yaml in web", false},
		{"kubectl --context dev delete deployment api -n web", Destructive, "Delete deployment api in web", false},
		{"kubectl --context dev delete deployment api --dry-run=client -n web", Read, "Delete deployment api in web (dry run client)", false},
		{"kubectl --context dev exec api-1 -n web -c app -- ls -la /", Write, "Run command in pod api-1 in web", true},
	}
	for _, c := range cases {
		p, err := classify(t, c.src, wt)
		if err != nil {
			t.Fatalf("%q: %v", c.src, err)
		}
		if p.Effect != c.effect || p.Summary != c.summary || p.Prompt != c.prompt {
			t.Errorf("%q: got %s %q prompt=%v, want %s %q prompt=%v", c.src, p.Effect, p.Summary, p.Prompt, c.effect, c.summary, c.prompt)
		}
	}
	p, _ := classify(t, "kubectl --context dev apply -f d.yaml", wt)
	if f := p.Stages[0][0].Facts; len(f) != 1 || f[0].Text != "Creates or updates: Deployment, Service." {
		t.Errorf("facts = %+v", f)
	}
}

func TestClassifyRefusals(t *testing.T) {
	wt := t.TempDir()
	cases := []struct{ src, want string }{
		{"kubectl get pods", "--context is required"},
		{"kubectl --context dev port-forward pod/x 80", "not supported"},
		{"kubectl --context dev get pods --kubeconfig /x", "unknown flag"},
		{"kubectl --context dev get pods --token abc", "unknown flag"},
		{"kubectl --context dev get pods --replicas 2", "not allowed for get"},
		{"kubectl --context dev get pods -o custom", "must be one of"},
		{"kubectl --context dev get pods -n 'a b'", "not accepted"},
		{"kubectl --context dev scale deployment/api", "--replicas"},
		{"kubectl --context dev apply -f ../x.yaml", "outside the worktree"},
		{"kubectl --context dev apply -f -", "stdin or a URL"},
		{"kubectl --context dev apply -f a.yaml -k dir", "only one of -f, -k"},
		{"kubectl --context dev exec -it api-1 -- sh", "unknown flag"},
		{"kubectl --context dev exec api-1", "after --"},
		{"kubectl --context dev get pods -- x", "only allowed for exec"},
		{"kubectl --context dev -n a -n b get pods", "given twice"},
		{"kubectl --context dev delete deployment", "delete needs"},
		{"curl -o out https://x.test", "unknown flag"},
		{"curl -u a:b https://x.test", "unknown flag"},
		{"curl ftp://x.test", "http or https"},
		{"curl -X POST https://x.test -d 'a=b'", "valid JSON"},
		{"curl https://x.test -d '{}'", "needs -X METHOD"},
		{"curl", "exactly one URL"},
		{"podman ps", "not supported"},
		{"/usr/bin/kubectl get pods", "not supported"},
	}
	for _, c := range cases {
		_, err := classify(t, c.src, wt)
		var r *Refusal
		if !errors.As(err, &r) || !r.Escapable {
			t.Errorf("%q: want escapable refusal, got %v", c.src, err)
			continue
		}
		if !strings.Contains(err.Error(), c.want) || !strings.Contains(err.Error(), "outsideSubset:true") {
			t.Errorf("%q: %q lacks %q", c.src, err, c.want)
		}
	}
	_, err := classify(t, "kubectl --context dev port-forward pod/x 80", wt)
	if !strings.Contains(err.Error(), "Supported: kubectl --context CTX") || strings.Contains(err.Error(), "curl [") {
		t.Errorf("refusal carries wrong grammar: %v", err)
	}
}

func TestClassifyCurl(t *testing.T) {
	cases := []struct {
		src    string
		effect Effect
		method string
		body   string
	}{
		{"curl https://api.test/items", Read, "GET", ""},
		{"curl -X HEAD https://api.test/items", Read, "HEAD", ""},
		{`curl -X POST https://api.test/items -H 'Authorization: Bearer {{secret.tok}}' --json '{"a":1}'`, Write, "POST", `{"a":1}`},
		{`curl -X PUT https://api.test/items/1 -d '{"a":2}'`, Write, "PUT", `{"a":2}`},
		{"curl -X DELETE https://api.test/items/1", Destructive, "DELETE", ""},
		{"curl -X PATCH {{base}}/x -d '[]'", Write, "PATCH", "[]"},
	}
	for _, c := range cases {
		p, err := classify(t, c.src, "")
		if err != nil {
			t.Fatalf("%q: %v", c.src, err)
		}
		cr := p.Stages[0][0].Curl
		if p.Effect != c.effect || cr.Method != c.method || cr.Body != c.body {
			t.Errorf("%q: got %s %s %q", c.src, p.Effect, cr.Method, cr.Body)
		}
	}
	p, _ := classify(t, `curl https://api.test/i -H 'Authorization: Bearer {{secret.tok}}'`, "")
	if h := p.Stages[0][0].Curl.Headers; len(h) != 1 || h[0].Name != "Authorization" || h[0].Value != "Bearer {{secret.tok}}" {
		t.Errorf("headers = %+v", h)
	}
	for _, d := range p.Stages[0][0].Details {
		if strings.Contains(d.Value, "secret") {
			t.Errorf("detail leaks header value: %+v", d)
		}
	}
}

func TestClassifyKubectlReads(t *testing.T) {
	for src, want := range map[string]string{
		"kubectl config get-contexts":                 "List kube contexts",
		"kubectl config current-context":              "Show the current kube context",
		"kubectl --context dev api-resources -o wide": "List API resource kinds",
	} {
		p, err := classify(t, src, "")
		if err != nil || p.Effect != Read || p.Summary != want {
			t.Errorf("%q: %v %s %q", src, err, p.Effect, p.Summary)
		}
	}
	for _, src := range []string{"kubectl --context dev get secret db", "kubectl --context dev get pods,secrets", "kubectl --context dev get secret/db -o yaml", "kubectl --context dev get Secrets.v1"} {
		if p, err := classify(t, src, ""); err != nil || !p.Stages[0][0].Secrets {
			t.Errorf("%q: secrets flag %v, %v", src, p.Stages, err)
		}
	}
	if p, _ := classify(t, "kubectl --context dev get pods", ""); p.Stages[0][0].Secrets {
		t.Error("pods flagged as secrets")
	}
	for src, want := range map[string]string{
		"kubectl --context dev describe secret db":                "describe secret is not supported",
		"kubectl --context dev get secret db -o jsonpath={.data}": "must be one of",
		"kubectl --context dev config get-contexts":               "takes no --context",
		"kubectl --context dev config view":                       "not supported",
	} {
		if _, err := classify(t, src, ""); err == nil || !strings.Contains(err.Error(), want) {
			t.Errorf("%q: %v lacks %q", src, err, want)
		}
	}
}

func TestClassifyCurlFlags(t *testing.T) {
	p, err := classify(t, `curl -L -X OPTIONS --max-time 5 --max-filesize 1000 https://api.test/i`, "")
	if err != nil {
		t.Fatal(err)
	}
	cr := p.Stages[0][0].Curl
	if p.Effect != Read || cr.Method != "OPTIONS" || !cr.Follow || cr.TimeoutSeconds != 5 || cr.MaxResponseBytes != 1000 {
		t.Errorf("flags = %s %+v", p.Effect, cr)
	}
	p, err = classify(t, `curl -X POST https://api.test/i --data-urlencode 'a=b c' -F d=e`, "")
	if err != nil {
		t.Fatal(err)
	}
	cr = p.Stages[0][0].Curl
	if p.Effect != Write || cr.Method != "POST" || cr.Follow || len(cr.Form) != 2 || cr.Form[0].Value != "b c" {
		t.Errorf("form = %s %+v", p.Effect, cr)
	}
	p, err = classify(t, `curl -X POST https://api.test/i -H 'Content-Type: text/plain' -d 'raw text'`, "")
	if err != nil || p.Stages[0][0].Curl.Body != "raw text" {
		t.Errorf("non-JSON body with a Content-Type: %v %+v", err, p)
	}
	for src, want := range map[string]string{
		`curl -X POST https://api.test/i -F a=@/etc/passwd`:                          "file uploads",
		`curl -X POST https://api.test/i -F nameonly`:                                "name=value",
		`curl -X POST https://api.test/i -F a=b --json '{}'`:                         "not both",
		`curl https://api.test/i --max-time soon`:                                    "not accepted",
		`curl -X POST https://api.test/i -H 'Content-Type: application/json' -d 'x'`: "valid JSON",
	} {
		if _, err := classify(t, src, ""); err == nil || !strings.Contains(err.Error(), want) {
			t.Errorf("%q: %v lacks %q", src, err, want)
		}
	}
}

func TestClassifyCompose(t *testing.T) {
	wt := t.TempDir()
	p, err := classify(t, "kubectl --context dev get pods | kubectl --context dev get nodes", wt)
	if err != nil || p.Effect != Read {
		t.Fatalf("read pipe: %v %v", p.Effect, err)
	}
	p, err = classify(t, "kubectl --context dev get pods && kubectl --context dev delete pod x", wt)
	if err != nil || p.Effect != Destructive {
		t.Fatalf("max effect over && chain: %v %v", p.Effect, err)
	}
	if _, err = classify(t, "kubectl --context dev get pods | kubectl --context dev delete pod x", wt); err == nil || !strings.Contains(err.Error(), "only read commands may be piped") {
		t.Fatalf("write in pipe: %v", err)
	}
	if _, err = classify(t, "curl https://a.test | kubectl --context dev get pods", wt); err == nil || !strings.Contains(err.Error(), "must be the only command") {
		t.Fatalf("curl in pipe: %v", err)
	}
	p, err = classify(t, "kubectl --context dev get pods > out.txt", wt)
	if err != nil || p.Effect != Write {
		t.Fatalf("redirect out raises effect: %v %v", p.Effect, err)
	}
}

func TestCheckDeclared(t *testing.T) {
	p := Plan{Effect: Destructive, Summary: "Delete deployment api in web"}
	if err := CheckDeclared(p, Read); err == nil || !strings.Contains(err.Error(), "declared effect read but this command is destructive") {
		t.Fatalf("lower declaration: %v", err)
	}
	if err := CheckDeclared(p, Write); err == nil {
		t.Fatal("write below destructive must mismatch")
	}
	if err := CheckDeclared(p, Destructive); err != nil {
		t.Fatal(err)
	}
	if err := CheckDeclared(Plan{Effect: Read}, Destructive); err != nil {
		t.Fatalf("higher declaration allowed: %v", err)
	}
	if err := CheckDeclared(p, Effect("bogus")); err == nil {
		t.Fatal("invalid effect")
	}
}

func TestOutsideRefusesTemplates(t *testing.T) {
	s, _ := Parse("kubectl --context dev cp a b", "")
	if p, err := Outside(s, "kubectl --context dev cp a b"); err != nil || !p.Prompt || p.Effect != Destructive || p.Raw == "" {
		t.Fatalf("outside plan: %+v %v", p, err)
	}
	s, _ = Parse("tool {{secret.x}}", "")
	if _, err := Outside(s, "tool {{secret.x}}"); err == nil {
		t.Fatal("template in outside command must be refused")
	}
}
