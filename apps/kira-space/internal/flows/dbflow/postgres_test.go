package dbflow

import (
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/testsupport"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

// startPostgres runs a throwaway Postgres on a random port, which the journey seeds through the
// app.
func startPostgres(t *testing.T) connections.Input {
	t.Helper()
	rig.RequireDocker(t)
	const pass, dbName = "flowpass", "flowdb"
	host, port := testsupport.RunPostgres(t, pass, dbName)
	return connections.Input{ConnectionFields: model.ConnectionFields{
		Name: "flow pg", Kind: "postgres", Color: "indigo", Mode: "fields",
		Host: new(host), Port: new(port), Database: new(dbName), Username: new("postgres"),
		Options: map[string]any{"sslmode": "disable"}, McpReadMode: "deny", McpWriteMode: "deny", McpDdlMode: "deny",
	}, Password: new(pass)}
}

func TestPostgresJourney(t *testing.T) {
	flowtest.Complete(t)
	in := startPostgres(t)
	app := wireapp.New(t)
	seed := createConn(t, app, in)
	if st := connect(t, app, seed.ID); st.Status != "connected" {
		t.Fatalf("seed connect = %+v", st)
	}
	execute(t, app, seed.ID,
		"create table users (id serial primary key, name text not null, email text)",
		"insert into users (name, email) values ('ada', 'ada@example.com'), ('bob', 'bob@example.com'), ('cy', null)",
		"create view named_users as select id, name from users")
	if err := app.W.Connections.Delete(bridge.ConnectionsIDArgs{ID: seed.ID}); err != nil {
		t.Fatal(err)
	}
	bad := in
	bad.Port = new(1)
	j := &journey{t: t, app: app, input: in, table: "users", readSQL: "select id, name, email from users order by id", rows: 3, bad: &bad}
	j.run()
}

// Contract paste-credentials: tests/ui/connection-paste-credentials.spec.ts "Update credentials
// with a password only reconnects a live connection" answers connects with these states.
func TestPostgresUpdateCredentials(t *testing.T) {
	flowtest.Complete(t)
	in := startPostgres(t)
	app := wireapp.New(t)
	stale := in
	stale.Password = new("stale-password")
	conn := createConn(t, app, stale)
	st, err := app.W.Connections.Connect(bridge.ConnectionsIDArgs{ID: conn.ID})
	if err == nil && st.Status != "error" {
		t.Fatalf("connect with a stale password = %+v, want an error", st)
	}

	if err := app.W.Connections.UpdateCredentials(bridge.ConnectionsCredentialsArgs{ID: conn.ID, Password: in.Password}); err != nil {
		t.Fatal(err)
	}
	fixed := connect(t, app, conn.ID)
	if fixed.Status != "connected" {
		t.Fatalf("connect after UpdateCredentials = %+v, want connected", fixed)
	}
	app.Contract(t, "paste-credentials", "ConnectionsService.Connect#connected", fixed,
		flowtest.Mask("since", "serverVersion"), flowtest.Omit("caps"))
}
