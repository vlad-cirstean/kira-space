package environments_test

import (
	"encoding/base64"
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apifiles/apifilestest"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/datastore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/httpclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/secrets"
)

type corpusCase struct {
	Name     string            `json:"name"`
	Template string            `json:"template"`
	Values   map[string]string `json:"values"`
	Secrets  []string          `json:"secrets"`
	Want     string            `json:"want"`
	Refs     []struct {
		Name     string   `json:"name"`
		Kind     string   `json:"kind"`
		Pipeline []string `json:"pipeline"`
	} `json:"refs"`
}

func loadCorpus(t *testing.T) []corpusCase {
	t.Helper()
	data, err := os.ReadFile(filepath.Join("testdata", "substitution.json"))
	if err != nil {
		t.Fatalf("read corpus: %v", err)
	}
	var cases []corpusCase
	if err := json.Unmarshal(data, &cases); err != nil {
		t.Fatalf("decode corpus: %v", err)
	}
	if len(cases) == 0 {
		t.Fatal("corpus is empty")
	}
	return cases
}

func TestResolveAgainstTheSharedCorpus(t *testing.T) {
	for _, c := range loadCorpus(t) {
		t.Run(c.Name, func(t *testing.T) {
			result := environments.Resolve(c.Template, c.Values, c.Secrets)
			if result.Text != c.Want {
				t.Errorf("Text = %q, want %q", result.Text, c.Want)
			}
			if len(result.Refs) != len(c.Refs) {
				t.Fatalf("Refs = %+v, want %+v", result.Refs, c.Refs)
			}
			for i, ref := range result.Refs {
				want := c.Refs[i]
				if ref.Name != want.Name || string(ref.Kind) != want.Kind {
					t.Errorf("Refs[%d] = {%s %s}, want {%s %s}", i, ref.Name, ref.Kind, want.Name, want.Kind)
				}
				if len(ref.Pipeline) != len(want.Pipeline) {
					t.Errorf("Refs[%d].Pipeline = %v, want %v", i, ref.Pipeline, want.Pipeline)
					continue
				}
				for j, step := range ref.Pipeline {
					if step != want.Pipeline[j] {
						t.Errorf("Refs[%d].Pipeline[%d] = %q, want %q", i, j, step, want.Pipeline[j])
					}
				}
			}
		})
	}
}

// newResolveService opens a real migrated SQLite database and one collection file; addSecret saves
// a secret and references it.
func newResolveService(t *testing.T) (svc *environments.Service, collectionID string, addSecret func(name, value string)) {
	t.Helper()
	t.Setenv("KIRA_SPACE_HOME", t.TempDir())
	db, err := datastore.Open(config.KiraSpaceHome())
	if err != nil {
		t.Fatalf("datastore.Open: %v", err)
	}
	t.Cleanup(func() { _ = db.Close() })
	cipher := secrets.NewInsecure(true)
	fx := apifilestest.New(t, db, cipher)
	seeder := apifilestest.Seeder{Store: fx.Store, Env: fx.Env}
	vars := []apifilestest.Var{}
	seeder.Collection(t, "Orders", vars...)
	cols, _, err := (&repos.CollectionsRepo{DB: db}).List()
	if err != nil || len(cols) != 1 {
		t.Fatalf("collections = %+v (%v), want the seeded one", cols, err)
	}
	addSecret = func(name, value string) {
		vars = append(vars, apifilestest.Var{Name: name, Value: value, Secret: true})
		seeder.Collection(t, "Orders", vars...)
	}
	return environments.NewService(repos.NewEnvironments(db, cipher), repos.NewVariables(db, cipher), nil, fx.EnvSecrets, fx.Secrets), cols[0].ID, addSecret
}

// findUsed reports whether name is in used and what it rendered to, ignoring order.
func findUsed(used []environments.UsedSecret, name string) (environments.UsedSecret, bool) {
	for _, u := range used {
		if u.Name == name {
			return u, true
		}
	}
	return environments.UsedSecret{}, false
}

