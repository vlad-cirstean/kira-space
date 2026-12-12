package storage_test

import (
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/migrations"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// 0133 turns each task's stored status into a status.set event when its events do not already say
// it, maps old events from status ids to names, and drops the status list and columns.
func TestMigration0133StatusText(t *testing.T) {
	db, err := sqlitex.Open(filepath.Join(t.TempDir(), "kira.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = db.Close() })
	all, err := migrations.All()
	if err != nil {
		t.Fatal(err)
	}
	if err := sqlitex.Migrate(db, migrationsBefore(all, 133)); err != nil {
		t.Fatal(err)
	}
	task := func(id, status, by string) string {
		return `INSERT INTO ade_tasks (id, kind, color, created_at, status_id, status_by) VALUES ('` + id + `', 'task', 0, 1, '` + status + `', '` + by + `')`
	}
	for _, q := range []string{
		`INSERT INTO ade_task_statuses (id, name, color, position) VALUES ('long', 'abcdefghijklmnopqrstuvwxy', 'grey', 4)`,
		task("default", "todo", "auto"),
		task("auto", "in-review", "auto"),
		task("user", "done", "user"),
		task("long", "long", "auto"),
		task("said", "in-progress", "auto"),
		task("stale", "todo", "user"),
		`INSERT INTO ade_task_events (id, task_id, at, kind, actor_role, data) VALUES ('e1', 'said', 5, 'status.set', 'orchestrator', '{"status":"in-progress"}')`,
		`INSERT INTO ade_task_events (id, task_id, at, kind, actor_role, data) VALUES ('e2', 'stale', 5, 'status.set', 'orchestrator', '{"status":"in-review"}')`,
		`INSERT INTO ade_task_events (id, task_id, at, kind, actor_role, data) VALUES ('e3', 'stale', 6, 'step.enter', 'orchestrator', '{"step":"plan"}')`,
	} {
		if _, err := db.Exec(q); err != nil {
			t.Fatalf("%s: %v", q, err)
		}
	}
	if err := sqlitex.Migrate(db, all); err != nil {
		t.Fatal(err)
	}

	type ev struct{ actor, status, reason string }
	events := func(task string) []ev {
		t.Helper()
		rows, err := db.Query(`SELECT actor_role, json_extract(data, '$.status'), COALESCE(json_extract(data, '$.reason'), '')
			FROM ade_task_events WHERE task_id = ? AND kind = 'status.set' ORDER BY rowid`, task)
		if err != nil {
			t.Fatal(err)
		}
		defer rows.Close()
		var out []ev
		for rows.Next() {
			var e ev
			if err := rows.Scan(&e.actor, &e.status, &e.reason); err != nil {
				t.Fatal(err)
			}
			out = append(out, e)
		}
		return out
	}
	for task, want := range map[string][]ev{
		"default": nil,
		"auto":    {{"kira", "In review", "migrated"}},
		"user":    {{"user", "Done", "migrated"}},
		"long":    {{"kira", "abcdefghijklmnopqrst", "migrated"}},
		"said":    {{"orchestrator", "In progress", ""}},
		"stale":   {{"orchestrator", "In review", ""}, {"user", "To do", "migrated"}},
	} {
		got := events(task)
		if len(got) != len(want) {
			t.Errorf("%s events = %v, want %v", task, got, want)
			continue
		}
		for i := range want {
			if got[i] != want[i] {
				t.Errorf("%s event %d = %v, want %v", task, i, got[i], want[i])
			}
		}
	}

	for _, table := range []string{"ade_task_statuses", "ade_task_status_defaults"} {
		var n int
		if err := db.QueryRow(`SELECT COUNT(*) FROM sqlite_master WHERE name = ?`, table).Scan(&n); err != nil || n != 0 {
			t.Errorf("%s still exists (%d, %v)", table, n, err)
		}
	}
	for _, col := range []string{"status_id", "status_by", "status_step"} {
		var n int
		if err := db.QueryRow(`SELECT COUNT(*) FROM pragma_table_info('ade_tasks') WHERE name = ?`, col).Scan(&n); err != nil || n != 0 {
			t.Errorf("ade_tasks.%s still exists (%d, %v)", col, n, err)
		}
	}
	var tasks int
	if err := db.QueryRow(`SELECT COUNT(*) FROM ade_tasks`).Scan(&tasks); err != nil || tasks != 6 {
		t.Errorf("tasks after the rebuild = %d, %v, want 6", tasks, err)
	}
	if rows, err := db.Query(`PRAGMA foreign_key_check`); err != nil {
		t.Fatal(err)
	} else {
		defer rows.Close()
		if rows.Next() {
			t.Error("foreign_key_check reports a violation")
		}
	}
}

// 0134 marks a task finished by the old engine (entry step "done") as done.
func TestMigration0134Done(t *testing.T) {
	db, err := sqlitex.Open(filepath.Join(t.TempDir(), "kira.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = db.Close() })
	all, err := migrations.All()
	if err != nil {
		t.Fatal(err)
	}
	if err := sqlitex.Migrate(db, migrationsBefore(all, 134)); err != nil {
		t.Fatal(err)
	}
	for _, q := range []string{
		`INSERT INTO ade_tasks (id, kind, color, created_at, entry_step_id) VALUES ('fin', 'task', 0, 1, 'done')`,
		`INSERT INTO ade_tasks (id, kind, color, created_at, entry_step_id) VALUES ('mid', 'task', 0, 1, 'build')`,
	} {
		if _, err := db.Exec(q); err != nil {
			t.Fatalf("%s: %v", q, err)
		}
	}
	if err := sqlitex.Migrate(db, all); err != nil {
		t.Fatal(err)
	}
	for id, want := range map[string]bool{"fin": true, "mid": false} {
		var done bool
		if err := db.QueryRow(`SELECT done_at IS NOT NULL FROM ade_tasks WHERE id = ?`, id).Scan(&done); err != nil || done != want {
			t.Errorf("%s done = %v, %v, want %v", id, done, err, want)
		}
	}
}
