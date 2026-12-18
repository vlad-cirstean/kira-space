package storage_test

import (
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/migrations"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// 0139 marks existing rows' bases as explicit.
func TestMigration0139BaseInferred(t *testing.T) {
	db, err := sqlitex.Open(filepath.Join(t.TempDir(), "kira.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = db.Close() })
	all, err := migrations.All()
	if err != nil {
		t.Fatal(err)
	}
	if err := sqlitex.Migrate(db, migrationsBefore(all, 139)); err != nil {
		t.Fatal(err)
	}
	if _, err := db.Exec(`INSERT INTO ade_tasks (id, kind, color, created_at) VALUES ('t1', 'task', 0, 1)`); err != nil {
		t.Fatal(err)
	}
	if _, err := db.Exec(`INSERT INTO code_repos (id, name, root, repo_id, sort_order, created_at) VALUES ('r1', 'r', '/r', 'g1', 0, 1)`); err != nil {
		t.Fatal(err)
	}
	if _, err := db.Exec(`INSERT INTO ade_task_branches (id, task_id, code_repo_id, name, kind, position, added_at) VALUES ('b1', 't1', 'r1', 'x', 'mine', 0, 1)`); err != nil {
		t.Fatal(err)
	}
	if err := sqlitex.Migrate(db, migrationsBefore(all, 141)); err != nil {
		t.Fatal(err)
	}
	var inferred int
	if err := db.QueryRow(`SELECT base_inferred FROM ade_task_branches WHERE id = 'b1'`).Scan(&inferred); err != nil || inferred != 0 {
		t.Fatalf("base_inferred = %d, %v, want 0", inferred, err)
	}
}
