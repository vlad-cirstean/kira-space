package agentapi

import (
	"context"
	"encoding/json"
	"net/url"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
)

type seed struct {
	name, value, origin string
	kind                keptvars.SourceKind
}

func inputSvc(t *testing.T, seeds ...seed) *Service {
	t.Helper()
	st := keptvars.New(keptvars.Options{})
	t.Cleanup(st.Close)
	for _, s := range seeds {
		_, err := st.Put(keptvars.Put{
			Scope: "external", Name: s.name, Value: json.RawMessage(s.value), Secret: s.kind == keptvars.SourceUser,
			Origin: s.origin, Source: keptvars.Source{Kind: s.kind},
		})
		if err != nil {
			t.Fatal(err)
		}
	}
	return &Service{Kept: st}
}

func withInputs(in Input, decls ...InputDecl) Input {
	in.Inputs = decls
	return in
}

var tokenDecl = InputDecl{Name: "token"}

const originA, originB = "https://a.example", "https://b.example"

func TestInputDecisionTable(t *testing.T) {
	user := func(origin string) seed { return seed{"token", `"V"`, origin, keptvars.SourceUser} }
	script := seed{"token", `"V"`, "", keptvars.SourceScript}
	ref := func(host string) Input { return get("https://" + host + "/p?t={{secret.token}}") }
	unref := func(host string) Input { return get("https://" + host + "/p") }
	cases := []struct {
		name  string
		seeds []seed
		in    Input
		state InputState
		err   string
	}{
		{"none referenced", nil, ref("a.example"), InputNeeded, ""},
		{"none unreferenced", nil, unref("a.example"), "", "declared but not used"},
		{"user same origin referenced", []seed{user(originA)}, ref("a.example"), InputStored, ""},
		{"user same origin default port", []seed{user(originA)}, ref("A.example:443"), InputStored, ""},
		{"user same origin unreferenced", []seed{user(originA)}, unref("a.example"), "", "declared but not used"},
		{"user other origin referenced", []seed{user(originA)}, ref("b.example"), "", "supplied for https://a.example; choose another input name for https://b.example"},
		{"user other origin unreferenced", []seed{user(originA)}, unref("b.example"), "", "declared but not used"},
		{"script entry referenced", []seed{script}, ref("a.example"), "", "made by a script; choose another input name"},
		{"script entry unreferenced", []seed{script}, unref("a.example"), "", "declared but not used"},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			p, err := inputSvc(t, c.seeds...).Plan(withInputs(c.in, tokenDecl))
			if c.err != "" {
				if err == nil || !strings.Contains(err.Error(), c.err) {
					t.Fatalf("err = %v, want %q", err, c.err)
				}
				return
			}
			if err != nil || len(p.Inputs) != 1 || p.Inputs[0].State != c.state {
				t.Fatalf("inputs = %+v, err %v, want state %s", p.Inputs, err, c.state)
			}
			if (c.state == InputNeeded) != (p.MissingInputs() == 1) || (c.state == InputNeeded) != p.Kept[0].Pending {
				t.Fatalf("missing = %d, kept = %+v", p.MissingInputs(), p.Kept)
			}
		})
	}
}

func TestUndeclaredReferenceToUserEntry(t *testing.T) {
	svc := inputSvc(t, seed{"token", `"V"`, originA, keptvars.SourceUser})
	p, err := svc.Plan(get("https://a.example/p?t={{secret.token}}"))
	if err != nil || !p.UsesUserValue() || p.Kept[0].Pending {
		t.Fatalf("same origin: %v %+v", err, p.Kept)
	}
	if _, err := svc.Plan(get("https://b.example/p?t={{secret.token}}")); err == nil || !strings.Contains(err.Error(), "supplied for https://a.example") {
		t.Fatalf("other origin: %v", err)
	}
	if _, err := svc.Plan(get("https://a.example/p?t={{secret.nope}}")); err == nil || !strings.HasSuffix(err.Error(), "declare it in inputs") {
		t.Fatalf("absent: %v", err)
	}
}

func TestPendingInputPositions(t *testing.T) {
	svc := inputSvc(t)
	hdr := Input{Method: "GET", URL: "https://a.example/", Scope: "external", Headers: []NameValue{{Name: "Authorization", Value: "Bearer {{secret.token}}"}}}
	jsonBody := Input{Method: "POST", URL: "https://a.example/", Scope: "external", ContentType: "application/json", Body: `{"t": {{secret.token}}}`}
	quoted := Input{Method: "POST", URL: "https://a.example/", Scope: "external", ContentType: "application/json", Body: `{"t": "{{secret.token}}"}`}
	for name, c := range map[string]struct {
		in  Input
		err string
	}{
		"authority":  {get("https://{{secret.token}}.example/"), "scheme, host or port"},
		"header":     {hdr, ""},
		"json body":  {jsonBody, ""},
		"json quote": {quoted, "without quotes"},
	} {
		t.Run(name, func(t *testing.T) {
			_, err := svc.Plan(withInputs(c.in, tokenDecl))
			if c.err == "" && err != nil || c.err != "" && (err == nil || !strings.Contains(err.Error(), c.err)) {
				t.Fatalf("err = %v, want %q", err, c.err)
			}
		})
	}
}

