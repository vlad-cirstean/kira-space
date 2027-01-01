package dbmcpflow

import (
	"strings"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/hostcall"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/prompts"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// prepare tool. UI half: tests/ui/studio/mcp-prepare.spec.ts, contract dbmcp-prepare.

const prepareKey = "dbmcp-prepare"

const (
	prepSQL    = "select id, body\nfrom notes\nwhere body like 'o%'\norder by id; -- verbatim ünï"
	prepCurl   = "curl -X POST 'https://api.example.com/v1/items?limit=2' \\\n  -H 'Content-Type: application/json' \\\n  -H 'X-Trace: abc' \\\n  -d '{\"name\":\"widget\",\"qty\":3}'"
	prepScript = "set -e\nfor f in *.log; do\n  echo \"$f\" | tee -a out.txt # {{secret.token}} stays text\ndone\n"
)

func preparePrompts(t *testing.T, f *fixture) []prompts.Routed {
	t.Helper()
	all, err := f.app.W.PromptsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	var out []prompts.Routed
	for _, p := range all {
		if p.Kind == prompts.KindPrepared {
			out = append(out, p)
		}
	}
	return out
}

func prepare(t *testing.T, sess *mcp.ClientSession, args map[string]any) *mcp.CallToolResult {
	t.Helper()
	res, err := sess.CallTool(ctx, &mcp.CallToolParams{Name: "prepare", Arguments: args})
	if err != nil {
		// A schema refusal comes back as a protocol error.
		return &mcp.CallToolResult{IsError: true, Content: []mcp.Content{&mcp.TextContent{Text: err.Error()}}}
	}
	return res
}

func TestE2EPrepare(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)

	// No window open: the prompts queue with no target until one opens.
	f.app.WindowMgr.Vanish(t, f.window())
	for _, c := range []map[string]any{
		{"kind": "sql", "text": prepSQL, "connectionId": f.connID, "path": ""},
		{"kind": "curl", "text": prepCurl},
		{"kind": "script", "text": prepScript},
	} {
		res := prepare(t, sess, c)
		if res.IsError || text(res) != "prepared" || res.StructuredContent != nil {
			t.Fatalf("prepare %v = %q (error %v), want exactly prepared", c["kind"], text(res), res.IsError)
		}
	}
	queued := preparePrompts(t, f)
	if len(queued) != 3 {
		t.Fatalf("%d prepared prompts, want 3", len(queued))
	}
	for _, p := range queued {
		if p.Target != "" || p.Origin != "" || strings.Contains(p.Title, "select") || strings.Contains(p.Title, "curl") {
			t.Fatalf("queued prompt = %+v, want no target and a title without the text", p)
		}
	}

	f.app.Os(t, hostcall.OsEvent{Event: hostcall.OsReopen})
	testx.WaitUntil(t, 10*time.Second, func() bool { return len(f.app.WindowMgr.Keys()) == 1 })
	opened := f.window()
	testx.WaitUntil(t, 10*time.Second, func() bool {
		ps := preparePrompts(t, f)
		if len(ps) != 3 {
			return false
		}
		for _, p := range ps {
			if p.Target != opened {
				return false
			}
		}
		return true
	})

	// Each window Take returns the text byte for byte, once.
	want := map[string]struct{ text, conn string }{
		"sql": {prepSQL, f.connID}, "curl": {prepCurl, ""}, "script": {prepScript, ""},
	}
	items := map[string]any{}
	for _, p := range preparePrompts(t, f) {
		it, err := f.app.W.PreparedSvc.Take(prompts.IDArgs{ID: p.Ref})
		if err != nil {
			t.Fatalf("Take %s: %v", p.Ref, err)
		}
		w := want[string(it.Kind)]
		if it.Text != w.text || it.ConnectionID != w.conn || it.Path != "" {
			t.Fatalf("Take = %+v, want text %q conn %q", it, w.text, w.conn)
		}
		items[string(it.Kind)] = it
		delete(want, string(it.Kind))
		if _, err := f.app.W.PreparedSvc.Take(prompts.IDArgs{ID: p.Ref}); err == nil || ipcerr.Wrap(err).(*ipcerr.Error).Code != string(ipcerr.CodeNotFound) {
			t.Fatalf("second Take = %v, want not found", err)
		}
	}
	if len(want) != 0 {
		t.Fatalf("kinds never taken: %v", want)
	}
	if left := preparePrompts(t, f); len(left) != 0 {
		t.Fatalf("%d prepared prompts after Take, want 0", len(left))
	}
	f.app.Contract(t, prepareKey, "PreparedService.Take#sql", items["sql"])
	f.app.Contract(t, prepareKey, "PreparedService.Take#curl", items["curl"])
	f.app.Contract(t, prepareKey, "PreparedService.Take#script", items["script"])
}

