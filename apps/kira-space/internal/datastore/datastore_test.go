package datastore_test

import (
	"database/sql"
	"maps"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/datastore"
	"github.com/kirathecat/kira-studio/apps/kira-space/tools/coremap/areas"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// coreSchema is kira.db's golden schema.
const coreSchema = "../../../kira-space-gpui/crates/kira-svc-store/tests/testdata/schema.sql"

// kira.db's foreign key to the core's tasks: the one difference between the two files.
const taskKey = " REFERENCES ade_tasks(id)ON DELETE CASCADE"

var (
	space       = regexp.MustCompile(`\s+`)
	punctuation = regexp.MustCompile(`\s*([(),])\s*`)
	comment     = regexp.MustCompile(`--[^\n]*`)
)

// definitions are the tables and indexes of the named tables, layout and name quoting removed.
func definitions(t *testing.T, db *sql.DB, tables []string) map[string]string {
	t.Helper()
	out := map[string]string{}
	for _, table := range tables {
		rows, err := db.Query(`SELECT name, sql FROM sqlite_master WHERE tbl_name = ? AND sql IS NOT NULL`, table)
		if err != nil {
			t.Fatal(err)
		}
		for rows.Next() {
			var name, text string
			if err := rows.Scan(&name, &text); err != nil {
				t.Fatal(err)
			}
			text = strings.ReplaceAll(comment.ReplaceAllString(text, ""), `"`, "")
			out[name] = punctuation.ReplaceAllString(strings.TrimSpace(space.ReplaceAllString(text, " ")), "$1")
		}
		if err := rows.Err(); err != nil {
			t.Fatal(err)
		}
		_ = rows.Close()
	}
	return out
}

// Until the rows move, a new column of the block needs both files.
func TestSchemaEqualsTheCoreFiles(t *testing.T) {
	data, err := datastore.Open(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = data.Close() }()
	schema, err := os.ReadFile(coreSchema)
	if err != nil {
		t.Fatal(err)
	}
	core, err := sqlitex.Open(filepath.Join(t.TempDir(), "kira.db"))
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = core.Close() }()
	if _, err := core.Exec(string(schema)); err != nil {
		t.Fatal(err)
	}

	tables := slices.Concat(areas.BlockTables, areas.SplitTables)
	slices.Sort(tables)
	got, want := definitions(t, data, tables), definitions(t, core, tables)
	if !strings.Contains(want["ade_db_audit"], taskKey) {
		t.Fatalf("kira.db's audit table lost its task key: %s", want["ade_db_audit"])
	}
	want["ade_db_audit"] = strings.Replace(want["ade_db_audit"], taskKey, "", 1)
	for _, name := range slices.Sorted(maps.Keys(want)) {
		if got[name] != want[name] {
			t.Errorf("%s differs:\ndata.db %s\nkira.db %s", name, got[name], want[name])
		}
	}
	for name := range got {
		if _, ok := want[name]; !ok {
			t.Errorf("%s is only in data.db", name)
		}
	}
}

func TestFileHoldsTheBlockTablesOnly(t *testing.T) {
	home := t.TempDir()
	db, err := datastore.Open(home)
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = db.Close() }()

	info, err := os.Stat(filepath.Join(home, datastore.File))
	if err != nil || info.Mode().Perm() != 0o600 {
		t.Errorf("data.db: %v %v", info, err)
	}
	var keys int
	if err := db.QueryRow(`PRAGMA foreign_keys`).Scan(&keys); err != nil || keys != 1 {
		t.Errorf("foreign keys %d, %v", keys, err)
	}
	rows, err := db.Query(`SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'`)
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = rows.Close() }()
	var got []string
	for rows.Next() {
		var name string
		if err := rows.Scan(&name); err != nil {
			t.Fatal(err)
		}
		got = append(got, name)
	}
	want := slices.Concat(areas.BlockTables, areas.SplitTables, []string{"schema_version"})
	slices.Sort(got)
	slices.Sort(want)
	if !slices.Equal(got, want) {
		t.Errorf("tables %v, want %v", got, want)
	}
}
