package storage_test

import (
	"encoding/json"
	"path/filepath"
	"reflect"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/migrations"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// 0116 folds API rules, the API default and per-cluster exec levels into dbMcp.execRules and execDefaults.
// Anything unreadable must read as invalid, which refuses every exec decision.
func TestMigration0116ExecRules(t *testing.T) {
	any := []string{"*"}
	type cluster struct{ ctx, read, write, destructive string }
	cases := []struct {
		name         string
		seed         map[string]string
		clusters     []cluster
		wantRules    []execrules.Rule
		wantDefaults map[string]execcmd.Levels
		wantInvalid  bool
	}{
		{name: "no data", wantRules: []execrules.Rule{}, wantDefaults: map[string]execcmd.Levels{}},
		{
			name: "api allow rule and default deny",
			seed: map[string]string{
				"dbMcp.apiRules":   `[{"effect":"allow","hosts":["a.test"],"methods":["GET","POST"]}]`,
				"dbMcp.apiDefault": `"deny"`,
			},
			wantRules:    []execrules.Rule{{Action: "allow", Tool: "curl", Verbs: []string{"GET", "POST"}, Targets: []string{"a.test"}, Effects: any}},
			wantDefaults: map[string]execcmd.Levels{"curl": {Read: "deny", Write: "deny", Destructive: "deny"}},
		},
		{name: "unreadable rules", seed: map[string]string{"dbMcp.apiRules": `{"x":1}`}, wantInvalid: true},
		{name: "bad rule element", seed: map[string]string{"dbMcp.apiRules": `["x"]`}, wantInvalid: true},
		{name: "null rules", seed: map[string]string{"dbMcp.apiRules": `null`}, wantRules: []execrules.Rule{}, wantDefaults: map[string]execcmd.Levels{}},
		{
			name:         "invalid default string",
			seed:         map[string]string{"dbMcp.apiDefault": `"bogus"`},
			wantRules:    []execrules.Rule{},
			wantDefaults: map[string]execcmd.Levels{"curl": {Read: "deny", Write: "deny", Destructive: "deny"}},
		},
		{name: "cluster at default levels", clusters: []cluster{{"c1", "allow", "prompt", "prompt"}}, wantRules: []execrules.Rule{}, wantDefaults: map[string]execcmd.Levels{}},
		{
			name:     "two clusters non-default",
			clusters: []cluster{{"c1", "prompt", "allow", "deny"}, {"c2", "allow", "allow", "deny"}},
			wantRules: []execrules.Rule{
				{Action: "ask", Tool: "kubectl", Verbs: any, Targets: []string{"c1"}, Effects: []string{"read"}},
				{Action: "allow", Tool: "kubectl", Verbs: any, Targets: []string{"c1", "c2"}, Effects: []string{"write"}},
				{Action: "deny", Tool: "kubectl", Verbs: any, Targets: []string{"c1", "c2"}, Effects: []string{"destructive"}},
			},
			wantDefaults: map[string]execcmd.Levels{},
		},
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
			if err := sqlitex.Migrate(db, migrationsBefore(all, 116)); err != nil {
				t.Fatal(err)
			}
			for k, v := range c.seed {
				if _, err := db.Exec(`INSERT INTO settings (key, value) VALUES (?, ?)`, k, v); err != nil {
					t.Fatal(err)
				}
			}
			for i, cl := range c.clusters {
				if _, err := db.Exec(`INSERT INTO kube_clusters (id, created_at, last_seen_at, context, server, mcp_exec_read, mcp_exec_write, mcp_exec_destructive)
					VALUES (?, 1, 1, ?, ?, ?, ?, ?)`, "k"+string(rune('0'+i)), cl.ctx, "https://"+cl.ctx+".test", cl.read, cl.write, cl.destructive); err != nil {
					t.Fatal(err)
				}
			}
			if err := sqlitex.Migrate(db, migrationsBefore(all, 117)); err != nil {
				t.Fatal(err)
			}
			got, err := (&repos.SettingsRepo{DB: db}).GetAll()
			if err != nil {
				t.Fatal(err)
			}
			if got.DbMcp.ExecRulesInvalid != c.wantInvalid {
				t.Fatalf("execRulesInvalid = %v, want %v", got.DbMcp.ExecRulesInvalid, c.wantInvalid)
			}
			if c.wantInvalid {
				return
			}
			if !reflect.DeepEqual(got.DbMcp.ExecRules, c.wantRules) {
				a, _ := json.Marshal(got.DbMcp.ExecRules)
				b, _ := json.Marshal(c.wantRules)
				t.Errorf("rules = %s, want %s", a, b)
			}
			if !reflect.DeepEqual(got.DbMcp.ExecDefaults, c.wantDefaults) {
				t.Errorf("defaults = %+v, want %+v", got.DbMcp.ExecDefaults, c.wantDefaults)
			}
			var n int
			if err := db.QueryRow(`SELECT count(*) FROM settings WHERE key IN ('dbMcp.apiRules', 'dbMcp.apiDefault')`).Scan(&n); err != nil || n != 0 {
				t.Errorf("old leaves left: %d, %v", n, err)
			}
			if _, err := db.Exec(`SELECT mcp_exec_read FROM kube_clusters`); err == nil {
				t.Error("mcp_exec_read column still exists")
			}
		})
	}
}
