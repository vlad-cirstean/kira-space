package dbmcpflow

import (
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/internal/approvals"
)

// Backend half of tests/ui/studio/e2e-exec-review-chain.spec.ts (contract e2e-exec-review-chain): approval,
// run and review in one chain. The user sees the held result and what the run will keep before anything is
// kept, and the kept value lands only on Send. A failed select is held with its error and keeps nothing.

const (
	execChainKey = "e2e-exec-review-chain"
	execDomains  = `[.users[].email | split("@")[1]]`
)

func TestE2EExecReviewChain(t *testing.T) {
	f := newFixture(t)
	srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
	f.setExecReview(t, "curl", execcmd.ReviewClasses{Read: true, Write: true, Destructive: true})
	opts := append(f.e2eOpts(srv.URL), urlMasks(srv.URL)...)
	args := func(sel string) map[string]any {
		a := execCurlArgs(envID, curlCmd("POST", execUsersURL(srv.URL)))
		a["select"] = ".total"
		a["keep"] = map[string]string{"domains": sel}
		return a
	}
	// start runs the call through its approval card and returns it with the result held.
	start := func(t *testing.T, sel string, record bool) heldCall {
		t.Helper()
		pending := callToolAsync(sess, "exec", args(sel))
		req := f.pending(t)
		if req.Item.Kind != approvals.KindExecRun {
			t.Fatalf("item kind = %s, want exec.run", req.Item.Kind)
		}
		if record {
			f.app.Contract(t, execChainKey, "ApprovalsService.List#card", []approvals.Item{req.Item}, opts...)
			f.app.Contract(t, execChainKey, "args:ApprovalsService.Answer#card", approvals.AnswerArgs{IDs: []string{req.Item.ID}, Approve: true})
		}
		f.answerItems(t, true, req.Item.ID)
		h := f.startExecHeldFromQueue(t)
		h.pending = pending
		return h
	}
	stored := func() bool { _, ok := f.keptValue(t, "domains"); return ok }

	t.Run("the held result shows the output and keeps nothing yet", func(t *testing.T) {
		h := start(t, execDomains, true)
		held := h.held
		if !strings.Contains(held.Text, `"output":2`) || len(held.Keep) != 1 || held.Keep[0].Name != "domains" || !held.Keep[0].Secret {
			t.Fatalf("pending = %+v, want the select output 2 and domains in Will keep as a secret", held)
		}
		if stored() {
			t.Fatal("domains stored before Send")
		}
		if list := text(callTool(t, sess, "list", map[string]any{"what": []string{"temp"}})); strings.Contains(list, "domains") {
			t.Fatalf("agent listing = %s, want no domains while the review waits", list)
		}
		f.app.Contract(t, execChainKey, "ApprovalsService.List#review", []approvals.Item{h.req.Item}, opts...)
		held.Text, held.Raw = stable(held.Text), stable(held.Raw)
		f.app.Contract(t, execChainKey, "DbMcpService.PendingResponse#review", held, opts...)
		f.app.Contract(t, execChainKey, "args:ApprovalsService.Answer#withhold", approvals.AnswerArgs{IDs: []string{h.req.Item.ID}, Approve: false})
		res := f.finish(t, h, false)
		if !res.IsError || !strings.Contains(text(res), "withheld the response") || strings.Contains(text(res), "x.test") {
			t.Fatalf("result = %q, want the withheld text and no data", text(res))
		}
		if stored() || len(srv.Requests()) != 1 {
			t.Fatalf("stored = %v, server saw %d requests, want nothing kept and the one run", stored(), len(srv.Requests()))
		}
	})

	t.Run("Send delivers the held result and keeps the value", func(t *testing.T) {
		h := start(t, execDomains, false)
		f.app.Contract(t, execChainKey, "args:ApprovalsService.Answer#send", approvals.AnswerArgs{IDs: []string{h.req.Item.ID}, Approve: true})
		res := f.finish(t, h, true)
		if res.IsError || !strings.Contains(text(res), `"tempSet":[{"name":"domains"`) || !strings.Contains(text(res), `"output":2`) {
			t.Fatalf("result = %q, want the held output plus a kept summary", text(res))
		}
		f.app.Contract(t, execChainKey, "result#send", expiresIn.ReplaceAllString(stable(text(res)), `"expiresInSeconds":0`), opts...)
		e, ok := f.keptValue(t, "domains")
		if !ok || string(e.Value) != `["x.test","y.test"]` || e.Source.Tool != "exec" || !strings.HasPrefix(e.Source.Request, "POST http://127.0.0.1:") {
			t.Fatalf("stored = %+v ok=%v, want the domains with this request as source", e.Meta, ok)
		}
	})
}
