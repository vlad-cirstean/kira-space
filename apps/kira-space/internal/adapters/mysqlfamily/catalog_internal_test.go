package mysqlfamily

import "testing"

// White-box: hard to reach live because MariaDB's REFERENTIAL_CONSTRAINTS shows no row for a db-level
// wildcard SELECT grant (MySQL-only repro in mysqlfamily_test.go "referencedBy").

type fkRow struct {
	name, col, refDB, refTable, refCol, onDelete, onUpdate string
}

func fkRowGet(r fkRow) (name, col, refDatabase, refTable, refCol, onDelete, onUpdate string) {
	return r.name, r.col, r.refDB, r.refTable, r.refCol, r.onDelete, r.onUpdate
}

func TestGroupForeignKeys_SameNameDifferentSchemaNotMerged(t *testing.T) {
	rows := []fkRow{
		{name: "fk_dup", col: "id", refDB: "kira_test", refTable: "fk_collision_a", refCol: "customer_id", onDelete: "RESTRICT", onUpdate: "RESTRICT"},
		{name: "fk_dup", col: "id", refDB: "kira_analytics", refTable: "fk_collision_b", refCol: "customer_id", onDelete: "RESTRICT", onUpdate: "RESTRICT"},
	}
	got := groupForeignKeys(rows, fkRowGet)
	if len(got) != 2 {
		t.Fatalf("got %d ForeignKeyMeta, want 2 (a colliding constraint name in a different schema must not merge): %+v", len(got), got)
	}
	for _, fk := range got {
		if fk.Name != "fk_dup" {
			t.Errorf("Name = %q, want fk_dup", fk.Name)
		}
		if len(fk.Columns) != 1 || fk.Columns[0] != "id" {
			t.Errorf("Columns = %v, want [id] (not merged with the other schema's row)", fk.Columns)
		}
	}
	if got[0].ReferencedPath == got[1].ReferencedPath {
		t.Errorf("both entries share ReferencedPath %q, want one per schema", got[0].ReferencedPath)
	}
}

func TestGroupForeignKeys_SameNameSameSchemaCompositeKeyStillMerges(t *testing.T) {
	// A genuine multi-column constraint: two KEY_COLUMN_USAGE rows, same name/schema/table, one
	// per column — must still fold into a single ForeignKeyMeta with both columns, not two.
	rows := []fkRow{
		{name: "fk_composite", col: "a", refDB: "kira_test", refTable: "child", refCol: "parent_a", onDelete: "CASCADE", onUpdate: "CASCADE"},
		{name: "fk_composite", col: "b", refDB: "kira_test", refTable: "child", refCol: "parent_b", onDelete: "CASCADE", onUpdate: "CASCADE"},
	}
	got := groupForeignKeys(rows, fkRowGet)
	if len(got) != 1 {
		t.Fatalf("got %d ForeignKeyMeta, want 1 (same schema/table/name must still merge into one composite key): %+v", len(got), got)
	}
	if want := []string{"a", "b"}; len(got[0].Columns) != 2 || got[0].Columns[0] != want[0] || got[0].Columns[1] != want[1] {
		t.Errorf("Columns = %v, want %v", got[0].Columns, want)
	}
}

// A hand-rolled LastIndex split left brackets on URI-mode IPv6 hosts ("[::1]"), matching no certificate;
// net.SplitHostPort strips them.
func TestParseHost(t *testing.T) {
	cases := []struct {
		name string
		addr string
		want string
	}{
		{"ipv4 with port", "127.0.0.1:3306", "127.0.0.1"},
		{"hostname with port", "db.example.com:3306", "db.example.com"},
		{"ipv6 with port, brackets stripped", "[::1]:3306", "::1"},
		{"ipv6 loopback, brackets stripped", "[2001:db8::1]:3306", "2001:db8::1"},
		{"no port at all is passed through unchanged", "db.example.com", "db.example.com"},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			if got := parseHost(tc.addr); got != tc.want {
				t.Errorf("parseHost(%q) = %q, want %q", tc.addr, got, tc.want)
			}
		})
	}
}
