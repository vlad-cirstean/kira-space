package storage_test

import (
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/migrations"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// 0137 drops the session sandboxes an agent chose at spawn and gives each task the off sandbox.
func TestMigration0137TaskSandbox(t *testing.T) {
	db, err := sqlitex.Open(filepath.Join(t.TempDir(), "kira.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = db.Close() })
	all, err := migrations.All()
	if err != nil {
		t.Fatal(err)
	}
	if err := sqlitex.Migrate(db, migrationsBefore(all, 137)); err != nil {
		t.Fatal(err)
	}
	if _, err := db.Exec(`PRAGMA foreign_keys = OFF`); err != nil {
		t.Fatal(err)
	}
	for _, q := range []string{
		`INSERT INTO ade_tasks (id, kind, color, created_at) VALUES ('t1', 'task', 0, 1)`,
		`INSERT INTO ade_session_sandbox (session_id, access) VALUES ('s1', 'write')`,
	} {
		if _, err := db.Exec(q); err != nil {
			t.Fatalf("%s: %v", q, err)
		}
	}
	if err := sqlitex.Migrate(db, all); err != nil {
		t.Fatal(err)
	}
	var n int
	if err := db.QueryRow(`SELECT COUNT(*) FROM ade_session_sandbox`).Scan(&n); err != nil || n != 0 {
		t.Fatalf("session sandboxes = %d, %v, want none", n, err)
	}
	var access string
	var harden int
	if err := db.QueryRow(`SELECT sandbox_access, sandbox_harden FROM ade_tasks WHERE id = 't1'`).Scan(&access, &harden); err != nil || access != "off" || harden != 0 {
		t.Fatalf("task sandbox = %q %d, %v, want off 0", access, harden, err)
	}
}
