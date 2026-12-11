package execrules

import (
	"net/url"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
)

func curlRule(action string, hosts, methods []string) Rule {
	return Rule{Action: execcmd.Action(action), Tool: "curl", Verbs: methods, Targets: hosts, Effects: []string{"*"}}
}

func kubeRule(action string, verbs, targets, effects []string) Rule {
	return Rule{Action: execcmd.Action(action), Tool: "kubectl", Verbs: verbs, Targets: targets, Effects: effects}
}

func curlDefaults(a execcmd.Action) map[string]execcmd.Levels {
	return map[string]execcmd.Levels{"curl": {Read: a, Write: a, Destructive: a}}
}

func TestDecidePrecedence(t *testing.T) {
	any := []string{"*"}
	cases := []struct {
		name     string
		rules    []Rule
		defaults map[string]execcmd.Levels
		req      Request
		want     execcmd.Action
	}{
		{"built-in kubectl read asks", nil, nil, Request{Tool: "kubectl", Verb: "get", Target: "dev", Effect: execcmd.Read}, execcmd.Ask},
		{"built-in kubectl write asks", nil, nil, Request{Tool: "kubectl", Verb: "scale", Target: "dev", Effect: execcmd.Write}, execcmd.Ask},
		{"stored default beats built-in", nil, map[string]execcmd.Levels{"kubectl": {Read: "allow", Write: "ask", Destructive: "deny"}},
			Request{Tool: "kubectl", Verb: "delete", Target: "dev", Effect: execcmd.Destructive}, execcmd.Deny},
		{"ask rule beats allow default", []Rule{kubeRule("ask", []string{"get"}, []string{"dev"}, any)}, nil,
			Request{Tool: "kubectl", Verb: "get", Target: "dev", Effect: execcmd.Read}, execcmd.Ask},
		{"allow beats ask", []Rule{kubeRule("ask", any, any, any), kubeRule("allow", any, any, any)}, nil,
			Request{Tool: "kubectl", Verb: "scale", Target: "dev", Effect: execcmd.Write}, execcmd.Allow},
		{"deny beats allow in any order", []Rule{kubeRule("deny", []string{"delete"}, any, any), kubeRule("allow", any, any, any)}, nil,
			Request{Tool: "kubectl", Verb: "delete", Target: "dev", Effect: execcmd.Destructive}, execcmd.Deny},
		{"deny leaves other verbs", []Rule{kubeRule("allow", any, any, any), kubeRule("deny", []string{"delete"}, any, any)}, nil,
			Request{Tool: "kubectl", Verb: "get", Target: "dev", Effect: execcmd.Read}, execcmd.Allow},
		{"effect filter", []Rule{kubeRule("allow", any, any, []string{"write"})}, nil,
			Request{Tool: "kubectl", Verb: "delete", Target: "dev", Effect: execcmd.Destructive}, execcmd.Ask},
		{"name glob with slash", []Rule{kubeRule("deny", any, []string{"arn:aws:eks:*/prod-*"}, any)}, nil,
			Request{Tool: "kubectl", Verb: "get", Target: "arn:aws:eks:eu/prod-1", Effect: execcmd.Read}, execcmd.Deny},
		{"name glob mismatch", []Rule{kubeRule("deny", any, []string{"kind-*"}, any)}, nil,
			Request{Tool: "kubectl", Verb: "get", Target: "prod", Effect: execcmd.Read}, execcmd.Ask},
		{"tool isolation", []Rule{curlRule("deny", any, any)}, nil,
			Request{Tool: "kubectl", Verb: "get", Target: "dev", Effect: execcmd.Read}, execcmd.Ask},
		{"unknown tool denies", nil, nil, Request{Tool: "nope", Effect: execcmd.Read}, execcmd.Deny},
		{"host port", []Rule{curlRule("allow", []string{"127.0.0.1:8080"}, any)}, curlDefaults("deny"),
			Request{Tool: "curl", Verb: "GET", URL: mustURL("http://127.0.0.1:8080/"), Effect: execcmd.Read}, execcmd.Allow},
		{"host port mismatch", []Rule{curlRule("allow", []string{"127.0.0.1:8080"}, any)}, curlDefaults("deny"),
			Request{Tool: "curl", Verb: "GET", URL: mustURL("http://127.0.0.1:9090/"), Effect: execcmd.Read}, execcmd.Deny},
		{"wildcard domain skips apex", []Rule{curlRule("allow", []string{"*.example.com"}, any)}, curlDefaults("deny"),
			Request{Tool: "curl", Verb: "GET", URL: mustURL("https://example.com/"), Effect: execcmd.Read}, execcmd.Deny},
		{"wildcard domain matches subdomain", []Rule{curlRule("allow", []string{"*.example.com"}, any)}, curlDefaults("deny"),
			Request{Tool: "curl", Verb: "PUT", URL: mustURL("https://a.b.example.com/"), Effect: execcmd.Write}, execcmd.Allow},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			s, err := Compile(c.rules, c.defaults)
			if err != nil {
				t.Fatal(err)
			}
			if got := s.Decide(c.req).Action; got != c.want {
				t.Fatalf("action = %s, want %s", got, c.want)
			}
		})
	}
}

