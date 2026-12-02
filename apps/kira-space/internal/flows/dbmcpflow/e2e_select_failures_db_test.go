package dbmcpflow

import (
	"database/sql"
	"strings"
	"sync"
	"testing"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/internal/approvals"
)

// Backend half of tests/ui/studio/e2e-select-failures-db.spec.ts (contract e2e-select-failures-db): a select
// that fails on run_query. The query ran in every case; the agent gets the failure text, nothing is kept, and
// the next call runs.

const failuresKey = "e2e-select-failures-db"

// tableExists reads the fixture file's schema.
func (f *fixture) tableExists(t *testing.T, name string) bool {
	t.Helper()
	db, err := sql.Open("sqlite", f.dbPath)
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	var n int
	if err := db.QueryRow("select count(*) from sqlite_master where name = ?", name).Scan(&n); err != nil {
		t.Fatal(err)
	}
	return n == 1
}

func TestE2ESelectFailuresDB(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)
	f.mcpSet(t, map[string]string{"write": "allow", "ddl": "allow"})
	f.keep(t, externalScope, "word", `"added"`)

	// fails runs one failing call and holds its text to the kept store and the queue.
	fails := func(t *testing.T, key string, args map[string]any, contains ...string) string {
		t.Helper()
		before := len(f.app.W.Kept.List(externalScope))
		res := callTool(t, sess, "run_query", args)
		msg := text(res)
		if !res.IsError {
			t.Fatalf("%s: result %q, want an error", key, msg)
		}
		for _, w := range append(contains, "The query ran; its result is not returned.") {
			if !strings.Contains(msg, w) {
				t.Errorf("%s: text %q lacks %q", key, msg, w)
			}
		}
		if got := len(f.app.W.Kept.List(externalScope)); got != before {
			t.Errorf("%s: kept entries %d -> %d, want none kept", key, before, got)
		}
		if n := f.queueLen(t); n != 0 {
			t.Errorf("%s: queue %d, want none", key, n)
		}
		f.app.Contract(t, failuresKey, "failureText:"+key, msg)
		return msg
	}
	keepX := map[string]string{"x": ".rowCount"}

	t.Run("a read that never ends times out", func(t *testing.T) {
		fails(t, "readTimeout", f.querySelectArgs(selectStmt, "read", `last(repeat(1))`, keepX), "select ran over")
	})
	t.Run("a read whose output is over the cap", func(t *testing.T) {
		fails(t, "readOutput", f.querySelectArgs(selectStmt, "read", `[range(100000)]`, keepX), "narrow the filter")
	})
	t.Run("a read that raises an error", func(t *testing.T) {
		fails(t, "readError", f.querySelectArgs(selectStmt, "read", `error("boom")`, keepX), "boom")
	})

	t.Run("a write that bound a kept value keeps its changes", func(t *testing.T) {
		before := len(f.notesBodies(t))
		fails(t, "writeError", f.querySelectArgs("insert into notes (body) values (?)", "write", `error("boom")`, nil, "word"),
			"boom", "Its changes stay. Do not rerun it.")
		if got := f.notesBodies(t); len(got) != before+1 || got[before] != "added" {
			t.Fatalf("notes = %q, want exactly one insert", got)
		}
		if again := f.notesBodies(t); len(again) != before+1 {
			t.Fatalf("notes = %q after the agent text, want the insert not repeated", again)
		}
	})
	t.Run("ddl keeps its changes", func(t *testing.T) {
		fails(t, "ddlError", f.querySelectArgs("create table scratch (id integer)", "ddl", `error("boom ddl")`, keepX), "boom ddl", "Its changes stay.")
		if !f.tableExists(t, "scratch") {
			t.Fatal("table scratch missing, want the statement to have run")
		}
	})

	t.Run("an engine error never reaches select", func(t *testing.T) {
		res := callTool(t, sess, "run_query", f.querySelectArgs("select * from no_such_table", "read", ".rowCount", keepX))
		if !res.IsError || !strings.Contains(text(res), "no_such_table") || strings.Contains(text(res), "select failed") {
			t.Fatalf("engine error = %q, want the engine's message", text(res))
		}
	})

	t.Run("a failure under review is held with its raw result readable", func(t *testing.T) {
		f.mcpSet(t, map[string]string{"review.read": "review"})
		pending := callToolAsync(sess, "run_query", f.querySelectArgs(selectStmt, "read", `error("boom held")`, nil))
		req := f.pending(t)
		if req.Stage != "response" {
			t.Fatalf("pending = %+v, want a held result", req)
		}
		held := f.pendingResponse(t, req.RequestID)
		if !held.IsError || !strings.Contains(held.Text, "boom held") || !strings.Contains(held.Raw, `["1","one"],["2","two"]`) || len(held.Keep) != 0 {
			t.Fatalf("held = %+v, want the failure text, the readable rows and nothing to keep", held)
		}
		opts := selectChainOpts(f)
		f.app.Contract(t, failuresKey, "ApprovalsService.List#failed", []approvals.Item{req.Item}, opts...)
		f.app.Contract(t, failuresKey, "DbMcpService.PendingResponse#failed", held, opts...)
		f.app.Contract(t, failuresKey, "args:ApprovalsService.Answer#failed", approvals.AnswerArgs{IDs: []string{req.Item.ID}, Approve: true})
		f.answer(t, true, req.RequestID)
		res := wait(t, pending)
		if !res.IsError || text(res) != held.Text {
			t.Fatalf("sent = %q, want the held failure text %q", text(res), held.Text)
		}
		f.mcpSet(t, map[string]string{"review.read": "send"})
	})

	t.Run("calls run after the failures", func(t *testing.T) {
		var wg sync.WaitGroup
		results := make([]*mcp.CallToolResult, 6)
		for i := range results {
			wg.Add(1)
			go func() {
				defer wg.Done()
				res, err := sess.CallTool(ctx, &mcp.CallToolParams{Name: "run_query", Arguments: f.querySelectArgs("select id, body from notes where id < 3 order by id", "read", pickBodies, nil)})
				if err == nil {
					results[i] = res
				}
			}()
		}
		wg.Wait()
		for i, res := range results {
			if res == nil || res.IsError || string(decodeSelected(t, text(res)).Output) != bodiesOutput {
				t.Errorf("concurrent read %d = %v, want %s", i, res, bodiesOutput)
			}
		}
	})
}
