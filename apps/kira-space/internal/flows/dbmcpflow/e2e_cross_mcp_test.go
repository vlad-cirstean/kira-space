package dbmcpflow

import (
	"encoding/json"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
	"github.com/kirathecat/kira-studio/internal/approvals"
)

// Backend half of tests/ui/studio/e2e-cross-mcp.spec.ts (contract e2e-cross-mcp): a value kept by one MCP is
// read by the other (SQL rows into an exec curl body; an exec keep is secret, so it never reaches SQL params) with its source named on the card;
// a secret or typed value never crosses into SQL.

const (
	crossKey   = "e2e-cross-mcp"
	crossWrite = "update notes set body = 'hit' where id in (select value from json_each(?))"
	crossKeep  = `plain.bodies = result.rows.map(r => r[1]); return result.rows.length;`
)

func TestE2ECrossMcp(t *testing.T) {
	captureLog(t)
	f := newFixture(t)
	srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
	opts := append(f.e2eOpts(srv.URL), urlMasks(srv.URL)...)
	echo := srv.URL + "/echo"
	var agent []string
	// A big id proves the exact digits survive both MCPs.
	f.mcpSet(t, map[string]string{"write": "allow"})
	if res := runQuery(t, sess, f.connID, "insert into notes (id, body) values ("+bigID+", 'big')"); res.IsError {
		t.Fatalf("insert = %q", text(res))
	}
	f.mcpSet(t, map[string]string{"write": "prompt"})
	nothingRan := func(t *testing.T, before []string) {
		t.Helper()
		if n := f.queueLen(t); n != 0 {
			t.Fatalf("queue %d, want a refusal before any card", n)
		}
		if got := f.notesBodies(t); !slices.Equal(got, before) {
			t.Fatalf("notes = %q, want %q", got, before)
		}
	}

	t.Run("SQL to exec: kept rows fill a request body", func(t *testing.T) {
		keep := callTool(t, sess, "run_query", f.queryScriptArgs(scriptStmt, "read", crossKeep))
		if keep.IsError || !strings.Contains(text(keep), `"tempSet":[{"name":"bodies"`) {
			t.Fatalf("keep = %q", text(keep))
		}
		pending := callToolAsync(sess, "exec", execJSONPost(envID, echo, `{"b": {{plain.bodies}}}`))
		req := f.pending(t)
		var pl struct {
			Request struct {
				Kept []struct {
					Name   string
					Source struct{ MCP, Tool, Request string }
				}
			}
		}
		if err := json.Unmarshal(req.Item.Payload, &pl); err != nil {
			t.Fatal(err)
		}
		kept := pl.Request.Kept
		if len(kept) != 1 || kept[0].Name != "bodies" ||
			kept[0].Source.MCP != "db" || kept[0].Source.Tool != "run_query" || !strings.HasPrefix(kept[0].Source.Request, "notes db: select") {
			t.Fatalf("kept = %+v, want bodies from run_query on notes db", kept)
		}
		ro := append(slices.Clip(opts), flowharness.Replace(f.keptID(t, externalScope, "bodies"), "kv_bodies"))
		f.app.Contract(t, crossKey, "ApprovalsService.List#sqlToExec", []approvals.Item{req.Item}, ro...)
		f.answer(t, true, req.RequestID)
		if res := wait(t, pending); res.IsError {
			t.Fatalf("request = %q", text(res))
		}
		seen := srv.Requests()
		if last := seen[len(seen)-1]; string(last.Body) != `{"b": ["one","two","big"]}` {
			t.Fatalf("server saw %q, want the rows as a list", last.Body)
		}
	})

	t.Run("a secret kept by exec stays out of SQL", func(t *testing.T) {
		f.allowCurl(t)
		keepArgs := execCurlArgs(envID, curlCmd("GET", usersURL(srv.URL)))
		keepArgs["keep"] = map[string]string{"tainted": `.users[0].email`}
		keep := callTool(t, sess, "exec", keepArgs)
		if keep.IsError {
			t.Fatalf("keep = %q", text(keep))
		}
		if e, ok := f.keptValue(t, "tainted"); !ok || !e.Secret || e.Source.MCP != "exec" {
			t.Fatalf("tainted = %+v ok=%v, want a secret entry from exec", e.Meta, ok)
		}
		before := f.notesBodies(t)
		params := callTool(t, sess, "run_query", f.paramsArgs(crossWrite, "write", "tainted"))
		script := callTool(t, sess, "run_query", f.queryScriptArgs(scriptStmt, "read", `return plain.tainted;`))
		if !params.IsError || !strings.Contains(text(params), `temporary variable "tainted" is secret`) {
			t.Fatalf("params = %q, want the secret refusal", text(params))
		}
		if !script.IsError || !strings.Contains(text(script), `"tainted" is secret;`) {
			t.Fatalf("script = %q, want the secret-or-typed refusal", text(script))
		}
		nothingRan(t, before)
		agent = append(agent, text(params), text(script))
		f.noLeak(t, "a@x.test", agent...)
	})

	t.Run("a typed value never reaches SQL", func(t *testing.T) {
		user, err := f.app.W.Kept.Put(keptvars.Put{
			Scope: externalScope, Name: "apikey", Value: json.RawMessage(`"` + e2eTyped + `"`), Secret: true,
			Origin: srv.URL, Source: keptvars.Source{Kind: keptvars.SourceUser, MCP: "exec", Tool: "exec", Request: "input apikey", Client: "claude-code"},
		})
		if err != nil {
			t.Fatal(err)
		}
		before := f.notesBodies(t)
		params := callTool(t, sess, "run_query", f.paramsArgs("select ? as x", "read", "apikey"))
		script := callTool(t, sess, "run_query", f.queryScriptArgs(scriptStmt, "read", `return plain.apikey;`))
		if !params.IsError || !strings.Contains(text(params), `temporary variable "apikey" is secret`) {
			t.Fatalf("params = %q, want the secret refusal", text(params))
		}
		if !script.IsError || !strings.Contains(text(script), `"apikey" is secret;`) {
			t.Fatalf("script = %q, want the typed-value refusal", text(script))
		}
		nothingRan(t, before)
		agent = append(agent, text(params), text(script))
		f.noLeak(t, e2eTyped, agent...)

		keep := callTool(t, sess, "run_query", f.queryScriptArgs(scriptStmt, "read", `secret.apikey = "other-value"; return 1;`))
		if keep.IsError || !strings.Contains(text(keep), `"tempNotSet":[{"name":"apikey","error":"`+keptvars.ErrNameTaken.Error()+`"}]`) {
			t.Fatalf("keep = %q, want tempNotSet naming the user entry", text(keep))
		}
		if e, ok := f.keptValue(t, "apikey"); !ok || e.ID != user.ID || string(e.Value) != `"`+e2eTyped+`"` {
			t.Fatalf("apikey = %+v ok=%v, want the user entry untouched", e.Meta, ok)
		}
		agent = append(agent, text(keep))
		f.noLeak(t, e2eTyped, agent...)
	})
}