func mustURL(s string) *url.URL {
	u, err := url.Parse(s)
	if err != nil {
		panic(err)
	}
	return u
}

func TestHTTPDecide(t *testing.T) {
	local := curlRule("allow", []string{"127.0.0.1"}, []string{"GET"})
	wild := curlRule("allow", []string{"*.example.com"}, []string{"*"})
	noDelete := curlRule("deny", []string{"*"}, []string{"DELETE"})
	askGet := curlRule("ask", []string{"127.0.0.1"}, []string{"GET"})
	const (
		allowed   = "allowed"
		unmatched = "unmatched"
		ask       = "ask"
	)
	cases := []struct {
		name    string
		rules   []Rule
		def     execcmd.Action // "" keeps the built-in (ask)
		method  string
		url     string
		verdict string
	}{
		{"no rules ask", nil, "", "DELETE", "https://anything.test/x", unmatched},
		{"no rules deny", nil, "deny", "GET", "https://anything.test/x", "no rule matches it"},
		{"default deny names effect", nil, "deny", "POST", "https://anything.test/x", "curl write requests"},
		{"no rules deny names nothing allowed", nil, "deny", "GET", "https://anything.test/x", "Allowed: nothing, there is no allow rule"},
		{"default allow", nil, "allow", "DELETE", "https://anything.test/x", allowed},
		{"allow match deny default", []Rule{local}, "deny", "GET", "http://127.0.0.1:1234/echo", allowed},
		{"ask rule", []Rule{askGet}, "allow", "GET", "http://127.0.0.1:1234/echo", ask},
		{"error lists allow rules", []Rule{local, wild}, "deny", "POST", "http://127.0.0.1:1234/echo", "Allowed: GET on 127.0.0.1; any method on *.example.com"},
		{"error hides path and query", []Rule{local}, "deny", "POST", "http://127.0.0.1:1234/secret?token=abc", "POST http://127.0.0.1:1234 is not"},
		{"deny beats allow", []Rule{local, wild, noDelete}, "ask", "DELETE", "https://api.example.com/x", `denied by the curl rule "deny curl DELETE on *"`},
		{"deny leaves other methods", []Rule{wild, noDelete}, "deny", "GET", "https://api.example.com/x", allowed},
		{"idna host", []Rule{curlRule("allow", []string{"bücher.example"}, []string{"*"})}, "deny", "GET", "https://xn--bcher-kva.example/", allowed},
		{"ipv6 literal", []Rule{curlRule("allow", []string{"[::1]:80"}, []string{"*"})}, "deny", "GET", "http://[::1]/", allowed},
		{"options is read", []Rule{local}, "deny", "OPTIONS", "http://127.0.0.1/", "not allowed"},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			var defs map[string]execcmd.Levels
			if c.def != "" {
				defs = curlDefaults(c.def)
			}
			s, err := Compile(c.rules, defs)
			if err != nil {
				t.Fatal(err)
			}
			v, err := s.HTTP().Decide(c.method, mustURL(c.url))
			switch c.verdict {
			case allowed, unmatched, ask:
				want := map[string]Verdict{allowed: VerdictAllowed, unmatched: VerdictUnmatched, ask: VerdictAsk}[c.verdict]
				if err != nil || v != want {
					t.Fatalf("verdict = %v err %v, want %s", v, err, c.verdict)
				}
			default:
				if err == nil || !strings.Contains(err.Error(), c.verdict) {
					t.Fatalf("want error containing %q, got %v", c.verdict, err)
				}
				if strings.Contains(err.Error(), "token=abc") {
					t.Fatalf("error leaks query: %v", err)
				}
			}
		})
	}
}

