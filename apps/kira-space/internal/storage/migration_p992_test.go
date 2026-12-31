package storage_test

import (
	"database/sql"
	"maps"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/migrations"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// The task status step rewrites the owner's event log by hand-written SQL.
func TestTaskStatusMigration(t *testing.T) {
	all, err := migrations.All()
	if err != nil {
		t.Fatal(err)
	}
	before := 0
	for before < len(all) && all[before].Version <= 153 {
		before++
	}
	db, err := sql.Open("sqlite", filepath.Join(t.TempDir(), "kira.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = db.Close() })
	if err := sqlitex.Migrate(db, all[:before]); err != nil {
		t.Fatal(err)
	}

	const long = "the payments team to confirm the rounding rules"
	for i, e := range []struct{ task, kind, role, data string }{
		{"a", "waiting.set", "orchestrator", `{"waitingOn":"review"}`},
		{"a", "waiting.set", "step", `{"waitingOn":"CI"}`},
		{"b", "status.set", "orchestrator", `{"status":"reviewing","waitingOn":"vendor"}`},
		{"c", "waiting.set", "user", `{"waitingOn":"` + long + `"}`},
		{"d", "waiting.set", "user", `{"waitingOn":"legal"}`},
		{"d", "status.set", "orchestrator", `{"status":"old words"}`},
		{"e", "waiting.set", "step", `{"waitingOn":"CI"}`},
	} {
		if _, err := db.Exec(`INSERT INTO ade_task_events (id, task_id, at, kind, actor_role, data) VALUES (?, ?, ?, ?, ?, ?)`,
			i+1, e.task, i, e.kind, e.role, e.data); err != nil {
			t.Fatal(err)
		}
	}
	if err := sqlitex.Migrate(db, all); err != nil {
		t.Fatal(err)
	}

	r, err := repos.New(db)
	if err != nil {
		t.Fatal(err)
	}
	got, err := r.AdeTasks.LatestStatuses([]string{"a", "b", "c", "d", "e"})
	if err != nil {
		t.Fatal(err)
	}
	want := map[string]string{"a": "review", "b": "vendor", "c": long, "d": ""}
	if !maps.Equal(got, want) {
		t.Fatalf("statuses = %v, want %v", got, want)
	}
	var words string
	if err := db.QueryRow(`SELECT json_extract(data, '$.status') FROM ade_task_events WHERE id = '6'`).Scan(&words); err != nil || words != "old words" {
		t.Fatalf("old status words = %q (%v), want them kept", words, err)
	}
}
