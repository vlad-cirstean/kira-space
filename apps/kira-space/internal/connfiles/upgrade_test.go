package connfiles_test

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/migrations"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

type oldRow struct {
	stem, yaml string
	file       connfiles.File
}

// upgraded seeds a database at the previous schema with rows as the old app left them, then runs
// the upgrade and the first load.
func upgraded(t *testing.T, rows []oldRow) (*connfiles.Loader, *repos.ConnectionsRepo, string) {
	t.Helper()
	home := t.TempDir()
	if err := config.EnsureLayoutAt(home); err != nil {
		t.Fatal(err)
	}
	all, err := migrations.All()
	if err != nil {
		t.Fatal(err)
	}
	var before []sqlitex.Migration
	for _, m := range all {
		if m.Version < 153 {
			before = append(before, m)
		}
	}
	old, err := sqlitex.Open(config.DbPathAt(home))
	if err != nil {
		t.Fatal(err)
	}
	if err := sqlitex.Migrate(old, before); err != nil {
		t.Fatal(err)
	}
	dir := filepath.Join(home, "connections")
	if err := os.MkdirAll(dir, 0o700); err != nil {
		t.Fatal(err)
	}
	for _, r := range rows {
		if err := os.WriteFile(filepath.Join(dir, r.stem+".yaml"), []byte(r.yaml), 0o600); err != nil {
			t.Fatal(err)
		}
		js, err := json.Marshal(r.file)
		if err != nil {
			t.Fatal(err)
		}
		f := r.file.Fields()
		var tables any
		if f.McpTables != nil {
			tables = `["shop.public.orders"]`
		}
		// The old app enabled MCP on these rows whatever masks they held.
		enabled := r.file.MCP != nil && r.file.MCP.Enabled
		if _, err := old.Exec(`INSERT INTO connections (id, name, kind, mode, color, stem, config_json, mcp_enabled,
			mcp_read_mode, mcp_write_mode, mcp_ddl_mode, mcp_masked_mode, mcp_tables_json, created_at, updated_at)
			VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, 1)`,
			r.stem, f.Name, f.Kind, f.Mode, f.Color, r.stem, string(js), enabled,
			f.McpReadMode, f.McpWriteMode, f.McpDdlMode, f.McpMaskedMode, tables); err != nil {
			t.Fatal(err)
		}
		for _, m := range r.file.Masks {
			if _, err := old.Exec(`INSERT INTO connection_mask_rules (id, connection_id, table_name, column_name, mask_kind,
				created_at, updated_at) VALUES (?, ?, '*', ?, ?, 1, 1)`, r.stem+"-"+m.Column, r.stem, m.Column, m.Kind); err != nil {
				t.Fatal(err)
			}
		}
	}
	if err := old.Close(); err != nil {
		t.Fatal(err)
	}

	db, err := storage.OpenAt(home)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = db.Close() })
	r, err := repos.New(db.DB)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = r.Close() })
	l, err := connfiles.New(connfiles.Options{
		DB: db.DB, Dir: dir,
		Secrets: &connfiles.Secrets{Store: secrets.NewStore(db.DB, secrets.New()), DB: db.DB},
	})
	if err != nil {
		t.Fatal(err)
	}
	l.Reload()
	return l, r.Connections, dir
}

func row(t *testing.T, r *repos.ConnectionsRepo, id string) model.ConnectionSummary {
	t.Helper()
	c, err := r.Get(id)
	if err != nil || c == nil {
		t.Fatalf("Get %s: %v %v", id, c, err)
	}
	return *c
}

func text(t *testing.T, dir, stem string) string {
	t.Helper()
	b, err := os.ReadFile(filepath.Join(dir, stem+".yaml"))
	if err != nil {
		t.Fatal(err)
	}
	return string(b)
}

func modes(c model.ConnectionSummary) string {
	return strings.Join([]string{c.McpReadMode, c.McpWriteMode, c.McpDdlMode, c.McpMaskedMode}, " ")
}

func pgFile(name string, mcp *connfiles.MCP) connfiles.File {
	return connfiles.File{Name: name, Kind: "postgres", Host: "localhost", Port: 5432, MCP: mcp}
}

const pgHead = "kind: postgres\nhost: localhost\nport: 5432\n"