func TestE2EPrepareRefusals(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)
	kafka, err := f.app.W.Connections.Create(connections.Input{ConnectionFields: model.ConnectionFields{
		Name: "events", Kind: "kafka", Color: "teal", Mode: "fields", Host: new("localhost"), Port: new(9092), Options: map[string]any{}, McpEnabled: true,
	}})
	if err != nil {
		t.Fatalf("create kafka connection: %v", err)
	}
	conn := f.connID
	for _, c := range []struct {
		name string
		args map[string]any
		want string
	}{
		{"empty text", map[string]any{"kind": "script", "text": ""}, "text"},
		{"bad kind", map[string]any{"kind": "python", "text": "print(1)"}, "kind"},
		{"too large", map[string]any{"kind": "script", "text": strings.Repeat("a", 256<<10+1)}, "text is over 256 KiB; prepare a shorter one"},
		{"nul", map[string]any{"kind": "script", "text": "echo a\x00b"}, "text must not contain control characters"},
		{"escape", map[string]any{"kind": "script", "text": "echo hi\x1b[201~\nrm -rf ~/x\n"}, "text must not contain control characters"},
		{"sql no connection", map[string]any{"kind": "sql", "text": "select 1"}, "connectionId is required for sql; get one from list"},
		{"sql unknown connection", map[string]any{"kind": "sql", "text": "select 1", "connectionId": "nope"}, `no connection "nope" exposed to MCP`},
		{"sql no console", map[string]any{"kind": "sql", "text": "select 1", "connectionId": kafka.ID}, `connection "events" (kafka) has no SQL console`},
		{"curl unparsable", map[string]any{"kind": "curl", "text": "curl 'https://a.test"}, "curl does not parse: "},
		{"curl pipe", map[string]any{"kind": "curl", "text": "curl https://a.test | jq ."}, "text must be one curl command, no pipes, &&, ; or redirects"},
		{"curl and", map[string]any{"kind": "curl", "text": "curl https://a.test && echo hi"}, "text must be one curl command, no pipes, &&, ; or redirects"},
		{"curl redirect", map[string]any{"kind": "curl", "text": "curl https://a.test > out"}, "text must be one curl command, no pipes, &&, ; or redirects"},
		{"not curl", map[string]any{"kind": "curl", "text": "wget https://a.test"}, "text must be one curl command, no pipes, &&, ; or redirects"},
		{"connection on curl", map[string]any{"kind": "curl", "text": "curl https://a.test", "connectionId": conn}, "connectionId and path are for sql only"},
		{"path on script", map[string]any{"kind": "script", "text": "ls", "path": "x"}, "connectionId and path are for sql only"},
	} {
		t.Run(c.name, func(t *testing.T) {
			res := prepare(t, sess, c.args)
			if !res.IsError || !strings.Contains(text(res), c.want) {
				t.Fatalf("prepare = %q (error %v), want a refusal containing %q", text(res), res.IsError, c.want)
			}
			if n := len(preparePrompts(t, f)); n != 0 {
				t.Fatalf("%d prepared prompts queued by a refused call", n)
			}
		})
	}

	// Queue full: no window opens, so items pile up to the cap.
	for i := range 16 {
		if res := prepare(t, sess, map[string]any{"kind": "script", "text": "echo " + strings.Repeat("x", i+1)}); res.IsError {
			t.Fatalf("prepare %d = %q", i, text(res))
		}
	}
	res := prepare(t, sess, map[string]any{"kind": "script", "text": "echo more"})
	if !res.IsError || !strings.Contains(text(res), "16 prepared items are waiting for a Kira window; ask the user to open one") {
		t.Fatalf("17th prepare = %q, want the queue-full refusal", text(res))
	}
	if n := len(preparePrompts(t, f)); n != 16 {
		t.Fatalf("%d prompts, want 16", n)
	}
}
