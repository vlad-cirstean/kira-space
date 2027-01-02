package datastore_test

import (
	"os"
	"path/filepath"
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/datastore"
	"github.com/kirathecat/kira-studio/apps/kira-space/tools/coremap/areas"
)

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
