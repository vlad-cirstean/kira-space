package dbmcpflow

import (
	"encoding/json"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/keptvars"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

// typedSecret is what the user types in the card; nothing the agent, a log or the op log holds may
// carry it.
const typedSecret = "typed-secret-value-42"

func inputAnswer(itemID, value string) approvals.AnswerArgs {
	opts, _ := json.Marshal(map[string]any{"inputs": map[string]string{"apikey": value}})
	return approvals.AnswerArgs{IDs: []string{itemID}, Approve: true, Options: map[string]json.RawMessage{itemID: opts}}
}

type inputPayload struct {
	Inputs []struct{ Name, State, Origin, KeptID string }
	Kept   []struct {
		ID, Name string
		Pending  bool
		Secret   bool
	}
}

// TestKeptVarsUserReveal: Settings lists a user entry with its origin and no value; Reveal asks the
// gate and shows it once confirmed; UI half: kept-variables-user.spec.ts.
func TestKeptVarsUserReveal(t *testing.T) {
	f := newFixture(t)
	f.clearKept(t)
	m, err := f.put(t, testseam.KeepVariableArgs{
		Scope: externalScope, Name: "apikey", Value: json.RawMessage(`"` + typedSecret + `"`), Secret: true,
		Origin: "https://api.example.test",
		Source: keptvars.Source{Kind: keptvars.SourceUser, MCP: "exec", Tool: "exec", Request: "GET https://api.example.test/users", Client: "claude-code"},
	})
	if err != nil {
		t.Fatal(err)
	}
	opts := []wireapp.ContractOption{flowtest.Replace(m.ID, "kv_apikey"), flowtest.Mask("createdAt", "expiresAt")}

	list, err := f.app.W.KeptVars.List()
	if err != nil || len(list.Entries) != 1 {
		t.Fatalf("list = %+v, %v", list, err)
	}
	if e := list.Entries[0]; !e.Secret || e.Preview != "" || e.Origin != "https://api.example.test" || e.Source.Kind != "user" {
		t.Fatalf("entry = %+v, want a secret user entry with its origin and no preview", e)
	}
	if strings.Contains(mustJSON(t, list), typedSecret) {
		t.Fatal("the listing holds the value")
	}
	f.app.Contract(t, "kept-vars-user", "KeptVarsService.List", list, opts...)

	f.app.Contract(t, "kept-vars-user", "args:KeptVarsService.Reveal", bridge.KeptRevealArgs{ID: m.ID}, opts...)
	first, err := f.app.W.KeptVars.Reveal(bridge.KeptRevealArgs{ID: m.ID})
	if err != nil {
		t.Fatal(err)
	}
	if first.Outcome != "confirmation-required" || first.Value != nil {
		t.Fatalf("first reveal = %+v, want confirmation-required with no value", first)
	}
	f.app.Contract(t, "kept-vars-user", "KeptVarsService.Reveal#confirmation", first, opts...)
	shown, err := f.app.W.KeptVars.Reveal(bridge.KeptRevealArgs{ID: m.ID, Confirmed: true})
	if err != nil || shown.Outcome != "revealed" || shown.Value == nil || *shown.Value != typedSecret {
		t.Fatalf("confirmed reveal = %+v, %v, want the value", shown, err)
	}
	f.app.Contract(t, "kept-vars-user", "KeptVarsService.Reveal", bridge.KeptReveal{Value: shown.Value, Outcome: shown.Outcome}, opts...)
	if _, err := f.app.W.KeptVars.Reveal(bridge.KeptRevealArgs{ID: "kv_missing", Confirmed: true}); err == nil {
		t.Fatal("reveal of a missing id succeeded")
	}
}

// noValueAnywhere fails when the op log holds value.
func (f *fixture) noValueAnywhere(t *testing.T, value string) {
	t.Helper()
	recent, err := f.app.W.Ops.Recent(bridge.OpsRecentArgs{Limit: 100})
	if err != nil {
		t.Fatal(err)
	}
	if strings.Contains(mustJSON(t, recent), value) {
		t.Errorf("the op log holds the typed value")
	}
}
