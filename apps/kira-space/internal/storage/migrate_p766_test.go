package storage_test

import (
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/migrations"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// 0113 remaps the 7 retired status colours across a parent-table rebuild, keeping ids, positions,
// the defaults row and task references.
func TestMigration0113StatusColours(t *testing.T) {
	db, err := sqlitex.Open(filepath.Join(t.TempDir(), "kira.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = db.Close() })
	all, err := migrations.All()
	if err != nil {
		t.Fatal(err)
	}
	if err := sqlitex.Migrate(db, migrationsBefore(all, 113)); err != nil {
		t.Fatal(err)
	}
	if _, err := db.Exec(`DELETE FROM ade_task_status_defaults`); err != nil {
		t.Fatal(err)
	}
	if _, err := db.Exec(`DELETE FROM ade_task_statuses`); err != nil {
		t.Fatal(err)
	}
	old := []string{"grey", "brown", "red", "orange", "amber", "yellow", "lime", "green", "teal", "cyan", "sky", "blue", "indigo", "violet", "purple", "pink"}
	for i, c := range old {
		if _, err := db.Exec(`INSERT INTO ade_task_statuses (id, name, color, position) VALUES (?, ?, ?, ?)`, "s-"+c, c, c, i); err != nil {
			t.Fatal(err)
		}
	}
	if _, err := db.Exec(`INSERT INTO ade_task_status_defaults (slot, status_id) VALUES ('new', 's-brown'), ('step', 's-lime'), ('review', 's-sky'), ('finished', 's-pink')`); err != nil {
		t.Fatal(err)
	}
	if _, err := db.Exec(`INSERT INTO ade_tasks (id, kind, status_id, color, created_at) VALUES ('t', 'task', 's-indigo', 0, 1)`); err != nil {
		t.Fatal(err)
	}
	if err := sqlitex.Migrate(db, migrationsBefore(all, 133)); err != nil {
		t.Fatal(err)
	}
	var got string
	if err := db.QueryRow(`SELECT group_concat(id || ':' || color || ':' || position, ',') FROM (SELECT * FROM ade_task_statuses ORDER BY position)`).Scan(&got); err != nil {
		t.Fatal(err)
	}
	want := "s-grey:grey:0,s-brown:orange:1,s-red:red:2,s-orange:orange:3,s-amber:amber:4,s-yellow:amber:5,s-lime:green:6,s-green:green:7," +
		"s-teal:cyan:8,s-cyan:cyan:9,s-sky:cyan:10,s-blue:blue:11,s-indigo:blue:12,s-violet:purple:13,s-purple:purple:14,s-pink:pink:15"
	if got != want {
		t.Fatalf("statuses = %s, want %s", got, want)
	}
	if err := db.QueryRow(`SELECT group_concat(slot || ':' || status_id, ',') FROM (SELECT * FROM ade_task_status_defaults ORDER BY slot)`).Scan(&got); err != nil {
		t.Fatal(err)
	}
	if want := "finished:s-pink,new:s-brown,review:s-sky,step:s-lime"; got != want {
		t.Fatalf("defaults = %s, want %s", got, want)
	}
	if err := db.QueryRow(`SELECT status_id FROM ade_tasks WHERE id = 't'`).Scan(&got); err != nil || got != "s-indigo" {
		t.Fatalf("task status = %q, %v", got, err)
	}
	var violations int
	if err := db.QueryRow(`SELECT count(*) FROM pragma_foreign_key_check`).Scan(&violations); err != nil || violations != 0 {
		t.Fatalf("foreign_key_check = %d, %v", violations, err)
	}
}
