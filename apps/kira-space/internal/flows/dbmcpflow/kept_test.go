package dbmcpflow

import (
	"encoding/json"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/keptvars"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

// The test client connects through the external server, whose one kept scope is "external".
const externalScope = "external"

var keptSource = keptvars.Source{
	Kind: keptvars.SourceScript, MCP: "exec", Tool: "exec", Request: "GET {{base_url}}/users", Client: "claude-code",
}

// keptEntry is one kept variable as the Settings pane reads it, with its value.
type keptEntry struct {
	keptvars.Meta
	Value json.RawMessage
}

// put keeps a variable as a finished call would.
func (f *fixture) put(t *testing.T, args testseam.KeepVariableArgs) (keptvars.Meta, error) {
	t.Helper()
	return f.app.Test.KeepVariable(ctx, args)
}

// keptIn is the kept variables of one scope that has no task, by the label Settings shows.
func (f *fixture) keptIn(t *testing.T, scope string) []bridge.KeptEntryView {
	t.Helper()
	label := scope
	if scope == externalScope {
		label = "External clients"
	}
	list, err := f.app.W.KeptVars.List()
	if err != nil {
		t.Fatal(err)
	}
	var out []bridge.KeptEntryView
	for _, e := range list.Entries {
		if e.ScopeLabel == label {
			out = append(out, e)
		}
	}
	return out
}

func (f *fixture) keptEntry(t *testing.T, scope, name string) (keptEntry, bool) {
	t.Helper()
	for _, e := range f.keptIn(t, scope) {
		if e.Name != name {
			continue
		}
		out := keptEntry{Meta: keptvars.Meta{
			ID: e.ID, Scope: scope, Name: e.Name, Type: e.Type, Bytes: e.Bytes, Items: e.Items, Secret: e.Secret,
			Source: keptvars.Source{
				Kind: keptvars.SourceKind(e.Source.Kind), MCP: e.Source.MCP, Tool: e.Source.Tool,
				Request: e.Source.Request, Client: e.Source.Client, TaskID: e.Source.TaskID,
			},
			CreatedAt: e.CreatedAt, ExpiresAt: e.ExpiresAt, Origin: e.Origin,
		}}
		out.Value = f.keptJSON(t, e)
		return out, true
	}
	return keptEntry{}, false
}

// keptJSON is the entry's value; a secret goes through Reveal, which shows a string bare.
func (f *fixture) keptJSON(t *testing.T, e bridge.KeptEntryView) json.RawMessage {
	t.Helper()
	if !e.Secret {
		v, err := f.app.W.KeptVars.Value(bridge.KeptValueArgs{ID: e.ID})
		if err != nil {
			t.Fatalf("value of %s: %v", e.Name, err)
		}
		return json.RawMessage(v.JSON)
	}
	got, err := f.app.W.KeptVars.Reveal(bridge.KeptRevealArgs{ID: e.ID, Confirmed: true})
	if err != nil || got.Value == nil {
		t.Fatalf("reveal %s: %+v, %v", e.Name, got, err)
	}
	if e.Type != "string" {
		return json.RawMessage(*got.Value)
	}
	b, err := json.Marshal(*got.Value)
	if err != nil {
		t.Fatal(err)
	}
	return b
}

func (f *fixture) clearKept(t *testing.T) {
	t.Helper()
	if _, err := f.app.W.KeptVars.ClearAll(); err != nil {
		t.Fatal(err)
	}
}

// keep stores a value as an earlier request would have.
func (f *fixture) keep(t *testing.T, scope, name, value string) keptvars.Meta {
	t.Helper()
	m, err := f.put(t, testseam.KeepVariableArgs{Scope: scope, Name: name, Value: json.RawMessage(value), Source: keptSource})
	if err != nil {
		t.Fatalf("keep %s: %v", name, err)
	}
	return m
}

// A server echoing the body back shows the value to the agent: only the request itself is
// template-only (see docs/architecture/known-open-items.md).
func TestKeptVarsService(t *testing.T) {
	f := newFixture(t)
	f.clearKept(t)
	long := make([]int, 800)
	for i := range long {
		long[i] = 100000 + i
	}
	longJSON, _ := json.Marshal(long)
	ids := f.keep(t, externalScope, "ids", string(longJSON))
	word := f.keep(t, "session:abc", "word", `"hello"`)
	sec, err := f.put(t, testseam.KeepVariableArgs{
		Scope: externalScope, Name: "token", Value: json.RawMessage(`"tok-plain"`), Secret: true,
		Source: keptvars.Source{Kind: keptvars.SourceUser, MCP: "exec", Tool: "exec", Request: "input token", Client: "claude-code"},
	})
	if err != nil {
		t.Fatal(err)
	}
	ids2 := []keptvars.Meta{ids, word, sec}
	opts := []wireapp.ContractOption{flowtest.Replace(ids.ID, "kv_ids"), flowtest.Replace(word.ID, "kv_word"), flowtest.Replace(sec.ID, "kv_token")}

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
	f.app.Contract(t, "kept-vars", "args:SettingsService.Set#retention", bridge.SettingsSetArgs{Patch: model.SettingsPatch{DbMcp: &model.DbMcpPatch{KeptRetentionMinutes: new(10)}}})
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