func TestInputDeclarationRules(t *testing.T) {
	svc := inputSvc(t)
	in := get("https://a.example/{{secret.a}}{{secret.b}}{{secret.c}}{{secret.d}}{{secret.e}}")
	var five []InputDecl
	for _, n := range []string{"a", "b", "c", "d", "e"} {
		five = append(five, InputDecl{Name: n})
	}
	cases := []struct {
		name  string
		decls []InputDecl
		err   string
	}{
		{"five", five, "at most 4 inputs"},
		{"duplicate", []InputDecl{{Name: "a"}, {Name: "a"}}, "declared twice"},
		{"bad name", []InputDecl{{Name: "1a"}}, "temporary variable name"},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			if _, err := svc.Plan(withInputs(in, c.decls...)); err == nil || !strings.Contains(err.Error(), c.err) {
				t.Fatalf("err = %v, want %q", err, c.err)
			}
		})
	}
}

func TestInputRoomOverScopeCap(t *testing.T) {
	st := keptvars.New(keptvars.Options{})
	t.Cleanup(st.Close)
	for i := 0; i < keptvars.MaxScopeEntries; i++ {
		name := "v" + strings.Repeat("a", i%30) + string(rune('A'+i/30))
		if _, err := st.Put(keptvars.Put{Scope: "external", Name: name, Value: json.RawMessage(`1`), Source: keptvars.Source{Kind: keptvars.SourceScript}}); err != nil {
			t.Fatal(err)
		}
	}
	_, err := (&Service{Kept: st}).Plan(withInputs(get("https://a.example/{{secret.token}}"), tokenDecl))
	if err != keptvars.ErrScopeFull {
		t.Fatalf("err = %v", err)
	}
}

func TestSendRefusesMissingInput(t *testing.T) {
	svc := inputSvc(t)
	if _, err := svc.Send(context.Background(), withInputs(get("https://a.example/{{secret.token}}"), tokenDecl), nil); err != errInputMissing {
		t.Fatalf("err = %v", err)
	}
}

func TestUserValueMaskedInEveryForm(t *testing.T) {
	svc := inputSvc(t, seed{"token", `"p@ss w0rd/1"`, originA, keptvars.SourceUser})
	m := newMask(&environments.Opened{}, nil, svc.keptSecrets(), nil)
	for _, echo := range []string{"p@ss w0rd/1", "p%40ss+w0rd%2F1", "p@ss%20w0rd%2F1", "cEBzcyB3MHJkLzE="} {
		if got := m.text("x " + echo + " y"); got != "x {{secret.token}} y" {
			t.Fatalf("echo %q -> %q", echo, got)
		}
	}
}

func TestRedirectGuardBindsUserValueToOrigin(t *testing.T) {
	origin, _ := url.Parse("https://a.example/start")
	hop := func(s string) *url.URL { u, _ := url.Parse(s); return u }
	bound := redirectGuard("GET", nil, execrules.HTTPPolicy{}, origin, true, originA)
	if bound == nil {
		t.Fatal("a user value needs a guard")
	}
	for _, off := range []string{"https://b.example/x", "http://a.example/x", "https://a.example:8443/x"} {
		if err := bound(hop(off)); err == nil || !strings.Contains(err.Error(), "bound to "+originA) {
			t.Fatalf("hop %s: %v", off, err)
		}
	}
	if err := bound(hop("https://A.example/next")); err != nil {
		t.Fatalf("same origin hop: %v", err)
	}
	// An owner who asks on every request: an approved request still may not hop to another host.
	ask := execcmd.Levels{Read: execcmd.Ask, Write: execcmd.Ask, Destructive: execcmd.Ask}
	set, err := execrules.Compile(nil, map[string]execcmd.Levels{"curl": ask})
	if err != nil {
		t.Fatal(err)
	}
	def := redirectGuard("GET", nil, set.HTTP(), origin, true, "")
	if def == nil {
		t.Fatal("an ask rule set needs a guard")
	}
	if err := def(hop("https://a.example/next")); err != nil {
		t.Fatalf("same host hop: %v", err)
	}
	if err := def(hop("http://127.0.0.1:8080/admin")); err == nil {
		t.Fatal("a hop to another host passed under an ask rule set")
	}
}
