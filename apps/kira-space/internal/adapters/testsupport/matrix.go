// matrix.go is the harness for the complete permutation suite: auth/config cases plus the Scenario/Then seam for per-adapter
// functional coverage. Case, Outcome and RunMatrix live here once so each authmatrix_test.go declares only its table.
package testsupport

import (
	"context"
	"net/url"
	"os"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

const matrixEnv = "KIRA_TEST_MATRIX"

// FixturePassword is the shared password of every container fixture's baked-in principal, exported so
// authmatrix tests do not retype it. It must never be a substring of another fixture identifier.
const FixturePassword = "kira-fixture-pw"

// RequireMatrix skips unless the complete suite was asked for. Call it before any StartX fixture so an ordinary
// `go test ./...` never pays for a container only this tier needs.
func RequireMatrix(t *testing.T) {
	t.Helper()
	if os.Getenv(matrixEnv) != "1" {
		t.Skip("set " + matrixEnv + "=1 to run the permutation matrix (scripts/test-matrix.sh)")
	}
}

// Principal is a server-side identity a case needs, created in the shared container and removed with the test. f is the
// adapter's fixture pointer, untyped because each Setup closure knows its type.
type Principal struct {
	Name  string
	Setup func(t *testing.T, f any)
}

// ClearAwsEnv unsets AWS_ACCESS_KEY_ID/AWS_SECRET_ACCESS_KEY/AWS_SESSION_TOKEN/AWS_PROFILE for one subtest: this sandbox's
// outbound proxy injects placeholder AWS_* credentials that would mask the "no credentials" case.
var ClearAwsEnv = &Principal{
	Name: "clear ambient AWS env",
	Setup: func(t *testing.T, _ any) {
		t.Helper()
		for _, k := range []string{"AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY", "AWS_SESSION_TOKEN", "AWS_PROFILE"} {
			old, had := os.LookupEnv(k)
			_ = os.Unsetenv(k)
			t.Cleanup(func() {
				if had {
					_ = os.Setenv(k, old)
				}
			})
		}
	},
}

// SeedAmbientAwsEnv makes AWS_ACCESS_KEY_ID/AWS_SECRET_ACCESS_KEY ambient for one subtest (t.Setenv): fields-mode cases need
// them for LoadDefaultConfig, and a GitHub Actions runner otherwise fails on a real EC2-IMDS lookup.
var SeedAmbientAwsEnv = &Principal{
	Name: "seed ambient AWS env",
	Setup: func(t *testing.T, _ any) {
		t.Helper()
		t.Setenv("AWS_ACCESS_KEY_ID", LocalStackStaticAccessKey)
		t.Setenv("AWS_SECRET_ACCESS_KEY", LocalStackStaticSecret)
	},
}

// Outcome is what Connect must produce. With Succeed, FailWith/NotCode are ignored; otherwise FailWith asserts the exact
// code and NotCode that the failure is anything but that code.
type Outcome struct {
	Succeed  bool
	FailWith adapters.ErrorCode
	NotCode  adapters.ErrorCode
	Details  map[string]string // asserted as a subset of ConnectInfo.Details
}

// Case is one connection configuration plus the connect outcome it must produce, and the Scenarios to run once it connects.
type Case struct {
	Name      string
	Principal *Principal // nil = the fixture's own base config needs no extra principal
	Config    func(base model.ResolvedConnectionConfig) model.ResolvedConnectionConfig
	Expect    Outcome
	Then      []Scenario // per-adapter follow-up for a Succeed case
}

// Scenario is one thing to do with a connection that came up: per-adapter functional coverage (load/write/delete/filter/DDL).
type Scenario struct {
	Name     string
	Requires func(adapters.Caps) bool // skip where the adapter does not claim the capability
	Run      func(t *testing.T, a adapters.Adapter, cfg model.ResolvedConnectionConfig)
}

// runMatrixCase runs one Case: Principal.Setup, Connect, assert Outcome, each passing Scenario, Disconnect.
func runMatrixCase(t *testing.T, kind string, fixture any, deps adapters.Deps, base model.ResolvedConnectionConfig, c Case) {
	if c.Principal != nil {
		c.Principal.Setup(t, fixture)
	}
	cfg := base
	if c.Config != nil {
		cfg = c.Config(base)
	}

	a, err := adapters.CreateAdapter(kind, deps)
	if err != nil {
		t.Fatalf("CreateAdapter(%s): %v", kind, err)
	}

	info, err := a.Connect(context.Background(), cfg, adapters.NewOpCtx("matrix-"+kind))

	if c.Expect.Succeed {
		if err != nil {
			t.Fatalf("Connect: want success, got %v", err)
		}
		t.Cleanup(func() { _ = a.Disconnect(context.Background()) })
		for k, want := range c.Expect.Details {
			if got := info.Details[k]; got != want {
				t.Errorf("Details[%s] = %q, want %q", k, got, want)
			}
		}
		for _, s := range c.Then {
			if s.Requires != nil && !s.Requires(a.Caps()) {
				continue
			}
			t.Run(s.Name, func(t *testing.T) { s.Run(t, a, cfg) })
		}
		return
	}

	if err == nil {
		t.Fatal("Connect: want an error, got nil")
	}
	// The op log persists this error text to disk: verify a failed connect never echoes the password in either config shape,
	// without putting the error in CI logs on a real leak.
	if p := cfg.Password; p != nil && *p != "" && strings.Contains(err.Error(), *p) {
		t.Error("Connect error text contains the connection password verbatim")
	}
	for _, secret := range secretsFromURI(cfg.URI) {
		if strings.Contains(err.Error(), secret) {
			t.Error("Connect error text contains a URI-embedded secret verbatim")
		}
	}
	code, _ := adapters.CodeOf(err)
	if c.Expect.FailWith != "" && code != c.Expect.FailWith {
		t.Errorf("code = %v, want %v (err: %v)", code, c.Expect.FailWith, err)
	}
	if c.Expect.NotCode != "" && code == c.Expect.NotCode {
		t.Errorf("code = %v, must not be %v (err: %v)", code, c.Expect.NotCode, err)
	}
}

// RunMatrix drives every case as a subtest after RequireMatrix; kind is the adapter's registry name, fixture goes untouched
// to each Principal.Setup.
func RunMatrix(t *testing.T, kind string, fixture any, base model.ResolvedConnectionConfig, cases []Case) {
	t.Helper()
	RequireMatrix(t)
	deps := adapters.Deps{Log: func(level, message string) {}}

	for _, c := range cases {
		t.Run(c.Name, func(t *testing.T) { runMatrixCase(t, kind, fixture, deps, base, c) })
	}
}

// uriSecretQueryKeys is a local copy of connfiles secretOptionKeys: importing that package would invert the dependency.
var uriSecretQueryKeys = map[string]bool{
	"password": true, "sslpassword": true, "tlscertificatekeyfilepassword": true, "proxypassword": true,
}

// secretsFromURI extracts a uri-mode case's embedded secrets (userinfo password and each secret query value): they live in
// cfg.URI, not cfg.Password, and the leak assertion needs them.
func secretsFromURI(uri *string) []string {
	if uri == nil {
		return nil
	}
	idx := strings.Index(*uri, "://")
	if idx < 0 {
		return nil
	}
	rest := (*uri)[idx+3:]
	authority, query := rest, ""
	if i := strings.IndexAny(rest, "/?#"); i >= 0 {
		authority = rest[:i]
		if q := strings.IndexByte(rest[i:], '?'); q >= 0 {
			query = rest[i+q+1:]
			if h := strings.IndexByte(query, '#'); h >= 0 {
				query = query[:h]
			}
		}
	}

	var out []string
	if at := strings.LastIndex(authority, "@"); at >= 0 {
		if colon := strings.IndexByte(authority[:at], ':'); colon >= 0 && colon+1 < at {
			out = append(out, authority[colon+1:at])
		}
	}
	for _, pair := range strings.Split(query, "&") {
		key, raw, _ := strings.Cut(pair, "=")
		if !uriSecretQueryKeys[strings.ToLower(key)] || raw == "" {
			continue
		}
		value, err := url.QueryUnescape(raw)
		if err != nil {
			value = raw
		}
		out = append(out, value)
	}
	return out
}

// RunScenarios applies RunMatrix's Requires gate outside a matrix table, so one scenario backs both tiers. It skips
// RequireMatrix: Tier-1 callers run unconditionally.
func RunScenarios(t *testing.T, a adapters.Adapter, cfg model.ResolvedConnectionConfig, scenarios ...Scenario) {
	t.Helper()
	for _, s := range scenarios {
		if s.Requires != nil && !s.Requires(a.Caps()) {
			continue
		}
		t.Run(s.Name, func(t *testing.T) { s.Run(t, a, cfg) })
	}
}
