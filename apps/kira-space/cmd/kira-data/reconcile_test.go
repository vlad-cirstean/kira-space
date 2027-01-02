package main

import (
	"database/sql"
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/datastore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
)

// The core collects its live ids while the block serves, so an id made in that time is not in them.
func TestReconcileDropsOnlyWhatStartFound(t *testing.T) {
	home := t.TempDir()
	db, err := datastore.Open(home)
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = db.Close() }()
	seed := func(id string) {
		execSQL(t, db, `INSERT INTO api_response_history (id, tab_id, sent_at, status, elapsed_ms, body_bytes,
			stored_bytes, method, url, status_text, snapshot_json)
			VALUES ('`+id+`', 'tab-`+id+`', 1, 200, 1, 0, 0, 'GET', 'u', 'OK', '{}')`)
		execSQL(t, db, `INSERT INTO ade_db_audit (id, task_id, kind, started_ms, session_id, step_id, run_id, status)
			VALUES ('`+id+`', 'task-`+id+`', 'call', 1, 's', 'p', 'r', 'ok')`)
	}
	seed("gone")
	seed("kept")

	r := start(t, realBlockMode, false)
	if err := r.startHome(keyed(home)); err != nil {
		t.Fatalf("Start: %v\n%s", err, r.stderr)
	}
	seed("later")
	refs := door.LiveRefs{TabIDs: []string{"tab-kept"}, TaskIDs: []string{"task-kept"}}
	if err := r.call("DoorLife.Reconcile", nil, refs); err != nil {
		t.Fatalf("Reconcile: %v\n%s", err, r.stderr)
	}
	for _, table := range []string{"api_response_history", "ade_db_audit"} {
		if got := rowIDs(t, db, table); !slices.Equal(got, []string{"kept", "later"}) {
			t.Errorf("%s holds %v, want kept and later", table, got)
		}
	}
}

func rowIDs(t *testing.T, db *sql.DB, table string) []string {
	t.Helper()
	rows, err := db.Query("SELECT id FROM " + table + " ORDER BY id")
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = rows.Close() }()
	var out []string
	for rows.Next() {
		var id string
		if err := rows.Scan(&id); err != nil {
			t.Fatal(err)
		}
		out = append(out, id)
	}
	if err := rows.Err(); err != nil {
		t.Fatal(err)
	}
	return out
}
