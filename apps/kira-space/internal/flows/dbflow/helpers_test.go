package dbflow

import (
	"context"
	"database/sql"
	"encoding/json"
	"net/url"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wirestream"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	_ "modernc.org/sqlite"
)

var (
	ctx = context.Background()
)

// newSQLiteFile creates a database with a users table (3 rows) and a view.
func newSQLiteFile(t *testing.T) string {
	t.Helper()
	path := filepath.Join(t.TempDir(), "fixture.db")
	db, err := sql.Open("sqlite", path)
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	for _, stmt := range []string{
		"create table users (id integer primary key, name text not null, email text)",
		"insert into users (name, email) values ('ada', 'ada@example.com'), ('bob', 'bob@example.com'), ('cy', null)",
		"create view named_users as select id, name from users",
	} {
		if _, err := db.Exec(stmt); err != nil {
			t.Fatalf("%s: %v", stmt, err)
		}
	}
	return path
}

// sqliteApp starts an app on a SQLite file seeded with stmts and connects it. New runs before
// TempDir, so the file is removed before the app stops.
func sqliteApp(t *testing.T, name string, stmts ...string) (*wireapp.App, model.ConnectionSummary, string) {
	t.Helper()
	app := wireapp.New(t)
	path := filepath.Join(t.TempDir(), name+".db")
	sqliteExec(t, path, stmts...)
	conn := createConn(t, app, sqliteInput(name, path))
	connect(t, app, conn.ID)
	return app, conn, path
}

func sqliteInput(name, path string) connections.Input {
	return connections.Input{ConnectionFields: model.ConnectionFields{
		Name: name, Kind: "sqlite", Color: "blue", Mode: "fields", Database: new(path),
		Options: map[string]any{}, McpReadMode: "deny", McpWriteMode: "deny", McpDdlMode: "deny",
	}}
}

func createConn(t *testing.T, app *wireapp.App, in connections.Input) model.ConnectionSummary {
	t.Helper()
	c, err := app.W.Connections.Create(in)
	if err != nil {
		t.Fatalf("Connections.Create: %v", err)
	}
	return c
}

func connect(t *testing.T, app *wireapp.App, id string) model.ConnectionState {
	t.Helper()
	st, err := app.W.Connections.Connect(bridge.ConnectionsIDArgs{ID: id})
	if err != nil {
		t.Fatalf("Connect: %v", err)
	}
	return st
}

func execute(t *testing.T, app *wireapp.App, connID string, stmts ...string) []wirestream.DataPage {
	t.Helper()
	pages, err := app.DataStream(t).Execute(connID, "", stmts...)
	if err != nil {
		t.Fatalf("Execute %v: %v", stmts, err)
	}
	return pages
}

// The console page caps and the cell cap of the app.
const (
	consoleCapRows  = 10_000
	consoleCapBytes = 56 << 20
	maxCellBytes    = 64 << 10
)

// opRunning reports whether the operation has started.
func opRunning(t *testing.T, app *wireapp.App, opID string) bool {
	t.Helper()
	res, err := app.Test.Operations(ctx, testseam.OperationsArgs{})
	if err != nil {
		t.Fatalf("Test.Operations: %v", err)
	}
	return slices.ContainsFunc(res.Running, func(o testseam.Operation) bool { return o.OpID == opID })
}

// mutateWire is the request a contract records for ops, its operation id fixed.
func mutateWire(connID, path string, ops []model.MutationRowOp) adapterhost.MutateRequestWire {
	return adapterhost.MutateRequestWire{OpID: "<op>", ConnectionID: connID, Path: path, Ops: ops}
}

// nodePath encodes kind, name pairs as a tree path, names escaped as encodeURIComponent does.
func nodePath(kindName ...string) string {
	unescape := strings.NewReplacer("+", "%20", "%21", "!", "%27", "'", "%28", "(", "%29", ")", "%2A", "*")
	var parts []string
	for i := 0; i+1 < len(kindName); i += 2 {
		parts = append(parts, kindName[i]+":"+unescape.Replace(url.QueryEscape(kindName[i+1])))
	}
	return strings.Join(parts, "/")
}

// formValue decodes the untyped value of a form result.
func formValue[T any](t *testing.T, v any) (out T, ok bool) {
	t.Helper()
	if v == nil {
		return out, false
	}
	raw, err := json.Marshal(v)
	if err == nil {
		err = json.Unmarshal(raw, &out)
	}
	if err != nil {
		t.Fatalf("decode form value %v: %v", v, err)
	}
	return out, true
}

// dropSecret removes a connection secret from the store of the stopped app: no call of the app
// does.
func dropSecret(t *testing.T, app *wireapp.App, name string) {
	t.Helper()
	app.RestartAfter(func(db *sql.DB) {
		res, err := db.Exec("delete from secret_values where owner = 'connections' and name = ?", name)
		if err != nil {
			t.Fatalf("delete secret %s: %v", name, err)
		}
		if n, err := res.RowsAffected(); err != nil || n != 1 {
			t.Fatalf("delete secret %s removed %d rows (%v), want 1", name, n, err)
		}
	})
}
