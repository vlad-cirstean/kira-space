package ipcfixture

import (
	"regexp"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/mysql"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/testsupport"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/tree"
)

var mysqlServerVersion = regexp.MustCompile(`^MySQL 8\.4\.`)

func nodeByName(nodes []model.TreeNode, name string) *model.TreeNode {
	for i := range nodes {
		if nodes[i].Name == name {
			return &nodes[i]
		}
	}
	return nil
}

func TestFixture_MySQL(t *testing.T) {
	fixture := testsupport.StartMysql(t)
	app := NewApp(t)
	cfg := fixture.Config

	app.SeedConnection(t, cfg.ID, fieldsOf(cfg), cfg.Password)
	rec := NewRecorder(app)

	list := rec.ConnectionsList(t)
	if len(list) != 1 || list[0].ID != cfg.ID {
		t.Fatalf("connections list = %+v, want exactly one row for %s", list, cfg.ID)
	}
	if states := rec.ConnectionsStates(t); len(states) != 0 {
		t.Fatalf("connections states = %+v, want none", states)
	}
	state := rec.ConnectionsConnect(t, cfg.ID)
	if !mysqlServerVersion.MatchString(*state.ServerVersion) {
		t.Fatalf("serverVersion = %q, want to match %s", *state.ServerVersion, mysqlServerVersion)
	}

	root := rec.TreeChildren(t, cfg.ID, "", false)
	dbNode := nodeByName(root.Nodes, *cfg.Database)
	if dbNode == nil {
		t.Fatalf("expected a database node named %s in %+v", *cfg.Database, root.Nodes)
	}

	dbChildren := rec.TreeChildren(t, cfg.ID, dbNode.Path, false)
	rec.OverrideLastControlResponse(tree.ChildrenResult{
		Nodes: FreezeNodeDetail(dbChildren.Nodes, "big_rows", "~1M"), Source: dbChildren.Source, Truncated: dbChildren.Truncated,
	})
	orderItemsNode := nodeByName(dbChildren.Nodes, "order_items")
	if orderItemsNode == nil {
		t.Fatalf("expected an order_items table node in %+v", dbChildren.Nodes)
	}
	hasFunction := false
	for _, n := range dbChildren.Nodes {
		if n.Kind == "function" {
			hasFunction = true
			break
		}
	}
	if !hasFunction {
		t.Fatalf("expected at least one function-kind node under the database, got %+v", dbChildren.Nodes)
	}

	readFirstIDThenFilterToOne(t, rec, cfg.ID, orderItemsNode.Path)

	// other half: console is really SQL mode.
	executeReq := adapterhost.ExecuteRequestWire{
		OpID: "be-console-select1", ConnectionID: cfg.ID, Path: dbNode.Path, Statements: []string{"SELECT 1"},
	}
	executeResp := rec.DataExecute(t, executeReq)
	if len(executeResp.Pages) != 1 {
		t.Fatalf("execute pages = %d, want 1", len(executeResp.Pages))
	}

	if maybeWriteFixture(t, rec, "mysql") {
		return
	}
	assertMatchesCommittedJSONFixture(t, rec, "testdata/mysql.fixture.json")
}