func TestUpgradeTurnsOffQueriesOnRestrictedConnections(t *testing.T) {
	tables := []string{"shop.public.orders"}
	l, r, dir := upgraded(t, []oldRow{
		{stem: "listed", yaml: "name: listed\n" + pgHead + "mcp:\n  enabled: true\n  tables: [shop.public.orders]\n",
			file: pgFile("listed", &connfiles.MCP{Enabled: true, Tables: &tables})},
		{stem: "open", yaml: "name: open\n" + pgHead + "mcp:\n  enabled: true\n",
			file: pgFile("open", &connfiles.MCP{Enabled: true})},
		{stem: "broken", yaml: "name: broken\nkind: [\n",
			file: pgFile("broken", &connfiles.MCP{Enabled: true, Tables: &tables})},
	})

	got := row(t, r, "listed")
	if modes(got) != "deny deny deny allow" || !got.McpQueriesHeld {
		t.Fatalf("listed: %s held=%v", modes(got), got.McpQueriesHeld)
	}
	if body := text(t, dir, "listed"); !strings.Contains(body, "read: deny") || !strings.Contains(body, "masked: allow") {
		t.Fatalf("listed file not rewritten:\n%s", body)
	}
	if got := row(t, r, "open"); modes(got) != "allow prompt deny inherit" || got.McpQueriesHeld {
		t.Fatalf("open: %s held=%v", modes(got), got.McpQueriesHeld)
	}

	// A broken file waits with its row closed, and is rewritten once it parses again.
	if got := row(t, r, "broken"); got.McpReadMode != "deny" || !got.McpQueriesHeld {
		t.Fatalf("broken: %s held=%v", modes(got), got.McpQueriesHeld)
	}
	// Keep closed cannot reach the file yet, so it says so instead of claiming success.
	if err := l.DismissHold("broken"); err == nil {
		t.Fatal("broken: keep closed reported success")
	}
	fixed := "name: broken\n" + pgHead + "mcp:\n  enabled: true\n  read: allow\n  tables: [shop.public.orders]\n"
	if err := os.WriteFile(filepath.Join(dir, "broken.yaml"), []byte(fixed), 0o600); err != nil {
		t.Fatal(err)
	}
	l.Reload()
	if got := row(t, r, "broken"); got.McpReadMode != "deny" || got.McpWriteMode != "deny" {
		t.Fatalf("broken after fix: %s", modes(got))
	}
	if body := text(t, dir, "broken"); !strings.Contains(body, "read: deny") {
		t.Fatalf("broken file not rewritten:\n%s", body)
	}

	// The user turns a mode back on: honoured, and the notice ends.
	if err := l.Patch("listed", configfs.NodeSet{Path: []string{"mcp", "read"}, Value: "prompt"}); err != nil {
		t.Fatal(err)
	}
	l.Reload()
	if got := row(t, r, "listed"); got.McpReadMode != "prompt" || got.McpQueriesHeld {
		t.Fatalf("listed after re-enable: %s held=%v", modes(got), got.McpQueriesHeld)
	}
}

// Browse keeps what it inherited from read, except on MongoDB with mask rules.
func TestUpgradeMongoBrowseAccess(t *testing.T) {
	tables := []string{"shop.users"}
	listed := connfiles.File{Name: "listed", Kind: "mongodb", Host: "localhost", Port: 27017,
		MCP: &connfiles.MCP{Enabled: true, Tables: &tables}}
	masked := connfiles.File{Name: "masked", Kind: "mongodb", Host: "localhost", Port: 27017,
		MCP: &connfiles.MCP{Enabled: true}, Masks: []connfiles.Mask{{Column: "email", Kind: "email"}}}
	const head = "kind: mongodb\nhost: localhost\nport: 27017\nmcp:\n  enabled: true\n"
	_, r, dir := upgraded(t, []oldRow{
		{stem: "listed", file: listed, yaml: "name: listed\n" + head + "  tables: [shop.users]\n"},
		{stem: "masked", file: masked, yaml: "name: masked\n" + head + "masks:\n  - column: email\n    kind: email\n"},
	})
	if got := row(t, r, "listed"); modes(got) != "deny deny deny allow" {
		t.Fatalf("listed: %s", modes(got))
	}
	if got := row(t, r, "masked"); modes(got) != "deny deny deny inherit" {
		t.Fatalf("masked: %s", modes(got))
	}
	if strings.Contains(text(t, dir, "masked"), "masked:") {
		t.Fatal("masked browse was written on MongoDB with mask rules")
	}
}

func TestUpgradeHoldsConnectionsWithoutMasking(t *testing.T) {
	file := connfiles.File{Name: "cache", Kind: "redis", Host: "localhost", Port: 6379,
		MCP: &connfiles.MCP{Enabled: true}, Masks: []connfiles.Mask{{Column: "email", Kind: "email"}}}
	l, r, dir := upgraded(t, []oldRow{{stem: "cache", file: file,
		yaml: "name: cache\nkind: redis\nhost: localhost\nport: 6379\nmcp:\n  enabled: true\nmasks:\n  - column: email\n    kind: email\n"}})

	if got := row(t, r, "cache"); got.McpEnabled || !got.McpHeld {
		t.Fatalf("enabled=%v held=%v", got.McpEnabled, got.McpHeld)
	}
	if !strings.Contains(text(t, dir, "cache"), "enabled: true") {
		t.Fatal("a held connection's file was rewritten")
	}
	if err := l.DismissHold("cache"); err != nil {
		t.Fatal(err)
	}
	if got := row(t, r, "cache"); got.McpEnabled || got.McpHeld {
		t.Fatalf("after keep off: enabled=%v held=%v", got.McpEnabled, got.McpHeld)
	}
}
