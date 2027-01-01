package dbmcp

import (
	"encoding/json"
	"os"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// The flow tests write these contracts from literal tables, since they drive the backend over the
// wire; this holds the product tables to them.
func TestContractTables(t *testing.T) {
	t.Run("statement timeout enforcement", func(t *testing.T) {
		var doc struct {
			List []struct {
				Kind             string `json:"kind"`
				StatementTimeout struct {
					Enforcement map[string]string `json:"enforcement"`
				} `json:"statementTimeout"`
			} `json:"list"`
		}
		readContract(t, "dbmcp-statement-timeout", &doc)
		for _, row := range doc.List {
			for _, mode := range []string{"read", "write", "ddl"} {
				if got, want := TimeoutEnforcementOf(row.Kind, mode), row.StatementTimeout.Enforcement[mode]; got != want {
					t.Errorf("TimeoutEnforcementOf(%s, %s) = %q, contract pins %q", row.Kind, mode, got, want)
				}
			}
		}
	})
	t.Run("expensive check state", func(t *testing.T) {
		var doc struct {
			List []struct {
				Name           string `json:"name"`
				Kind           string `json:"kind"`
				ExpensiveQuery struct {
					Check string `json:"check"`
				} `json:"expensiveQuery"`
			} `json:"list"`
		}
		readContract(t, "dbmcp-expensive-query", &doc)
		for _, row := range doc.List {
			c := model.ConnectionSummary{Kind: row.Kind, McpAutoExplain: !strings.HasSuffix(row.Name, "-off")}
			if got := ExpensiveCheckOf(c); got != row.ExpensiveQuery.Check {
				t.Errorf("ExpensiveCheckOf(%s) = %q, contract pins %q", row.Name, got, row.ExpensiveQuery.Check)
			}
		}
	})
}

// readContract decodes a contract's list rows; a contract with none checks nothing, so it fails.
func readContract(t *testing.T, name string, into any) {
	t.Helper()
	b, err := os.ReadFile("../../tests/contract/" + name + ".json")
	if err != nil {
		t.Fatal(err)
	}
	var rows struct {
		List []json.RawMessage `json:"list"`
	}
	if err := json.Unmarshal(b, &rows); err != nil || len(rows.List) == 0 {
		t.Fatalf("contract %s has no list rows: %v", name, err)
	}
	if err := json.Unmarshal(b, into); err != nil {
		t.Fatal(err)
	}
}
