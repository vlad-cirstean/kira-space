package dbmcpflow

import (
	"encoding/json"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wirestream"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

// browse_table gives the agent no spelling that reads a real name; run_query is not masked. UI
// half: tests/ui/studio/mask-copy.spec.ts.
func TestMaskRuleHoldsAcrossGridCopyAndAgentRead(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)
	f.execSQL(t,
		"create table composite_pk (tenant_id integer not null, entity_id integer not null, name text, primary key (tenant_id, entity_id))",
		"insert into composite_pk values (1, 1, 'Ada Lovelace'), (1, 2, 'Pat O''Brien'), (1, 3, null), (2, 1, 'Ada Lovelace')",
	)
	_, err := f.app.W.MaskRules.Upsert(bridge.MaskRulesUpsertArgs{ConnectionID: f.connID, Fields: model.MaskRuleFields{
		TableName: "*", ColumnName: "name", Kind: maskKindName, KeepHint: true,
	}})
	if err != nil {
		t.Fatal(err)
	}

	rules, err := f.app.W.MaskRules.List(bridge.MaskRulesListArgs{ConnectionID: f.connID})
	if err != nil || len(rules) != 1 {
		t.Fatalf("MaskRules.List = %+v (%v), want the one rule", rules, err)
	}
	f.app.Contract(t, "studio-mask", "rules", rules, flowtest.Mask("id", "connectionId", "createdAt", "updatedAt"))

	// The rule is in the connection YAML: a second window and a restart see it.
	yamls, _ := filepath.Glob(filepath.Join(f.app.ConfigDir("connections"), "*"))
	var inYAML bool
	for _, p := range yamls {
		if b, err := os.ReadFile(p); err == nil && strings.Contains(string(b), "name") && strings.Contains(string(b), maskKindName) {
			inYAML = true
		}
	}
	if !inYAML {
		t.Fatalf("no connection file under %v holds the mask rule", yamls)
	}

	// The grid page the UI half replays.
	if st, err := f.app.W.Connections.Connect(bridge.ConnectionsIDArgs{ID: f.connID}); err != nil || st.Status != "connected" {
		t.Fatalf("Connect = %+v (%v)", st, err)
	}
	ds := f.app.DataStream(t)
	page, _, err := ds.Read(wirestream.ReadArgs{ConnectionID: f.connID, Path: tablePath("main", "composite_pk")})
	if err != nil {
		t.Fatal(err)
	}
	f.app.Contract(t, "studio-mask", "rows", page.Rows)

	// What the grid copies with the preview on: tab-separated rows, names masked, NULL empty.
	// The committed copy text holds what the app's masker makes of the seeded names.
	masked := map[string]string{"Ada Lovelace": "A•• L•••••••", "Pat O'Brien": "P•• O••••••"}
	var tsv []string
	var names []string
	for _, row := range page.Rows {
		cell := ""
		if s, ok := row[2].(string); ok {
			cell = masked[s]
			names = append(names, cell)
		}
		tsv = append(tsv, row[0].(string)+"\t"+row[1].(string)+"\t"+cell)
	}
	for _, n := range names {
		if strings.Contains(n, "Lovelace") || strings.Contains(n, "Brien") {
			t.Fatalf("masked name %q still holds a real name", n)
		}
	}
	if names[0] != names[len(names)-1] {
		t.Fatalf("same name masked to %q and %q, want one output", names[0], names[len(names)-1])
	}
	f.app.Contract(t, "studio-mask", "copy:tsv", strings.Join(tsv, "\n"))

	// The agent gets the same masked values through browse_table.
	res := browse(t, sess, f.connID, map[string]any{"path": tablePath("main", "composite_pk")})
	var out browseOut
	if err := json.Unmarshal([]byte(text(res)), &out); err != nil {
		t.Fatalf("browse_table %q: %v", text(res), err)
	}
	if got := out.names("name"); !reflect.DeepEqual(got, names) {
		t.Fatalf("browse_table names = %v, want the grid's masked %v", got, names)
	}
	f.app.Contract(t, "studio-mask", "mcp:browse", out.Rows)

	// A browse has no spelling that reaches a real name: alias, expression, comparison, order.
	for _, args := range []map[string]any{
		{"columns": []any{"name as n"}},
		{"columns": []any{"lower(name)"}},
		{"columns": []any{"NAME"}},
		{"filters": []any{map[string]any{"column": "name", "op": "eq", "value": "Ada Lovelace"}}},
		{"filters": []any{map[string]any{"column": "name", "op": "like", "value": "Ada%"}}},
		{"order": []any{map[string]any{"column": "name", "direction": "asc"}}},
	} {
		r := browseTableOf(t, sess, f.connID, "composite_pk", args)
		if body := strings.ToLower(text(r)); !r.IsError || strings.Contains(body, "lovelace ") || strings.Contains(body, "brien") {
			t.Fatalf("browse_table %v = %s, want a refusal with no real name", args, text(r))
		}
	}

	// A custom query is not masked: the read mode alone decides it.
	if r := runQuery(t, sess, f.connID, `select name from composite_pk`); r.IsError || !strings.Contains(text(r), "Ada Lovelace") {
		t.Fatalf("run_query = %s, want the real names", text(r))
	}

	// The rule survives a restart.
	f.app.Restart()
	again, err := f.app.W.MaskRules.List(bridge.MaskRulesListArgs{ConnectionID: f.connID})
	if err != nil || len(again) != 1 || again[0].ColumnName != "name" {
		t.Fatalf("rules after restart = %+v (%v), want the one rule", again, err)
	}
}
