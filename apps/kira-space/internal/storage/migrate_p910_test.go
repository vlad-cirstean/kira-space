package storage_test

import (
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/migrations"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// 0138 gives each task the open network and an empty allowlist; the mode is a closed set.
func TestMigration0138TaskNetwork(t *testing.T) {
	db, err := sqlitex.Open(filepath.Join(t.TempDir(), "kira.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = db.Close() })
	all, err := migrations.All()
	if err != nil {
		t.Fatal(err)
	}
	if err := sqlitex.Migrate(db, migrationsBefore(all, 138)); err != nil {
		t.Fatal(err)
	}
	if _, err := db.Exec(`INSERT INTO ade_tasks (id, kind, color, created_at) VALUES ('t1', 'task', 0, 1)`); err != nil {
		t.Fatal(err)
	}
	if err := sqlitex.Migrate(db, all); err != nil {
		t.Fatal(err)
	}
	var network, hosts string
	if err := db.QueryRow(`SELECT sandbox_network, sandbox_hosts FROM ade_tasks WHERE id = 't1'`).Scan(&network, &hosts); err != nil || network != "on" || hosts != "[]" {
		t.Fatalf("task network = %q %q, %v, want on []", network, hosts, err)
	}
	if _, err := db.Exec(`UPDATE ade_tasks SET sandbox_network = 'maybe' WHERE id = 't1'`); err == nil {
		t.Fatal("an unknown network mode was accepted")
	}
}
