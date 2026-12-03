package storage_test

import (
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/migrations"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// 0096 pins "deny" for installs that had rules, so requests no rule matches stay refused. An install
// without rules, or with an unreadable stored value, must not silently become ask.
func TestMigration0096APIDefault(t *testing.T) {
	cases := []struct {
		name  string
		seed  map[string]string
		wants string
	}{
		{"no rules leaf", nil, "ask"},
		{"empty list", map[string]string{"dbMcp.apiRules": `[]`}, "ask"},
		{"null", map[string]string{"dbMcp.apiRules": `null`}, "ask"},
		{"one rule", map[string]string{"dbMcp.apiRules": `[{"effect":"allow","hosts":["a.test"],"methods":["GET"]}]`}, "deny"},
		{"unparsable rules", map[string]string{"dbMcp.apiRules": `{"x":1}`}, "invalid"},
		{"existing default kept", map[string]string{
			"dbMcp.apiRules":   `[{"effect":"deny","hosts":["*"],"methods":["DELETE"]}]`,
			"dbMcp.apiDefault": `"ask"`,
		}, "ask"},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			db, err := sqlitex.Open(filepath.Join(t.TempDir(), "kira.db"))
			if err != nil {
				t.Fatal(err)
			}
			t.Cleanup(func() { _ = db.Close() })
			all, err := migrations.All()
			if err != nil {
				t.Fatal(err)
			}
			if err := sqlitex.Migrate(db, migrationsBefore(all, 96)); err != nil {
				t.Fatal(err)
			}
			for k, v := range c.seed {
				if _, err := db.Exec(`INSERT INTO settings (key, value) VALUES (?, ?)`, k, v); err != nil {
					t.Fatal(err)
				}
			}
			if err := sqlitex.Migrate(db, all); err != nil {
				t.Fatal(err)
			}
			got, err := (&repos.SettingsRepo{DB: db}).GetAll()
			if err != nil {
				t.Fatal(err)
			}
			if c.wants == "invalid" {
				if !got.DbMcp.ExecRulesInvalid {
					t.Error("unreadable rules must read as execRulesInvalid")
				}
				return
			}
			// Absent means the built-in curl default, ask. The old rules are rewritten by 0116 and the old leaf is gone.
			want := execcmd.Action(c.wants)
			if l, ok := got.DbMcp.ExecDefaults["curl"]; ok && l.Read != want {
				t.Errorf("curl default = %q, want %q", l.Read, want)
			} else if !ok && want != execcmd.Ask {
				t.Errorf("no curl default stored, want %q", want)
			}
		})
	}
}
