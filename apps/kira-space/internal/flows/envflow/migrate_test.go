package envflow

import (
	"database/sql"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
)

// A v0.3.32 home: environment files in the api folder, their secrets under the api owner, the
// database rows the 0128 migration copied, a shared api sync mode. The first boot on v0.3.33 moves
// the files and secrets, binds the collections to the active environment and carries the sync
// state; a second boot changes nothing.
func TestEnvironmentsMigration(t *testing.T) {
	app := flowharness.New(t)
	apiDir := app.W.ApiFiles.Dir()
	envDir := app.W.EnvFiles.Dir()

	const staging = "name: Staging\ncolor: green\nvariables:\n" +
		"  - name: base_url\n    value: https://staging.example.com\n" +
		"  - name: token\n    secret: ${secret:staging.token}\n"
	write := func(dir, name, text string) {
		t.Helper()
		if err := os.MkdirAll(dir, 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(filepath.Join(dir, name), []byte(text), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	write(apiDir, "staging.environment.yaml", staging)
	write(apiDir, "dev.environment.yaml", "name: Dev\n")
	write(apiDir, "orders.collection.yaml", "name: Orders\nitems: []\n")
	write(apiDir, "pinned.collection.yaml", "name: Pinned\nenvironment: dev\nitems: []\n")
	syncDir := filepath.Join(app.ConfigDir(""), ".sync")
	write(syncDir, "sync.yaml", "modules:\n  api: shared\ndeactivated:\n  api:\n    - dev.environment.yaml\n")
	if err := app.W.ApiFiles.PutSecret("staging.token", "s3cr3t"); err != nil {
		t.Fatal(err)
	}

	app.RestartAfter(func(db *sql.DB) {
		t.Helper()
		for _, q := range []string{
			`INSERT INTO environments (id, name, stem, sort_order, is_active, created_at, updated_at) VALUES ('env-staging', 'Staging', 'staging', 0, 1, 1, 1)`,
			`INSERT INTO environment_variables (id, environment_id, name, sort_order, is_secret, secret_ref, created_at, updated_at) VALUES ('var-token', 'env-staging', 'token', 1, 1, 'staging.token', 1, 1)`,
			`INSERT INTO environment_variables (id, environment_id, name, sort_order, value, created_at, updated_at) VALUES ('var-base', 'env-staging', 'base_url', 0, 'https://staging.example.com', 1, 1)`,
			`INSERT INTO environment_variable_history (id, variable_id, recorded_at, value) VALUES ('hist-1', 'var-base', 1, 'https://old.example.com')`,
		} {
			if _, err := db.Exec(q); err != nil {
				t.Fatal(err)
			}
		}
	})

	names := func(dir, suffix string) []string {
		t.Helper()
		entries, err := os.ReadDir(dir)
		if err != nil {
			t.Fatal(err)
		}
		var out []string
		for _, e := range entries {
			if strings.HasSuffix(e.Name(), suffix) {
				out = append(out, e.Name())
			}
		}
		return out
	}
	read := func(path string) string {
		t.Helper()
		b, err := os.ReadFile(path)
		if err != nil {
			t.Fatal(err)
		}
		return string(b)
	}
	check := func(label string) {
		t.Helper()
		if got := names(apiDir, ".environment.yaml"); len(got) != 0 {
			t.Errorf("%s: api folder still holds %v", label, got)
		}
		if got := names(envDir, ".environment.yaml"); len(got) != 2 {
			t.Errorf("%s: environments folder holds %v, want staging and dev", label, got)
		}
		if got := read(filepath.Join(envDir, "staging.environment.yaml")); got != staging {
			t.Errorf("%s: staging file changed in the move:\n%s", label, got)
		}
		if got := read(filepath.Join(apiDir, "orders.collection.yaml")); !strings.Contains(got, "environment: active") {
			t.Errorf("%s: orders collection = %q, want it bound to the active environment", label, got)
		}
		if got := read(filepath.Join(apiDir, "pinned.collection.yaml")); !strings.Contains(got, "environment: dev") || strings.Contains(got, "active") {
			t.Errorf("%s: pinned collection = %q, want its own binding kept", label, got)
		}
		sync := read(filepath.Join(syncDir, "sync.yaml"))
		if !strings.Contains(sync, "environments: shared") || !strings.Contains(sync, "environments:\n    - dev.environment.yaml") {
			t.Errorf("%s: sync settings = %q, want the api mode and deactivated file under environments", label, sync)
		}
		envs, err := app.W.Environments.List()
		if err != nil || len(envs) != 2 {
			t.Fatalf("%s: environments = %+v (%v), want two", label, envs, err)
		}
		active := ""
		for _, e := range envs {
			if e.IsActive {
				active = e.ID
			}
		}
		if active != "env-staging" {
			t.Errorf("%s: active environment %q, want the migrated row env-staging", label, active)
		}
		rev := app.W.Variables.Reveal(bridge.VariablesRevealArgs{VariableID: "var-token", Confirmed: true})
		if rev.Outcome != "revealed" || rev.Value == nil || *rev.Value != "s3cr3t" {
			t.Errorf("%s: reveal = %+v, want the sealed secret readable under the environments owner", label, rev)
		}
		hist, err := app.W.Variables.History(bridge.VariablesHistoryArgs{VariableID: "var-base"})
		if err != nil || len(hist) != 1 || hist[0].Value != "https://old.example.com" {
			t.Errorf("%s: history = %+v (%v), want the kept entry", label, hist, err)
		}
		var left int
		if err := app.DB().QueryRow(`SELECT COUNT(*) FROM secret_values WHERE owner = 'api' AND name = 'staging.token'`).Scan(&left); err != nil || left != 0 {
			t.Errorf("%s: %d api-owned copies of the moved secret (%v), want none", label, left, err)
		}
	}
	check("first boot")
	app.Restart()
	check("second boot")
}