func TestHTTPAllowsAll(t *testing.T) {
	deny := curlRule("deny", []string{"*"}, []string{"DELETE"})
	for _, c := range []struct {
		rules []Rule
		def   execcmd.Action
		want  bool
	}{
		{nil, "", true},
		{nil, "ask", true},
		{nil, "deny", false},
		{nil, "allow", false},
		{[]Rule{deny}, "ask", false},
	} {
		var defs map[string]execcmd.Levels
		if c.def != "" {
			defs = curlDefaults(c.def)
		}
		s, err := Compile(c.rules, defs)
		if err != nil {
			t.Fatal(err)
		}
		if got := s.HTTP().AllowsAll(); got != c.want {
			t.Errorf("rules %d default %q: AllowsAll = %v, want %v", len(c.rules), c.def, got, c.want)
		}
	}
	if !(HTTPPolicy{}).AllowsAll() {
		t.Error("zero policy must allow all")
	}
}

func TestHTTPCheckHop(t *testing.T) {
	local := curlRule("allow", []string{"127.0.0.1"}, []string{"GET"})
	noDelete := curlRule("deny", []string{"127.0.0.1"}, []string{"DELETE"})
	askAll := curlRule("ask", []string{"*"}, []string{"*"})
	const refuseHop = "a redirect must go to a host an allow rule matches"
	cases := []struct {
		name     string
		rules    []Rule
		def      execcmd.Action
		method   string
		url      string
		want     string // "" follows
		approved bool   // approved at http://127.0.0.1:9/start
	}{
		{"no rules ask unapproved refused", nil, "ask", "GET", "https://anywhere.test/x", refuseHop, false},
		{"no rules ask approved same host follows", nil, "ask", "GET", "https://127.0.0.1:9/x", "", true},
		{"no rules ask approved other host refused", nil, "ask", "GET", "http://169.254.169.254/x", "stay on the approved host", true},
		{"no rules deny refuses", nil, "deny", "GET", "https://anywhere.test/x", refuseHop, false},
		{"allow match follows", []Rule{local}, "ask", "GET", "http://127.0.0.1:9/x", "", false},
		{"unmatched host refused", []Rule{local}, "ask", "GET", "https://other.test/x", refuseHop, false},
		{"unmatched method refused", []Rule{local}, "ask", "POST", "http://127.0.0.1:9/x", refuseHop, false},
		{"deny match refused", []Rule{local, noDelete}, "ask", "DELETE", "http://127.0.0.1:9/x", "denied by the curl rule", false},
		{"deny default unmatched refused", []Rule{local}, "deny", "GET", "https://other.test/x", refuseHop, false},
		{"approved same host other scheme follows", []Rule{noDelete}, "ask", "GET", "https://127.0.0.1:9/x", "", true},
		{"approved other host refused", []Rule{noDelete}, "ask", "GET", "https://other.test/x", "stay on the approved host", true},
		{"approved same host other port refused", []Rule{noDelete}, "ask", "GET", "http://127.0.0.1:10/x", "stay on the approved host", true},
		{"approved same host deny still wins", []Rule{noDelete}, "ask", "DELETE", "http://127.0.0.1:9/x", "denied by the curl rule", true},
		{"ask rule unapproved refused", []Rule{askAll}, "allow", "GET", "http://127.0.0.1:9/x", refuseHop, false},
		{"ask rule approved same host follows", []Rule{askAll}, "allow", "GET", "http://127.0.0.1:9/x", "", true},
		{"hop error hides path and query", []Rule{local}, "ask", "GET", "https://other.test/secret?token=abc", "GET https://other.test matches no allow rule", false},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			s, err := Compile(c.rules, curlDefaults(c.def))
			if err != nil {
				t.Fatal(err)
			}
			err = s.HTTP().CheckHop(c.method, mustURL(c.url), mustURL("http://127.0.0.1:9/start"), c.approved)
			switch {
			case c.want == "" && err != nil:
				t.Fatalf("want follow, got %v", err)
			case c.want != "" && (err == nil || !strings.Contains(err.Error(), c.want)):
				t.Fatalf("want error containing %q, got %v", c.want, err)
			}
			if err != nil && (strings.Contains(err.Error(), "token=abc") || strings.Contains(err.Error(), "/secret")) {
				t.Fatalf("error leaks path or query: %v", err)
			}
		})
	}
}

