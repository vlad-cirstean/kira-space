package dbmcpflow

import (
	"context"
	"fmt"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/keptvars"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Backend half of tests/ui/studio/e2e-held-writes-exec.spec.ts (contract e2e-held-writes-exec): a
// value an exec call keeps is staged while held and stored only on Send.

const (
	heldWritesExecKey = "e2e-held-writes-exec"
	tempNotSetUser    = "a temporary variable of that name was supplied by the user and cannot be replaced"
)

func TestE2EHeldWritesExec(t *testing.T) {
	f := newFixture(t, wireapp.WithApprovalTimeout(2*time.Second))
	srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
	f.allowCurl(t)
	f.setExecReview(t, "curl", execcmd.ReviewClasses{Read: true, Write: true, Destructive: true})
	opts := append(f.e2eOpts(srv.URL), urlMasks(srv.URL)...)
	u := execUsersURL(srv.URL)
	keepW := func() map[string]any {
		args := execCurlArgs(envID, curlCmd("GET", u))
		args["keep"] = map[string]string{"w": "[.users[].id]"}
		return args
	}
	nothingStored := func(t *testing.T) {
		t.Helper()
		if names := f.keptNames(t, externalScope); len(names) != 0 {
			t.Fatalf("kept = %v, want nothing stored", names)
		}
	}
	fresh := func(t *testing.T) { t.Helper(); f.clearKept(t) }

	t.Run("send", func(t *testing.T) {
		fresh(t)
		h := f.startExecHeld(t, sess, keepW())
		if len(h.held.Keep) != 1 || h.held.Keep[0].Name != "w" || !h.held.Keep[0].Secret {
			t.Fatalf("held keep = %+v, want w as a secret", h.held.Keep)
		}
		nothingStored(t)
		sized := slices.Concat(opts, []wireapp.ContractOption{flowtest.Mask("rawBytes", "bytes")})
		f.app.Contract(t, heldWritesExecKey, "ApprovalsService.List#exec", []approvals.Item{h.req.Item}, sized...)
		f.app.Contract(t, heldWritesExecKey, "DbMcpService.PendingResponse#exec", stableHeld(h.held), opts...)
		f.app.Contract(t, heldWritesExecKey, "args:ApprovalsService.Answer#send", approvals.AnswerArgs{IDs: []string{h.req.Item.ID}, Approve: true})
		listBefore, err := f.app.W.KeptVars.List()
		if err != nil {
			t.Fatal(err)
		}
		f.app.Contract(t, heldWritesExecKey, "KeptVarsService.List#beforeSend", listBefore, opts...)

		res := f.finish(t, h, true)
		if res.IsError || !strings.Contains(text(res), `"tempSet":[{"name":"w","type":"array","items":2`) {
			t.Fatalf("result = %q, want the kept summary", text(res))
		}
		e, ok := f.keptValue(t, "w")
		if !ok || string(e.Value) != "[9007199254740993,2]" || !e.Secret {
			t.Fatalf("stored = %s ok=%v secret=%v, want the ids as a secret", e.Value, ok, e.Secret)
		}
		list, err := f.app.W.KeptVars.List()
		if err != nil {
			t.Fatal(err)
		}
		f.app.Contract(t, heldWritesExecKey, "KeptVarsService.List#afterSend", list, append(opts, flowtest.Replace(e.ID, "kv_w"))...)
	})

	t.Run("withhold", func(t *testing.T) {
		fresh(t)
		h := f.startExecHeld(t, sess, keepW())
		f.app.Contract(t, heldWritesExecKey, "args:ApprovalsService.Answer#withhold", approvals.AnswerArgs{IDs: []string{h.req.Item.ID}, Approve: false})
		res := f.finish(t, h, false)
		if !res.IsError || !strings.Contains(text(res), "withheld the response") || strings.Contains(text(res), "kept") {
			t.Fatalf("result = %q, want the withheld text", text(res))
		}
		nothingStored(t)
	})

	t.Run("review timeout", func(t *testing.T) {
		fresh(t)
		h := f.startExecHeld(t, sess, keepW())
		res := wait(t, h.pending)
		if !res.IsError || !strings.Contains(text(res), "got no review within") || !strings.Contains(text(res), "was withheld") {
			t.Fatalf("result = %q, want the timed-out text", text(res))
		}
		nothingStored(t)
		if n := f.queueLen(t); n != 0 {
			t.Fatalf("queue = %d after the timeout, want 0", n)
		}
	})

	t.Run("exec turned off during the review", func(t *testing.T) {
		fresh(t)
		h := f.startExecHeld(t, sess, keepW())
		f.setExecTool(t, false)
		res := f.finish(t, h, true)
		if !res.IsError || !strings.Contains(text(res), "exec is turned off in Kira Space's Studio MCP settings while its output was in review") {
			t.Fatalf("result = %q, want the exec-off withhold", text(res))
		}
		nothingStored(t)
		f.setExecTool(t, true)
	})

	t.Run("client closes the session during the review", func(t *testing.T) {
		fresh(t)
		client := f.session(t)
		abandon, cancel := context.WithCancel(ctx)
		defer cancel()
		go func() {
			_, _ = client.CallTool(abandon, &mcp.CallToolParams{Name: "exec", Arguments: keepW()})
		}()
		testx.WaitUntil(t, 10*time.Second, func() bool { return f.stageNow(t) == "response" })
		cancel()
		testx.WaitUntil(t, 10*time.Second, func() bool { return f.queueLen(t) == 0 })
		nothingStored(t)
	})

	t.Run("name held by a user entry", func(t *testing.T) {
		fresh(t)
		user, err := f.put(t, testseam.KeepVariableArgs{
			Scope: externalScope, Name: "w", Value: []byte(`"mine"`), Secret: true, Origin: srv.URL,
			Source: keptvars.Source{Kind: keptvars.SourceUser, MCP: "exec", Tool: "exec", Request: "GET " + u, Client: "claude-code"},
		})
		if err != nil {
			t.Fatal(err)
		}
		h := f.startExecHeld(t, sess, keepW())
		res := f.finish(t, h, true)
		if res.IsError || !strings.Contains(text(res), `"tempNotSet":[{"name":"w","error":"`+tempNotSetUser+`"}]`) {
			t.Fatalf("result = %q, want tempNotSet naming w", text(res))
		}
		if strings.Contains(text(res), `"tempSet":[`) {
			t.Fatalf("result = %q, want no tempSet summary", text(res))
		}
		now, ok := f.keptValue(t, "w")
		if !ok || now.ID != user.ID || string(now.Value) != `"mine"` {
			t.Fatalf("w = %+v ok=%v, want the user's entry untouched", now.Meta, ok)
		}
		f.app.Contract(t, heldWritesExecKey, "result#userEntry", stable(text(res)))
	})

	t.Run("scope full", func(t *testing.T) {
		fresh(t)
		for i := 0; i < 64; i++ {
			f.keep(t, externalScope, fmt.Sprintf("e%d", i), "1")
		}
		before := f.keptNames(t, externalScope)
		h := f.startExecHeld(t, sess, keepW())
		res := f.finish(t, h, true)
		if res.IsError || !strings.Contains(text(res), `"tempNotSet":[{"name":"w","error":"too many temporary variables (64 per session)`) {
			t.Fatalf("result = %q, want tempNotSet for the full scope", text(res))
		}
		if after := f.keptNames(t, externalScope); strings.Join(after, ",") != strings.Join(before, ",") {
			t.Fatalf("kept changed from %d to %d names: something was evicted", len(before), len(after))
		}
		f.app.Contract(t, heldWritesExecKey, "result#scopeFull", stable(text(res)))
	})
}
