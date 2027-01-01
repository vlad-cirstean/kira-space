package dbmcpflow

import (
	"encoding/json"
	"strings"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// maskTarget names the masked table and column per engine: customers, or notes on SQLite.
func maskTarget(e engine) (table, column, reviewPrefix string, columns []string) {
	switch e.kind {
	case "sqlite":
		return "notes", "body", "notes.", []string{"id", "body"}
	case "postgres":
		return "customers", "name", "kira_test.app.customers.", []string{"id", "name", "region_id"}
	}
	return "customers", "name", "kira_test.customers.", []string{"id", "name", "region_id"}
}

func firstCell(t *testing.T, r *mcp.CallToolResult) string {
	t.Helper()
	var out struct {
		Rows [][]any `json:"rows"`
	}
	if err := json.Unmarshal([]byte(text(r)), &out); err != nil || len(out.Rows) == 0 || len(out.Rows[0]) == 0 {
		t.Fatalf("result %q: want a first cell (%v)", text(r), err)
	}
	s, _ := out.Rows[0][len(out.Rows[0])-1].(string)
	return s
}

// Masking, redaction and column review on every SQL engine; Mongo and Redis have no columns to
// mask.
func TestDbMcpEngineMasking(t *testing.T) {
	engineTest(t, []string{"postgres", "mysql", "mariadb", "clickhouse", "sqlite"}, func(t *testing.T, e engine, f *fixture, sess *mcp.ClientSession) {
		table, column, prefix, all := maskTarget(e)
		// Column review drops a column by name on every table, so scope it to the table under test.
		f.engineConn(t, e, func(c *model.ConnectionFields) {
			if e.kind != "sqlite" {
				c.McpTables = []string{strings.TrimSuffix(prefix, ".")}
			}
		})
		qualified := e.customers
		sel := "select " + column + " from " + qualified + " order by id limit 1"

		baseline := firstCell(t, e.run(t, sess, f.connID, sel, "read"))
		if baseline == "" || baseline == "[redacted]" {
			t.Fatalf("baseline %s = %q, want real data", e.kind, baseline)
		}
		if _, err := f.app.W.MaskRules.Upsert(bridge.MaskRulesUpsertArgs{ConnectionID: f.connID, Fields: model.MaskRuleFields{TableName: table, ColumnName: column, Kind: "redact"}}); err != nil {
			t.Fatal(err)
		}

		// browse_table masks; a custom query reads stored values.
		browseCustomers := func(args map[string]any) *mcp.CallToolResult {
			t.Helper()
			a := map[string]any{"path": e.customersPathOr()}
			for k, v := range args {
				a[k] = v
			}
			return browse(t, sess, f.connID, a)
		}
		if r := e.run(t, sess, f.connID, sel, "read"); r.IsError || firstCell(t, r) != baseline {
			t.Fatalf("%s run_query under a mask rule = %q, want %q", e.kind, text(r), baseline)
		}
		res := browseCustomers(nil)
		if out := decodeBrowse(t, res); len(out.Rows) == 0 || strings.Contains(text(res), baseline) || !strings.Contains(text(res), "[redacted]") {
			t.Fatalf("%s masked browse = %q", e.kind, text(res))
		}
		if e.kind == "postgres" {
			// A failing browse keeps its engine message back.
			bad := browseCustomers(map[string]any{"filters": []any{map[string]any{"column": "id", "op": "eq", "value": "zz-not-an-id"}}})
			if !bad.IsError || !strings.Contains(text(bad), "message withheld") || strings.Contains(text(bad), "zz-not-an-id") {
				t.Fatalf("%s failing browse under mask = %q, want a withheld message", e.kind, text(bad))
			}
		}

		// Column review: only id reviewed, so every other column is withheld from a browse.
		rules, err := f.app.W.MaskRules.List(bridge.MaskRulesListArgs{ConnectionID: f.connID})
		if err != nil || len(rules) != 1 {
			t.Fatalf("rules = %v (%v)", rules, err)
		}
		if err := f.app.W.MaskRules.Delete(bridge.MaskRulesDeleteArgs{ID: rules[0].ID}); err != nil {
			t.Fatal(err)
		}
		f.setReviewed(t, prefix+"id")
		f.refreshColumns(t)
		testx.WaitUntil(t, 10*time.Second, func() bool {
			return len(f.columnReview(t, sess)) == len(all)-1
		})
		star := browseCustomers(nil)
		cols, withheld := f.resultColumns(t, star)
		if star.IsError || len(cols) != 1 || len(withheld) != len(all)-1 || strings.Contains(text(star), baseline) {
			t.Fatalf("%s browse with review = %v withheld %v (%q), want id only", e.kind, cols, withheld, text(star))
		}
		reviewed := []string{prefix + "id", prefix + column}
		f.setReviewed(t, reviewed...)
		f.refreshColumns(t)
		star = browseCustomers(nil)
		cols, _ = f.resultColumns(t, star)
		found := false
		for _, c := range cols {
			found = found || c == column
		}
		if !found {
			t.Fatalf("%s browse after reviewing %s = %v, want it returned", e.kind, column, cols)
		}
	})
}

func (e engine) customersPathOr() string {
	if e.customersPath != "" {
		return e.customersPath
	}
	return tablePath("main", "notes")
}
