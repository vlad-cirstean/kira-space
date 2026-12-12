package storage_test

import (
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/migrations"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// 0128 moves environments, their variables and history into their own tables under the same ids,
// leaves collection rows in api_variables and renames the last-valid folder.
func TestMigration0128Environments(t *testing.T) {
	db, err := sqlitex.Open(filepath.Join(t.TempDir(), "kira.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = db.Close() })
	all, err := migrations.All()
	if err != nil {
		t.Fatal(err)
	}
	if err := sqlitex.Migrate(db, migrationsBefore(all, 128)); err != nil {
		t.Fatal(err)
	}
	for _, q := range []string{
		`INSERT INTO api_collections (id, name, sort_order, created_at, updated_at) VALUES ('c1', 'Orders', 0, 1, 1)`,
		`INSERT INTO api_environments (id, name, sort_order, is_active, color, stem, created_at, updated_at, description) VALUES ('e1', 'Staging', 0, 1, 'green', 'staging', 1, 1, 'shared')`,
		`INSERT INTO api_variables (id, collection_id, name, sort_order, value, created_at, updated_at) VALUES ('vc', 'c1', 'host', 0, 'h', 1, 1)`,
		`INSERT INTO api_variables (id, environment_id, name, sort_order, value, created_at, updated_at) VALUES ('ve', 'e1', 'base', 0, 'b', 1, 1)`,
		`INSERT INTO api_variables (id, environment_id, name, sort_order, is_secret, secret_ref, created_at, updated_at) VALUES ('vs', 'e1', 'token', 1, 1, 'staging.token', 1, 1)`,
		`INSERT INTO api_variable_history (id, variable_id, recorded_at, value) VALUES ('hc', 'vc', 1, 'old-host')`,
		`INSERT INTO api_variable_history (id, variable_id, recorded_at, value) VALUES ('he', 've', 1, 'old-base')`,
		`INSERT INTO config_last_valid (folder, file, value_json, recorded_at) VALUES ('api-environments', 'staging.environment.yaml', '{}', 1)`,
	} {
		if _, err := db.Exec(q); err != nil {
			t.Fatalf("%s: %v", q, err)
		}
	}
	if err := sqlitex.Migrate(db, all); err != nil {
		t.Fatal(err)
	}

	count := func(q string) int {
		t.Helper()
		var n int
		if err := db.QueryRow(q).Scan(&n); err != nil {
			t.Fatalf("%s: %v", q, err)
		}
		return n
	}
	for q, want := range map[string]int{
		`SELECT COUNT(*) FROM environments WHERE id = 'e1' AND is_active = 1 AND stem = 'staging' AND color = 'green' AND description = 'shared'`: 1,
		`SELECT COUNT(*) FROM environment_variables WHERE environment_id = 'e1'`:                                                                  2,
		`SELECT COUNT(*) FROM environment_variables WHERE id = 'vs' AND is_secret = 1 AND secret_ref = 'staging.token'`:                           1,
		`SELECT COUNT(*) FROM environment_variable_history WHERE id = 'he' AND variable_id = 've' AND value = 'old-base'`:                         1,
		`SELECT COUNT(*) FROM api_variables`:                                       1,
		`SELECT COUNT(*) FROM api_variable_history WHERE id = 'hc'`:                1,
		`SELECT COUNT(*) FROM api_variable_history WHERE id = 'he'`:                0,
		`SELECT COUNT(*) FROM config_last_valid WHERE folder = 'environments'`:     1,
		`SELECT COUNT(*) FROM config_last_valid WHERE folder = 'api-environments'`: 0,
	} {
		if got := count(q); got != want {
			t.Errorf("%s = %d, want %d", q, got, want)
		}
	}
}

// 0131 turns every orchestrator task into a plain task; children keep their parent.
func TestMigration0131OneTaskKind(t *testing.T) {
	db, err := sqlitex.Open(filepath.Join(t.TempDir(), "kira.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = db.Close() })
	all, err := migrations.All()
	if err != nil {
		t.Fatal(err)
	}
	if err := sqlitex.Migrate(db, migrationsBefore(all, 131)); err != nil {
		t.Fatal(err)
	}
	for _, q := range []string{
		`INSERT INTO ade_tasks (id, kind, color, created_at) VALUES ('p', 'orchestrator', 0, 1)`,
		`INSERT INTO ade_tasks (id, kind, color, created_at, parent_id) VALUES ('c', 'task', 0, 1, 'p')`,
		`INSERT INTO ade_tasks (id, kind, color, created_at) VALUES ('r', 'review', 0, 1)`,
	} {
		if _, err := db.Exec(q); err != nil {
			t.Fatalf("%s: %v", q, err)
		}
	}
	if err := sqlitex.Migrate(db, all); err != nil {
		t.Fatal(err)
	}
	rows, err := db.Query(`SELECT id, kind, COALESCE(parent_id, '') FROM ade_tasks ORDER BY id`)
	if err != nil {
		t.Fatal(err)
	}
	defer rows.Close()
	got := map[string][2]string{}
	for rows.Next() {
		var id, kind, parent string
		if err := rows.Scan(&id, &kind, &parent); err != nil {
			t.Fatal(err)
		}
		got[id] = [2]string{kind, parent}
	}
	want := map[string][2]string{"p": {"task", ""}, "c": {"task", "p"}, "r": {"review", ""}}
	for id, w := range want {
		if got[id] != w {
			t.Errorf("task %s = %v, want %v", id, got[id], w)
		}
	}
}