func TestResolveRequestReturnsExactlyTheSecretsItSubstituted(t *testing.T) {
	svc, collectionID, addSecret := newResolveService(t)

	t.Run("substitutes and reports exactly what it used", func(t *testing.T) {
		addSecret("token", "sekret-value")

		url, headers, body, used, err := svc.ResolveRequest(
			"https://api.example.com/orders",
			[]httpclient.Header{{Name: "Authorization", Value: "Bearer {{token}}"}},
			httpclient.Body{Mode: "none"},
			collectionID, "",
		)
		if err != nil {
			t.Fatalf("ResolveRequest: %v", err)
		}
		if url != "https://api.example.com/orders" {
			t.Errorf("url = %q, unexpectedly changed", url)
		}
		if len(headers) != 1 || headers[0].Value != "Bearer sekret-value" {
			t.Fatalf("headers = %+v, want Authorization: Bearer sekret-value", headers)
		}
		if body.Mode != "none" {
			t.Errorf("body.Mode = %q, want none", body.Mode)
		}
		got, ok := findUsed(used, "token")
		if len(used) != 1 || !ok || got.Rendered != "sekret-value" || got.Placeholder != "{{token}}" {
			t.Fatalf("used = %+v, want one entry {token, sekret-value, {{token}}}", used)
		}
	})

	t.Run("empty when the request references no secret", func(t *testing.T) {
		_, _, _, used, err := svc.ResolveRequest(
			"https://api.example.com/orders?x=plain",
			nil, httpclient.Body{Mode: "none"}, collectionID, "",
		)
		if err != nil {
			t.Fatalf("ResolveRequest: %v", err)
		}
		if len(used) != 0 {
			t.Fatalf("used = %+v, want empty", used)
		}
	})

	// OQ-API-2: a reference naming no secret reaches stage 2 only when no variable defines it.
	t.Run("an unresolved reference fails the send and is listed once", func(t *testing.T) {
		_, _, _, used, err := svc.ResolveRequest(
			"https://api.example.com/orders?a={{base url}}&b={{missing | upper}}&c={{base url}}",
			[]httpclient.Header{{Name: "X-A", Value: "{{nope}}"}}, httpclient.Body{Mode: "raw", Raw: "{{gone}}"}, collectionID, "",
		)
		if err == nil || used != nil {
			t.Fatalf("ResolveRequest = %v, used %+v; want an error and nothing used", err, used)
		}
		for _, name := range []string{"base url", "missing", "nope", "gone"} {
			if !strings.Contains(err.Error(), name) {
				t.Errorf("error %q does not list %q", err, name)
			}
		}
		if strings.Count(err.Error(), "base url") != 1 {
			t.Errorf("error %q lists base url more than once", err)
		}
	})

	// A piped secret's UsedSecret.Rendered is the transformed form, not the plaintext: what
	// environments.Replacer relies on.
	t.Run("a piped secret's Rendered is the transformed form, not the plaintext", func(t *testing.T) {
		addSecret("piped", "hunter2")

		_, headers, _, used, err := svc.ResolveRequest(
			"https://api.example.com/orders",
			[]httpclient.Header{{Name: "X-Signed", Value: "{{piped | base64}}"}},
			httpclient.Body{Mode: "none"}, collectionID, "",
		)
		if err != nil {
			t.Fatalf("ResolveRequest: %v", err)
		}
		wantB64 := base64.StdEncoding.EncodeToString([]byte("hunter2"))
		if len(headers) != 1 || headers[0].Value != wantB64 {
			t.Fatalf("headers = %+v, want X-Signed: %s", headers, wantB64)
		}
		got, ok := findUsed(used, "piped")
		if !ok || got.Rendered != wantB64 || got.Placeholder != "{{piped | base64}}" {
			t.Fatalf("used = %+v, want one entry {piped, %s, {{piped | base64}}}", used, wantB64)
		}
		if strings.Contains(got.Rendered, "hunter2") {
			t.Fatalf("Rendered = %q must never contain the plaintext", got.Rendered)
		}
	})

	// A secret used plainly and piped in one request gives two entries, one per (Name,
	// Placeholder).
	t.Run("a secret used both plainly and piped records two distinct entries", func(t *testing.T) {
		addSecret("dual", "s3cr3t")

		_, headers, _, used, err := svc.ResolveRequest(
			"https://api.example.com/orders",
			[]httpclient.Header{
				{Name: "X-Plain", Value: "{{dual}}"},
				{Name: "X-Signed", Value: "{{dual | base64}}"},
			},
			httpclient.Body{Mode: "none"}, collectionID, "",
		)
		if err != nil {
			t.Fatalf("ResolveRequest: %v", err)
		}
		wantB64 := base64.StdEncoding.EncodeToString([]byte("s3cr3t"))
		if len(headers) != 2 || headers[0].Value != "s3cr3t" || headers[1].Value != wantB64 {
			t.Fatalf("headers = %+v, want plain s3cr3t and base64 %s", headers, wantB64)
		}
		var dualEntries []environments.UsedSecret
		for _, u := range used {
			if u.Name == "dual" {
				dualEntries = append(dualEntries, u)
			}
		}
		if len(dualEntries) != 2 {
			t.Fatalf("dualEntries = %+v, want exactly 2 (one per distinct placeholder)", dualEntries)
		}
	})
}

func TestNamesFindsEveryDistinctReferenceOnce(t *testing.T) {
	got := environments.Names("{{a}}/{{b}}?x={{a}}&y={{ c }}")
	want := []string{"a", "b", "c"}
	if len(got) != len(want) {
		t.Fatalf("Names = %v, want %v", got, want)
	}
	for i, name := range want {
		if got[i] != name {
			t.Errorf("Names[%d] = %q, want %q", i, got[i], name)
		}
	}
}
