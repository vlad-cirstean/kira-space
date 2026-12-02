package dbmcpflow

import (
	"encoding/json"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// The test client connects through the external server, whose one kept scope is "external".
const externalScope = "external"

var keptSource = keptvars.Source{
	Kind: keptvars.SourceScript, MCP: "api", Tool: "api_request", Request: "GET {{base_url}}/users", Client: "claude-code",
}

// keep stores a value as an earlier request would have.
func (f *fixture) keep(t *testing.T, scope, name, value string) keptvars.Meta {
	t.Helper()
	m, err := f.app.W.Kept.Put(keptvars.Put{Scope: scope, Name: name, Value: json.RawMessage(value), Source: keptSource})
	if err != nil {
		t.Fatalf("keep %s: %v", name, err)
	}
	return m
}

func jsonPost(envID, url, body string) map[string]any {
	args := apiArgs(envID, "POST", url)
	args["body"] = body
	args["contentType"] = "application/json"
	return args
}

// TestKeptVarsChainedRequest: a request names a kept list in its JSON body; the card lists the variable
// and where it is read, and the send inserts the value. A server that echoes the body back shows the
// value to the agent: only the request itself is template-only (see Known open items).
// UI half: tests/ui/studio/approvals-api-kept.spec.ts.
func TestKeptVarsService(t *testing.T) {
	f := newFixture(t)
	f.app.W.Kept.ClearAll()
	long := make([]int, 800)
	for i := range long {
		long[i] = 100000 + i
	}
	longJSON, _ := json.Marshal(long)
	ids := f.keep(t, externalScope, "ids", string(longJSON))
	word := f.keep(t, "session:abc", "word", `"hello"`)
	sec, err := f.app.W.Kept.Put(keptvars.Put{
		Scope: externalScope, Name: "token", Value: json.RawMessage(`"tok-plain"`), Secret: true,
		Source: keptvars.Source{Kind: keptvars.SourceUser, MCP: "api", Tool: "api_request", Request: "input token", Client: "claude-code"},
	})
	if err != nil {
		t.Fatal(err)
	}
	ids2 := []keptvars.Meta{ids, word, sec}
	opts := []flowharness.ContractOption{flowharness.Replace(ids.ID, "kv_ids"), flowharness.Replace(word.ID, "kv_word"), flowharness.Replace(sec.ID, "kv_token")}

	list, err := f.app.W.KeptVars.List()
	if err != nil {
		t.Fatal(err)
	}
	if len(list.Entries) != len(ids2) || list.RetentionMinutes != 60 {
		t.Fatalf("list = %+v, want three entries and 60 minutes", list)
	}
	var sawLong, sawSecret bool
	for _, e := range list.Entries {
		switch e.Name {
		case "ids":
			sawLong = e.PreviewTruncated && e.Items == 800 && e.ScopeLabel == "External clients"
		case "token":
			sawSecret = e.Secret && e.Preview == ""
		}
	}
	if !sawLong || !sawSecret {
		t.Fatalf("entries = %+v, want a truncated list preview and a secret with none", list.Entries)
	}
	if strings.Contains(mustJSON(t, list), "tok-plain") {
		t.Fatal("the listing holds a secret value")
	}
	f.app.Contract(t, "kept-vars", "KeptVarsService.List", list, opts...)

	full, err := f.app.W.KeptVars.Value(bridge.KeptValueArgs{ID: ids.ID})
	if err != nil || full.JSON != string(longJSON) || full.Type != "array" {
		t.Fatalf("Value = %+v, %v, want the whole list", full.Type, err)
	}
	f.app.Contract(t, "kept-vars", "KeptVarsService.Value", bridge.KeptValue{JSON: `["a"]`, Type: "array"})
	if _, err := f.app.W.KeptVars.Value(bridge.KeptValueArgs{ID: sec.ID}); err == nil {
		t.Fatal("Value of a secret succeeded")
	}
	if _, err := f.app.W.KeptVars.Value(bridge.KeptValueArgs{ID: "kv_missing"}); err == nil {
		t.Fatal("Value of a missing id succeeded")
	}

	f.app.Contract(t, "kept-vars", "args:KeptVarsService.Clear", bridge.KeptClearArgs{IDs: []string{word.ID}}, opts...)
	if n, err := f.app.W.KeptVars.Clear(bridge.KeptClearArgs{IDs: []string{word.ID}}); err != nil || n != 1 {
		t.Fatalf("Clear = %d, %v, want 1", n, err)
	}
	if n, err := f.app.W.KeptVars.ClearAll(); err != nil || n != 2 {
		t.Fatalf("ClearAll = %d, %v, want 2", n, err)
	}
	if left, _ := f.app.W.KeptVars.List(); len(left.Entries) != 0 {
		t.Fatalf("entries after ClearAll = %+v", left.Entries)
	}
}

// TestKeptVarsRetentionSetting: the retention leaf is read per Put and validated.
func TestKeptVarsRetentionSetting(t *testing.T) {
	f := newFixture(t)
	set := func(m int) error {
		_, err := f.app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{KeptRetentionMinutes: &m}}})
		return err
	}
	if err := set(4); err == nil {
		t.Fatal("retention 4 accepted, want a range error")
	}
	if err := set(241); err == nil {
		t.Fatal("retention 241 accepted, want a range error")
	}
	if err := set(10); err != nil {
		t.Fatal(err)
	}
	f.app.Contract(t, "kept-vars", "args:SettingsService.Set#retention", bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{KeptRetentionMinutes: ptr(10)}}})
	m := f.keep(t, externalScope, "short", "1")
	if got := m.ExpiresAt.Sub(m.CreatedAt); got != 10*time.Minute {
		t.Fatalf("ttl = %v, want 10m", got)
	}
}

func mustJSON(t *testing.T, v any) string {
	t.Helper()
	b, err := json.Marshal(v)
	if err != nil {
		t.Fatal(err)
	}
	return string(b)
}
