package storage_test

import (
	"encoding/json"
	"fmt"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/migrations"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// 0121 turns chart and diagram steps into markdown: a table for a chart (escaped cells, time axis as
// UTC, at most 1000 points), a mermaid fence for a diagram, a fallback for unreadable JSON.
func TestMigration0121ProofMarkdownView(t *testing.T) {
	db, err := sqlitex.Open(filepath.Join(t.TempDir(), "kira.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = db.Close() })
	all, err := migrations.All()
	if err != nil {
		t.Fatal(err)
	}
	if err := sqlitex.Migrate(db, migrationsBefore(all, 121)); err != nil {
		t.Fatal(err)
	}

	var many strings.Builder
	for i := 0; i < 1001; i++ {
		if i > 0 {
			many.WriteByte(',')
		}
		fmt.Fprintf(&many, `["c%d",%d]`, i, i)
	}
	steps := []struct{ view, payload string }{
		{"chart", `{"type":"bar","x":{"type":"category","name":"service"},"y":{"name":"errors","unit":"ms"},"stacked":false,"horizontal":false,"series":[{"name":"a|b","points":[["api",3],["web",5.50],["w|x",null]]},{"name":"s2","points":[["api",1]]}]}`},
		{"chart", `{"type":"line","x":{"type":"time","name":""},"y":{"name":"","unit":""},"stacked":false,"horizontal":false,"series":[{"name":"rps","points":[[1700000000000,2],[1700000060500,4.25]]}]}`},
		{"chart", `{"type":"pie","unit":"%","slices":[{"name":"ok","value":90},{"name":"bad","value":10}]}`},
		{"diagram", `{"type":"flowchart","source":"flowchart TD\n  A-->B"}`},
		{"diagram", "{\"type\":\"sequenceDiagram\",\"source\":\"sequenceDiagram\\n  note over A: ```\"}"},
		{"chart", `{`},
		{"table", `{"columns":[],"rows":[]}`},
		{"chart", `{"type":"line","x":{"type":"category","name":""},"y":{"name":"","unit":""},"stacked":false,"horizontal":false,"series":[{"name":"s","points":[` + many.String() + `]}]}`},
	}
	for _, q := range []string{
		`INSERT INTO proof_sessions (id, state, current_rev, created_at, closed_at, updated_at, name, name_key)
			VALUES ('s', 'closed', 1, 1, 2, 2, 'Login', 'login')`,
		`INSERT INTO proof_revisions (session_id, rev, state, created_at, closed_at) VALUES ('s', 1, 'current', 1, 2)`,
	} {
		if _, err := db.Exec(q); err != nil {
			t.Fatal(err)
		}
	}
	for i, s := range steps {
		if _, err := db.Exec(`INSERT INTO proof_steps (session_id, rev, ordinal, view, payload_bytes, description, payload, step_key)
			VALUES ('s', 1, ?, ?, ?, 'd', CAST(? AS BLOB), ?)`, i, s.view, len(s.payload), s.payload, fmt.Sprintf("s%d", i)); err != nil {
			t.Fatal(err)
		}
	}
	for ord, state := range map[int]string{0: `{"chart":{"hidden":["a"]},"resultScrollTop":5}`, 6: `{"resultScrollTop":7}`} {
		if _, err := db.Exec(`INSERT INTO proof_view_state (session_id, rev, ordinal, updated_at, state) VALUES ('s', 1, ?, 9, ?)`, ord, state); err != nil {
			t.Fatal(err)
		}
	}
	if err := sqlitex.Migrate(db, all); err != nil {
		t.Fatal(err)
	}

	type row struct {
		view, payload, key string
		bytes              int
	}
	rows := map[int]row{}
	res, err := db.Query(`SELECT ordinal, view, CAST(payload AS TEXT), step_key, payload_bytes FROM proof_steps ORDER BY ordinal`)
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = res.Close() }()
	for res.Next() {
		var o int
		var r row
		if err := res.Scan(&o, &r.view, &r.payload, &r.key, &r.bytes); err != nil {
			t.Fatal(err)
		}
		rows[o] = r
	}
	textOf := func(o int) string {
		t.Helper()
		var p struct{ Text string }
		if err := json.Unmarshal([]byte(rows[o].payload), &p); err != nil {
			t.Fatalf("step %d payload %q: %v", o, rows[o].payload, err)
		}
		return p.Text
	}
	for o, r := range rows {
		if want := map[bool]string{true: "table", false: "markdown"}[o == 6]; r.view != want {
			t.Errorf("step %d view = %s, want %s", o, r.view, want)
		}
		if r.bytes != len(r.payload) && o != 6 {
			t.Errorf("step %d payload_bytes = %d, want %d", o, r.bytes, len(r.payload))
		}
		if r.key != fmt.Sprintf("s%d", o) {
			t.Errorf("step %d key = %s", o, r.key)
		}
	}
	want := map[int]string{
		0: "Converted from a bar chart.\n\n| series | service | errors (ms) |\n| --- | --- | --- |\n| a\\|b | api | 3 |\n| a\\|b | web | 5.5 |\n| a\\|b | w\\|x |  |\n| s2 | api | 1 |",
		1: "Converted from a line chart.\n\n| series | x | y |\n| --- | --- | --- |\n| rps | 2023-11-14 22:13:20.000 UTC | 2 |\n| rps | 2023-11-14 22:14:20.500 UTC | 4.25 |",
		2: "Converted from a pie chart.\n\n| slice | value (%) |\n| --- | --- |\n| ok | 90 |\n| bad | 10 |",
		3: "```mermaid\nflowchart TD\n  A-->B\n```",
		4: "~~~~mermaid\nsequenceDiagram\n  note over A: ```\n~~~~",
		5: "This step could not be converted.",
	}
	for o, w := range want {
		if got := textOf(o); got != w {
			t.Errorf("step %d text = %q, want %q", o, got, w)
		}
	}
	if got, w := rows[3].payload, `{"text":"`+"```mermaid\\nflowchart TD\\n  A--\\u003eB\\n```"+`"}`; got != w {
		t.Errorf("step 3 payload = %s, want Go's escaping %s", got, w)
	}
	big := textOf(7)
	if n := strings.Count(big, "\n| s | c"); n != 1000 || !strings.HasSuffix(big, "\n\nFirst 1000 of 1001 points.") {
		t.Errorf("capped chart: %d rows, tail %q", n, big[max(0, len(big)-40):])
	}
	if rows[6].payload != steps[6].payload {
		t.Errorf("table payload changed: %s", rows[6].payload)
	}

	state := func(o int) string {
		var s string
		if err := db.QueryRow(`SELECT state FROM proof_view_state WHERE ordinal = ?`, o).Scan(&s); err != nil {
			t.Fatal(err)
		}
		return s
	}
	if got := state(0); got != `{"resultScrollTop":5}` {
		t.Errorf("state 0 = %s", got)
	}
	if got := state(6); got != `{"resultScrollTop":7}` {
		t.Errorf("state 6 = %s", got)
	}
	var n int
	if err := db.QueryRow(`SELECT count(*) FROM pragma_foreign_key_check`).Scan(&n); err != nil || n != 0 {
		t.Errorf("foreign_key_check: %d, %v", n, err)
	}
	if _, err := db.Exec(`INSERT INTO proof_steps (session_id, rev, ordinal, view, payload_bytes, description, payload)
		VALUES ('s', 1, 50, 'chart', 2, 'x', x'7b7d')`); err == nil {
		t.Error("view 'chart' still accepted")
	}
}
