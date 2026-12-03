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

// 0117 turns kube clusters and the api settings into exec rules and exec settings, then drops the table.
// Exposed allow-read clusters get an allow rule, unexposed ones a deny rule, stored rules are kept in order,
// and unreadable stored rules stay unreadable.
func TestMigration0117DropKubeAPI(t *testing.T) {
	any := []string{"*"}
	type cluster struct {
		ctx      string
		enabled  int
		approval string
		review   string
	}
	deny := func(c string) execrules.Rule {
		return execrules.Rule{Action: "deny", Tool: "kubectl", Verbs: any, Targets: []string{c}, Effects: any}
	}
	allowRead := func(c string) execrules.Rule {
		return execrules.Rule{Action: "allow", Tool: "kubectl", Verbs: any, Targets: []string{c}, Effects: []string{"read"}}
	}
	existing := execrules.Rule{Action: "ask", Tool: "kubectl", Verbs: any, Targets: []string{"old"}, Effects: []string{"write"}}
	cases := []struct {
		name         string
		seed         map[string]string
		clusters     []cluster
		wantRules    []execrules.Rule
		wantInvalid  bool
		wantDefaults map[string]execcmd.Levels
		wantReview   map[string]execcmd.ReviewClasses
	}{
		{name: "nothing stored", wantRules: []execrules.Rule{}, wantDefaults: map[string]execcmd.Levels{}, wantReview: map[string]execcmd.ReviewClasses{}},
		{
			name: "clusters become rules", clusters: []cluster{
				{"b-off", 0, "prompt", "inherit"}, {"a-allow", 1, "allow", "inherit"}, {"prompt", 1, "prompt", "inherit"}, {"a-off", 0, "allow", "inherit"},
			},
			wantRules:    []execrules.Rule{deny("a-off"), deny("b-off"), allowRead("a-allow")},
			wantDefaults: map[string]execcmd.Levels{}, wantReview: map[string]execcmd.ReviewClasses{},
		},
		{
			name:         "stored rules stay first",
			seed:         map[string]string{"dbMcp.execRules": `[{"action":"ask","tool":"kubectl","verbs":["*"],"targets":["old"],"effects":["write"]}]`},
			clusters:     []cluster{{"c1", 1, "allow", "inherit"}},
			wantRules:    []execrules.Rule{existing, allowRead("c1")},
			wantDefaults: map[string]execcmd.Levels{}, wantReview: map[string]execcmd.ReviewClasses{},
		},
		{
			name: "unreadable stored rules stay unreadable", seed: map[string]string{"dbMcp.execRules": `"unreadable"`},
			clusters: []cluster{{"c1", 0, "prompt", "inherit"}}, wantInvalid: true,
		},
		{
			name:         "kube review setting and cluster review",
			seed:         map[string]string{"dbMcp.kubeReviewResponses": `true`},
			wantRules:    []execrules.Rule{},
			wantDefaults: map[string]execcmd.Levels{},
			wantReview:   map[string]execcmd.ReviewClasses{"kubectl": {Read: true}},
		},
		{
			name:         "one cluster reviews",
			clusters:     []cluster{{"c1", 1, "prompt", "review"}},
			wantRules:    []execrules.Rule{},
			wantDefaults: map[string]execcmd.Levels{},
			wantReview:   map[string]execcmd.ReviewClasses{"kubectl": {Read: true}},
		},
		{
			name: "api review merges into stored review",
			seed: map[string]string{
				"dbMcp.apiReviewResponses": `true`,
				"dbMcp.execReview":         `{"kubectl":{"read":false,"write":true,"destructive":false}}`,
			},
			wantRules:    []execrules.Rule{},
			wantDefaults: map[string]execcmd.Levels{},
			wantReview: map[string]execcmd.ReviewClasses{
				"kubectl": {Write: true}, "curl": {Read: true, Write: true, Destructive: true},
			},
		},
		{
			name: "never ask keeps denies", seed: map[string]string{
				"dbMcp.apiApproval":  `"never"`,
				"dbMcp.execDefaults": `{"curl":{"read":"ask","write":"deny","destructive":"ask"},"docker":{"read":"allow","write":"ask","destructive":"ask"}}`,
			},
			wantRules: []execrules.Rule{}, wantReview: map[string]execcmd.ReviewClasses{},
			wantDefaults: map[string]execcmd.Levels{
				"curl":   {Read: "allow", Write: "deny", Destructive: "allow"},
				"docker": {Read: "allow", Write: "ask", Destructive: "ask"},
			},
		},
		{
			name: "never ask without stored defaults", seed: map[string]string{"dbMcp.apiApproval": `"never"`},
			wantRules: []execrules.Rule{}, wantReview: map[string]execcmd.ReviewClasses{},
			wantDefaults: map[string]execcmd.Levels{"curl": {Read: "allow", Write: "allow", Destructive: "allow"}},
		},
		{
			name:         "always ask changes nothing",
			seed:         map[string]string{"dbMcp.apiApproval": `"always"`, "dbMcp.apiRequests": `false`},
			wantRules:    []execrules.Rule{},
			wantDefaults: map[string]execcmd.Levels{}, wantReview: map[string]execcmd.ReviewClasses{},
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
			if err := sqlitex.Migrate(db, migrationsBefore(all, 117)); err != nil {
				t.Fatal(err)
			}
			seed := map[string]string{"dbMcp.apiScripts": `true`}
			for k, v := range c.seed {
				seed[k] = v
			}
			for k, v := range seed {
				if _, err := db.Exec(`INSERT INTO settings (key, value) VALUES (?, ?)`, k, v); err != nil {
					t.Fatal(err)
				}
			}
			for i, cl := range c.clusters {
				if _, err := db.Exec(`INSERT INTO kube_clusters (id, created_at, last_seen_at, context, server, mcp_enabled, mcp_approval, mcp_review)
					VALUES (?, 1, 1, ?, ?, ?, ?, ?)`, "k"+string(rune('0'+i)), cl.ctx, "https://"+cl.ctx+".test", cl.enabled, cl.approval, cl.review); err != nil {
					t.Fatal(err)
				}
			}
			if _, err := db.Exec(`INSERT INTO op_log (id, started_ms, category, kind, status, module, trigger_, source, subject, repo_root, repo_name, task_id, parent_id)
				VALUES ('o1', 1, 'x', 'kubernetes', 'ok', 'm', 't', 'mcp', 's', '', '', '', '')`); err != nil {
				t.Fatal(err)
			}
			if err := sqlitex.Migrate(db, all); err != nil {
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
			if !reflect.DeepEqual(got.DbMcp.ExecReview, c.wantReview) {
				t.Errorf("review = %+v, want %+v", got.DbMcp.ExecReview, c.wantReview)
			}
			var n int
			if err := db.QueryRow(`SELECT count(*) FROM settings WHERE key IN ('dbMcp.apiScripts', 'dbMcp.apiRequests', 'dbMcp.apiApproval', 'dbMcp.apiReviewResponses', 'dbMcp.kubeReviewResponses')`).Scan(&n); err != nil || n != 0 {
				t.Errorf("old leaves left: %d, %v", n, err)
			}
			var scripts string
			if err := db.QueryRow(`SELECT value FROM settings WHERE key = 'dbMcp.scripts'`).Scan(&scripts); err != nil || scripts != "true" {
				t.Errorf("dbMcp.scripts = %q, %v, want the renamed apiScripts", scripts, err)
			}
			var kind string
			if err := db.QueryRow(`SELECT kind FROM op_log WHERE id = 'o1'`).Scan(&kind); err != nil || kind != "exec" {
				t.Errorf("op kind = %q, %v, want exec", kind, err)
			}
			if _, err := db.Exec(`SELECT 1 FROM kube_clusters`); err == nil {
				t.Error("kube_clusters still exists")
			}
		})
	}
}
