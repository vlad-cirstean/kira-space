package dbmcpflow

import (
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
)

// Backend half of tests/ui/studio/e2e-kept-secret.spec.ts (contract e2e-kept-secret): a login script keeps a
// session token as a secret and the account as a plain value; the user previews the plain one, reveals the
// secret behind the local-auth gate, and a follow-up request reads both while the agent never sees the token.

const (
	secretKey = "e2e-kept-secret"
	loginKeep = `secret.session_token = response.json.token; plain.account_id = response.json.account; return {account: response.json.account, orders: response.json.orders.length};`
)

type secretCard struct {
	Script struct {
		Transform struct {
			MayKeep []struct {
				Name   string
				Secret bool
			}
		}
	}
	Kept []struct {
		Name, Preview string
		Secret        bool
	}
}

func TestDbMcpQueryScriptKeepSecret(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)

	res := callTool(t, sess, "run_query", f.queryScriptArgs(scriptStmt, "read", `secret.note_key = result.rows[0][1]; return {count: result.rows.length};`))
	if res.IsError || !strings.Contains(text(res), `"name":"note_key","type":"string","items":0,"secret":true`) || strings.Contains(text(res), "one") {
		t.Fatalf("result = %s, want a secret summary and no cell", text(res))
	}
	e, ok := f.keptValue(t, "note_key")
	if !ok || !e.Secret || e.Origin != "" || e.Source.MCP != "db" || string(e.Value) != `"one"` {
		t.Fatalf("stored = %+v ok=%v, want a secret from the db script bound to no origin", e.Meta, ok)
	}
	if e.Source.Kind != keptvars.SourceScript {
		t.Fatalf("source = %s, want script", e.Source.Kind)
	}
	read := callTool(t, sess, "run_query", f.queryScriptArgs(scriptStmt, "read", `return plain.note_key;`))
	if !read.IsError || !strings.Contains(text(read), `"note_key" is secret;`) {
		t.Fatalf("read back = %s, want the secret refusal", text(read))
	}
	read = callTool(t, sess, "run_query", f.queryScriptArgs(scriptStmt, "read", `return secret.note_key;`))
	if !read.IsError || !strings.Contains(text(read), `"note_key" is secret;`) {
		t.Fatalf("secret read back = %s, want the secret refusal", text(read))
	}
}
