package dbflow

import (
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/queryplan"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Console Explain and auto-explain: Go composes, runs and parses the EXPLAIN.
// tests/ui/studio/console-explain.spec.ts replays the same scenario against these contract keys.
const explainScenario = "studio-console-explain"

func explainArgs(connID string, threshold int, stmts ...string) bridge.ConsoleExplainArgs {
	return bridge.ConsoleExplainArgs{
		OpID: ids.NewID(), ConnectionID: connID, Statements: stmts, ThresholdRows: threshold,
	}
}

func issueCodes(p queryplan.Plan) []string {
	out := make([]string, 0, len(p.Issues))
	for _, i := range p.Issues {
		out = append(out, i.Code)
	}
	return out
}

func TestConsoleExplainSQLite(t *testing.T) {
	app := flowharness.New(t)
	path := filepath.Join(t.TempDir(), "explain.db")
	sqliteExec(t, path,
		"create table order_items (id integer primary key, sku text not null, qty integer)",
		"create index idx_order_items_sku on order_items (sku)",
		"insert into order_items (sku, qty) values ('a', 1), ('b', 2)")
	conn := createConn(t, app, sqliteInput("explain", path))
	connect(t, app, conn.ID)

	scan := "SELECT * FROM order_items"
	search := "SELECT * FROM order_items WHERE sku = 'a'"

	got, err := app.W.Console.Explain(explainArgs(conn.ID, 100000, scan))
	if err != nil || got.Truncated || len(got.Plans) != 1 {
		t.Fatalf("Explain(scan) = %+v, %v", got, err)
	}
	p := got.Plans[0]
	if p.Kind != "sqlite" || p.Root.Label != "Query plan" || len(p.Root.Children) != 1 {
		t.Fatalf("scan plan = %+v", p)
	}
	if d := p.Root.Children[0].Detail; !strings.Contains(d, "SCAN order_items") {
		t.Fatalf("scan child detail = %q", d)
	}
	if !slices.Equal(issueCodes(p), []string{"full-scan"}) {
		t.Fatalf("scan issues = %v, want [full-scan]", issueCodes(p))
	}
	if p.EstimatedRowsRead != nil {
		t.Fatalf("sqlite has no row estimate, got %v", *p.EstimatedRowsRead)
	}
	app.Contract(t, explainScenario, "sqlite#scan", got)

	got, err = app.W.Console.Explain(explainArgs(conn.ID, 100000, search))
	if err != nil || len(got.Plans) != 1 {
		t.Fatalf("Explain(search) = %+v, %v", got, err)
	}
	p = got.Plans[0]
	if d := p.Root.Children[0].Detail; !strings.Contains(d, "SEARCH order_items USING INDEX idx_order_items_sku") {
		t.Fatalf("search child detail = %q", d)
	}
	if slices.Contains(issueCodes(p), "full-scan") {
		t.Fatalf("an index search must not flag a full scan: %v", issueCodes(p))
	}
	app.Contract(t, explainScenario, "sqlite#search", got)

	got, err = app.W.Console.Explain(explainArgs(conn.ID, 100000, scan, search))
	if err != nil || len(got.Plans) != 2 {
		t.Fatalf("Explain(two) = %+v, %v", got, err)
	}
	if !slices.Contains(issueCodes(got.Plans[0]), "full-scan") || slices.Contains(issueCodes(got.Plans[1]), "full-scan") {
		t.Fatalf("plans out of statement order: %v, %v", issueCodes(got.Plans[0]), issueCodes(got.Plans[1]))
	}
	app.Contract(t, explainScenario, "sqlite#two", got)
}

func TestConsoleExplainRefusals(t *testing.T) {
	app := flowharness.New(t)
	path := filepath.Join(t.TempDir(), "refuse.db")
	sqliteExec(t, path, "create table t (id integer primary key)")
	conn := createConn(t, app, sqliteInput("refuse", path))
	connect(t, app, conn.ID)

	_, err := app.W.Console.Explain(explainArgs(conn.ID, 100000, "UPDATE t SET id = 1"))
	if ie := testx.AsIpcErr(t, err); ie.Code != "E_CONTRACT" {
		t.Fatalf("UPDATE code = %s, want E_CONTRACT", ie.Code)
	}
	_, err = app.W.Console.Explain(explainArgs(conn.ID, 100000, "SELECT 1; DELETE FROM t"))
	if ie := testx.AsIpcErr(t, err); ie.Code != "E_CONTRACT" {
		t.Fatalf("embedded semicolon code = %s, want E_CONTRACT", ie.Code)
	}
	_, err = app.W.Console.Explain(explainArgs(conn.ID, 100000))
	if ie := testx.AsIpcErr(t, err); ie.Code != "E_CONTRACT" {
		t.Fatalf("empty statements code = %s, want E_CONTRACT", ie.Code)
	}
}

func TestConsoleExplainPostgres(t *testing.T) {
	in := startPostgres(t)
	app := flowharness.New(t)
	conn := createConn(t, app, in)
	if st := connect(t, app, conn.ID); st.Status != "connected" {
		t.Fatalf("connect = %+v", st)
	}
	execute(t, app, conn.ID,
		"create table explain_rows (id serial primary key, label text)",
		"insert into explain_rows (label) select 'row ' || n from generate_series(1, 1000) n",
		"analyze explain_rows")

	const q = "SELECT * FROM explain_rows WHERE label <> 'x'"

	flagged, err := app.W.Console.Explain(explainArgs(conn.ID, 100, q))
	if err != nil || len(flagged.Plans) != 1 {
		t.Fatalf("Explain(flagged) = %+v, %v", flagged, err)
	}
	fp := flagged.Plans[0]
	if !fp.OverThreshold || !slices.Contains(issueCodes(fp), "wide-scan") {
		t.Fatalf("threshold 100 over 1000 rows: overThreshold=%v issues=%v", fp.OverThreshold, issueCodes(fp))
	}
	app.Contract(t, explainScenario, "pg#flagged", flagged)

	unflagged, err := app.W.Console.Explain(explainArgs(conn.ID, 100000, q))
	if err != nil || len(unflagged.Plans) != 1 {
		t.Fatalf("Explain(unflagged) = %+v, %v", unflagged, err)
	}
	up := unflagged.Plans[0]
	if up.OverThreshold || slices.Contains(issueCodes(up), "wide-scan") {
		t.Fatalf("threshold 100000 over 1000 rows: overThreshold=%v issues=%v", up.OverThreshold, issueCodes(up))
	}
	app.Contract(t, explainScenario, "pg#unflagged", unflagged)

	// An EXPLAIN JSON past the console cell clip is a plan too large to parse.
	big := "SELECT 1 AS n" + strings.Repeat(" UNION ALL SELECT 1", 4000)
	trunc, err := app.W.Console.Explain(explainArgs(conn.ID, 100000, big))
	if err != nil {
		t.Fatalf("Explain(big) = %v", err)
	}
	if !trunc.Truncated || len(trunc.Plans) != 0 {
		t.Fatalf("big plan = %d plans, truncated=%v; want truncated", len(trunc.Plans), trunc.Truncated)
	}
	app.Contract(t, explainScenario, "truncated", trunc)
}