func TestCompileRejects(t *testing.T) {
	ok := curlRule("allow", []string{"a.test"}, []string{"GET"})
	many := func(n int) []string {
		s := make([]string, n)
		for i := range s {
			s[i] = "a.test"
		}
		return s
	}
	with := func(f func(*Rule)) []Rule { r := ok; f(&r); return []Rule{r} }
	cases := []struct {
		name  string
		rules []Rule
		defs  map[string]execcmd.Levels
		want  string
	}{
		{"bad action", with(func(r *Rule) { r.Action = "maybe" }), nil, "rule 1: action"},
		{"unknown tool", with(func(r *Rule) { r.Tool = "nope" }), nil, `tool "nope"`},
		{"http prefix", []Rule{ok, curlRule("allow", []string{"http://a.test"}, []string{"GET"})}, nil, `rule 2: target "http://a.test"`},
		{"path", with(func(r *Rule) { r.Targets = []string{"a/b"} }), nil, `target "a/b"`},
		{"empty targets", with(func(r *Rule) { r.Targets = nil }), nil, "targets"},
		{"too many targets", with(func(r *Rule) { r.Targets = many(51) }), nil, "targets"},
		{"empty verbs", with(func(r *Rule) { r.Verbs = nil }), nil, "verbs"},
		{"lowercase method", with(func(r *Rule) { r.Verbs = []string{"get"} }), nil, `verb "get"`},
		{"duplicate verb", with(func(r *Rule) { r.Verbs = []string{"GET", "GET"} }), nil, "listed twice"},
		{"star mixed", with(func(r *Rule) { r.Verbs = []string{"*", "GET"} }), nil, `verb "*"`},
		{"bad effect", with(func(r *Rule) { r.Effects = []string{"bogus"} }), nil, `effect "bogus"`},
		{"empty effects", with(func(r *Rule) { r.Effects = nil }), nil, "effects"},
		{"name chars", []Rule{kubeRule("allow", []string{"*"}, []string{"a b"}, []string{"*"})}, nil, `target "a b"`},
		{"default unknown tool", nil, map[string]execcmd.Levels{"nope": {Read: "ask", Write: "ask", Destructive: "ask"}}, "not an exec tool"},
		{"default bad level", nil, map[string]execcmd.Levels{"curl": {Read: "ask", Write: "x", Destructive: "ask"}}, "allow, ask or deny"},
		{"too many rules", func() []Rule {
			r := make([]Rule, 101)
			for i := range r {
				r[i] = ok
			}
			return r
		}(), nil, "at most 100"},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			if _, err := Compile(c.rules, c.defs); err == nil || !strings.Contains(err.Error(), c.want) {
				t.Fatalf("want error containing %q, got %v", c.want, err)
			}
		})
	}
}
