package repos

import (
	"database/sql"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/datastore"
)

type planCase struct {
	name   string
	b      interface{ Build() (string, []any) }
	want   string
	noTemp bool
}

func planDB(t *testing.T) *sql.DB {
	t.Helper()
	db, err := datastore.Open(t.TempDir())
	if err != nil {
		t.Fatalf("datastore.Open: %v", err)
	}
	t.Cleanup(func() { _ = db.Close() })
	return db
}

func planOf(t *testing.T, db *sql.DB, query string, args []any) string {
	t.Helper()
	rows, err := db.Query("EXPLAIN QUERY PLAN "+query, args...)
	if err != nil {
		t.Fatalf("EXPLAIN %q: %v", query, err)
	}
	defer rows.Close()
	var parts []string
	for rows.Next() {
		var id, parent, unused int
		var detail string
		if err := rows.Scan(&id, &parent, &unused, &detail); err != nil {
			t.Fatal(err)
		}
		parts = append(parts, detail)
	}
	return strings.Join(parts, " | ")
}

// checkPlans pins that a hot query keeps its plan: no temp B-tree where the index orders the
// result, and the intended index serves the lookup.
func checkPlans(t *testing.T, db *sql.DB, cases ...planCase) {
	t.Helper()
	for _, c := range cases {
		q, args := c.b.Build()
		plan := planOf(t, db, q, args)
		if !strings.Contains(plan, c.want) {
			t.Errorf("%s: plan %q lacks %q", c.name, plan, c.want)
		}
		if c.noTemp && strings.Contains(plan, "TEMP B-TREE") {
			t.Errorf("%s: plan %q has a temp B-tree", c.name, plan)
		}
	}
}
