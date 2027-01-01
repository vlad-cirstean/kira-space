package dbmcpflow

import (
	"encoding/json"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
)

// A script bound to an environment that holds a secret always asks before an agent runs it, even
// when its policy is allow: the user sees the command before a secret reaches it. Without a secret
// the policy applies.
func TestDbMcpScriptEnvironmentApproval(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)
	f.app.SeedEnvironment(t, "Vault", wireapp.APIVar{Name: "api_key", Value: "k3y", Secret: true})
	f.app.SeedEnvironment(t, "Plain", wireapp.APIVar{Name: "region", Value: "eu"})
	f.createScript(t, scripts.CustomScriptFields{
		Name: "withsecret", Command: `echo "$api_key"`, Environment: "vault", MCP: allowMCP("Reads a secret."),
	}, nil)
	f.createScript(t, scripts.CustomScriptFields{
		Name: "plainenv", Command: `echo "$region"`, Environment: "plain", MCP: allowMCP("Reads a region."),
	}, nil)

	pending := callToolAsync(sess, "run_script", map[string]any{"scriptId": "withsecret", "waitSeconds": 10})
	req := f.pending(t)
	if req.Item.Kind != approvals.KindScriptRun || req.Item.Reason != "permission" {
		t.Fatalf("item = %+v, want a script.run permission item although the policy allows", req.Item)
	}
	var pl struct {
		Env []struct {
			Name, Value string
			Secret      bool
		}
	}
	if err := json.Unmarshal(req.Item.Payload, &pl); err != nil {
		t.Fatal(err)
	}
	if len(pl.Env) != 1 || pl.Env[0].Name != "api_key" || !pl.Env[0].Secret || pl.Env[0].Value != "" || strings.Contains(string(req.Item.Payload), "k3y") {
		t.Fatalf("payload = %s, want the secret listed by name only", req.Item.Payload)
	}
	f.answerItems(t, true, req.Item.ID)
	if res := wait(t, pending); res.IsError || !strings.Contains(text(res), "••••") || strings.Contains(text(res), "k3y") {
		t.Fatalf("approved run = %q, want the secret masked", text(res))
	}

	res := callTool(t, sess, "run_script", map[string]any{"scriptId": "plainenv", "waitSeconds": 10})
	if res.IsError || !strings.Contains(text(res), "eu") || len(f.list(t)) != 0 {
		t.Fatalf("plain environment run = %q with %d approvals, want it to run without asking", text(res), len(f.list(t)))
	}
}
