package dbmcpflow

import (
	"encoding/json"
	"path/filepath"
	"strings"
	"testing"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
)

// execFixture adds a kubeconfig path to the fixture; the fake kubectl persona answers by scenario rule.
type execFixture struct {
	*fixture
	cfg string
}

func newExecFixture(t *testing.T, opts ...flowharness.Opt) *execFixture {
	t.Helper()
	f := newFixture(t, opts...)
	k := &execFixture{fixture: f, cfg: filepath.Join(f.app.Home, "kubeconfig")}
	t.Setenv("KUBECONFIG", k.cfg)
	return k
}

func wantToolError(t *testing.T, res *mcp.CallToolResult, sub string) {
	t.Helper()
	if !res.IsError || !strings.Contains(text(res), sub) {
		t.Fatalf("result = %q (error %v), want a tool error containing %q", text(res), res.IsError, sub)
	}
}

func keptPutUser(name, value string) keptvars.Put {
	return keptvars.Put{Scope: externalScope, Name: name, Value: json.RawMessage(`"` + value + `"`), Secret: true,
		Source: keptvars.Source{Kind: keptvars.SourceUser, MCP: "exec", Tool: "exec", Request: "input " + name, Client: "claude-code"}}
}

func (k *execFixture) dropKept(name string) {
	for _, m := range k.app.W.Kept.List(externalScope) {
		if m.Name == name {
			k.app.W.Kept.Clear(m.ID)
		}
	}
}
