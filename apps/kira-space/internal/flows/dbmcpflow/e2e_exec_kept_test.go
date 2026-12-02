package dbmcpflow

import (
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Backend half of tests/ui/studio/e2e-exec-kept.spec.ts (contract e2e-exec-kept): a value kept by one exec
// call is used by the next across two external clients, stays out of a Studio session's scope, is withdrawn
// from a waiting card when the session ends or a commit replaces it, and a held result keeps only what the
// user leaves.

const execKeptKey = "e2e-exec-kept"

func TestE2EExecKept(t *testing.T) {
	captureLog(t)
	f := newFixture(t)
	srv, a, envID := f.execSetup(t, "127.0.0.1", false)
	b := f.externalSession(t)
	opts := append(f.e2eOpts(srv.URL), urlMasks(srv.URL)[1])
	echo := srv.URL + "/echo"
	postIDs := func() map[string]any {
		return execCurlArgs(envID, curlCmd("POST", echo, hdr("Content-Type", "application/json"), "--data", sq(`{"ids": {{secret.ids}}}`)))
	}
	keepIDs := func(expr string) map[string]any {
		args := execCurlArgs(envID, curlCmd("GET", execUsersURL(srv.URL)))
		args["keep"] = map[string]string{"ids": expr}
		return args
	}
	studio, releaseStudio := f.studioGrant(t, "e2e-s1")
	// A second grant keeps the session server up when S ends, so the answer of S's waiting call is delivered.
	f.studioGrant(t, "e2e-s2")

	t.Run("A keeps ids from a response", func(t *testing.T) {
		f.allowCurl(t)
		res := callTool(t, a, "exec", keepIDs(".users | map(.id)"))
		if res.IsError || !strings.Contains(text(res), `"tempSet":[{"name":"ids","type":"array","items":2,"secret":true,`) || strings.Contains(text(res), bigID) {
			t.Fatalf("result = %q, want a secret summary without the ids", text(res))
		}
		e, ok := f.keptValue(t, "ids")
		if !ok || string(e.Value) != keptIDs || e.Source.MCP != "exec" || !e.Secret {
			t.Fatalf("stored = %+v ok=%v, want the ids kept by exec as a secret in the external scope", e.Meta, ok)
		}
		f.setExecAsk(t)
	})

	t.Run("B reads it into a request body", func(t *testing.T) {
		list := text(callTool(t, b, "list", map[string]any{"what": []string{"temp"}}))
		if !strings.Contains(list, `"ids"`) {
			t.Fatalf("B's listing = %s, want the shared ids", list)
		}
		pending := callToolAsync(b, "exec", postIDs())
		req := f.pending(t)
		ro := append(slices.Clip(opts), flowharness.Replace(f.keptID(t, externalScope, "ids"), "kv_ids"))
		f.app.Contract(t, execKeptKey, "ApprovalsService.List#step2", []approvals.Item{req.Item}, ro...)
		f.app.Contract(t, execKeptKey, "args:ApprovalsService.Answer#step2", approvals.AnswerArgs{IDs: []string{req.Item.ID}, Approve: true})
		f.answer(t, true, req.RequestID)
		if res := wait(t, pending); res.IsError {
			t.Fatalf("result = %q", text(res))
		}
		var body string
		for _, r := range srv.Requests() {
			if r.Path == "/echo" {
				body = string(r.Body)
			}
		}
		if body != `{"ids": `+keptIDs+`}` {
			t.Fatalf("server saw %q, want the exact ids in the body", body)
		}
	})

	t.Run("a Studio session has its own scope", func(t *testing.T) {
		if list := text(callTool(t, studio, "list", map[string]any{"what": []string{"temp"}})); strings.Contains(list, `"ids"`) {
			t.Fatalf("S's listing = %s, want no external variable", list)
		}
		res := callTool(t, studio, "exec", postIDs())
		if !res.IsError || !strings.Contains(text(res), `no temporary variable "ids"`) || f.queueLen(t) != 0 {
			t.Fatalf("S read = %q, queue %d, want a refusal before any card", text(res), f.queueLen(t))
		}
		pending := callToolAsync(studio, "exec", keepIDs(`[5]`))
		f.answerItems(t, true, f.pending(t).Item.ID)
		if r := wait(t, pending); r.IsError {
			t.Fatalf("S keep = %q", text(r))
		}
		if e, ok := f.keptValue(t, "ids"); !ok || string(e.Value) != keptIDs {
			t.Fatalf("external ids = %s ok=%v, want it unchanged", e.Value, ok)
		}
		list, err := f.app.W.KeptVars.List()
		if err != nil {
			t.Fatal(err)
		}
		var labels []string
		for _, e := range list.Entries {
			if e.Name == "ids" {
				labels = append(labels, e.ScopeLabel)
			}
		}
		if len(labels) != 2 || labels[0] == labels[1] {
			t.Fatalf("ids rows carry scope labels %v, want two different ones", labels)
		}
		ro := append(slices.Clip(opts), flowharness.Replace(f.keptID(t, externalScope, "ids"), "kv_ids"), flowharness.Replace(f.keptID(t, "session:e2e-s1", "ids"), "kv_ids_session"))
		f.app.Contract(t, execKeptKey, "KeptVarsService.List#scopes", list, ro...)
	})

	t.Run("the session ends while its card waits", func(t *testing.T) {
		sent := len(srv.Requests())
		pending := callToolAsync(studio, "exec", postIDs())
		f.items(t, 1)
		releaseStudio()
		// The session's token is revoked with its grant, so the transport may end the call before the handler's
		// text reaches the client; when the text does arrive it is the ended-with-the-session refusal.
		out := <-pending
		switch {
		case out.err != nil:
			if !strings.Contains(out.err.Error(), "terminated without response") && !strings.Contains(out.err.Error(), "Unauthorized") {
				t.Fatalf("call error = %v, want the transport ending the call", out.err)
			}
		case !out.res.IsError || !strings.Contains(text(out.res), "ended with the session"):
			t.Fatalf("result = %q, want the ended-with-the-session refusal", text(out.res))
		}
		testx.WaitUntil(t, 10*time.Second, func() bool { return f.queueLen(t) == 0 })
		if got := len(srv.Requests()); got != sent {
			t.Fatalf("server saw %d requests, want %d", got, sent)
		}
		list, err := f.app.W.KeptVars.List()
		if err != nil {
			t.Fatal(err)
		}
		for _, e := range list.Entries {
			if strings.HasPrefix(e.ScopeLabel, "Session") {
				t.Fatalf("entry %+v of the ended session is still listed", e)
			}
		}
		ro := append(slices.Clip(opts), flowharness.Replace(f.keptID(t, externalScope, "ids"), "kv_ids"))
		f.app.Contract(t, execKeptKey, "KeptVarsService.List#ended", list, ro...)
	})

	t.Run("a commit replaces the variable a card waits on", func(t *testing.T) {
		sent := len(srv.Requests())
		waiting := callToolAsync(b, "exec", postIDs())
		f.items(t, 1)
		replacing := callToolAsync(a, "exec", keepIDs(`[7, 8]`))
		items := f.items(t, 2)
		f.answerItems(t, true, items[1].ID)
		if res := wait(t, replacing); res.IsError {
			t.Fatalf("replacing call = %q", text(res))
		}
		res := wait(t, waiting)
		if !res.IsError || !strings.Contains(text(res), `temporary variable "ids"`) || !strings.Contains(text(res), "was replaced") {
			t.Fatalf("waiting call = %q, want a replaced-while-waiting error", text(res))
		}
		testx.WaitUntil(t, 10*time.Second, func() bool { return f.queueLen(t) == 0 })
		if got := len(srv.Requests()); got != sent+1 {
			t.Fatalf("server saw %d requests, want only the replacing call's (%d)", got, sent+1)
		}
	})

	t.Run("the op log never holds an id", func(t *testing.T) {
		for _, r := range f.opsRecent(t) {
			if r.Command != nil && strings.Contains(*r.Command, bigID) {
				t.Errorf("op command %q holds a kept value", *r.Command)
			}
		}
	})

	t.Run("a held result keeps only what the user leaves", func(t *testing.T) {
		f.app.W.Kept.ClearAll()
		f.allowCurl(t)
		f.setExecReview(t, "curl", execcmd.ReviewClasses{Read: true, Write: true, Destructive: true})
		args := execCurlArgs(envID, curlCmd("GET", execUsersURL(srv.URL)))
		args["keep"] = map[string]string{"first": ".users[0].email", "total": ".total"}
		h := f.startExecHeld(t, a, args)
		if got := keepNames(h.held.Keep); !slices.Equal(got, []string{"first", "total"}) {
			t.Fatalf("Will keep = %v, want first and total", got)
		}
		f.app.Contract(t, execKeptKey, "args:KeptVarsService.DropStaged#review", bridge.KeptDropStagedArgs{RequestID: "<request>", Name: "total"})
		drop := func(name string) error {
			return f.app.W.KeptVars.DropStaged(bridge.KeptDropStagedArgs{RequestID: h.req.RequestID, Name: name})
		}
		if err := drop("total"); err != nil {
			t.Fatalf("DropStaged = %v, want ok", err)
		}
		if err := drop("total"); err == nil {
			t.Fatal("second DropStaged succeeded, want not found")
		}
		res := f.finish(t, h, true)
		if res.IsError || !strings.Contains(text(res), `"name":"first"`) || !strings.Contains(text(res), `"name":"total"`) || !strings.Contains(text(res), "the user chose not to set it") {
			t.Fatalf("result = %q, want first kept and total reported as not kept by the user", text(res))
		}
		if names := f.keptNames(externalScope); !slices.Equal(names, []string{"first"}) {
			t.Fatalf("kept store = %v, want only first", names)
		}
	})
}
