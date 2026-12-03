package dbmcpflow

import (
	"encoding/json"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Backend half of tests/ui/studio/e2e-settings-exec.spec.ts (contract e2e-settings-exec): a setting changed
// while an exec card or a held result waits. The review settings are read after the send and the exec
// switch after the card, so the answer meets the settings as they are then.

const settingsExecKey = "e2e-settings-exec"

type reviewOffer struct{ ReviewOffered, ReviewResult bool }

func offerOf(t *testing.T, it approvals.Item) reviewOffer {
	t.Helper()
	var o reviewOffer
	if err := json.Unmarshal(it.Payload, &o); err != nil {
		t.Fatal(err)
	}
	return o
}

func reviewPatch(c execcmd.ReviewClasses) *model.DbMcpPatch {
	m := map[string]execcmd.ReviewClasses{"curl": c}
	return &model.DbMcpPatch{ExecReview: &m}
}

func TestE2ESettingsExec(t *testing.T) {
	f := newFixture(t)
	srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
	opts := append(f.e2eOpts(srv.URL), urlMasks(srv.URL)...)
	get := execCurlArgs(envID, curlCmd("GET", execUsersURL(srv.URL)))
	post := execCurlArgs(envID, curlCmd("POST", srv.URL+"/echo", "--data "+sq(`{"a":1}`)))

	card := func(key string, args map[string]any) (chan callOutcome, pendingReq) {
		t.Helper()
		pending := callToolAsync(sess, "exec", args)
		req := f.pending(t)
		if req.Item.Kind != approvals.KindExecRun {
			t.Fatalf("%s: item kind = %s, want exec.run", key, req.Item.Kind)
		}
		f.app.Contract(t, settingsExecKey, "ApprovalsService.List#"+key, []approvals.Item{req.Item}, opts...)
		return pending, req
	}
	held := func(reason string) pendingReq {
		t.Helper()
		testx.WaitUntil(t, 10*time.Second, func() bool { return f.stageNow(t) == "response" })
		r := f.pending(t)
		if p := f.execReviewItem(t, r.Item); p.Reason != reason {
			t.Fatalf("held reason = %q, want %q", p.Reason, reason)
		}
		return r
	}

	t.Run("review off at the card, on while it waits", func(t *testing.T) {
		pending, req := card("step1", get)
		if o := offerOf(t, req.Item); !o.ReviewOffered || o.ReviewResult {
			t.Fatalf("offer = %+v, want review offered and off", o)
		}
		f.setDbMcp(t, settingsExecKey, "reviewOn", reviewPatch(execcmd.ReviewClasses{Read: true}))
		f.answerItems(t, true, req.Item.ID)
		h := held("setting")
		f.answer(t, true, h.RequestID)
		if res := wait(t, pending); res.IsError || !strings.Contains(text(res), "a@x.test") {
			t.Fatalf("result = %q, want the response after the send", text(res))
		}
	})

	t.Run("review on at the card, off while it waits", func(t *testing.T) {
		pending, req := card("step2", get)
		if o := offerOf(t, req.Item); !o.ReviewOffered || !o.ReviewResult {
			t.Fatalf("offer = %+v, want review offered and on", o)
		}
		f.setDbMcp(t, settingsExecKey, "reviewOff", reviewPatch(execcmd.ReviewClasses{}))
		f.answerItems(t, true, req.Item.ID)
		if res := wait(t, pending); res.IsError || !strings.Contains(text(res), "a@x.test") {
			t.Fatalf("result = %q, want the response with no review", text(res))
		}
		if n := f.queueLen(t); n != 0 {
			t.Fatalf("queue = %d, want no response item", n)
		}
	})

	t.Run("environment review written while the card waits", func(t *testing.T) {
		pending, req := card("step3", post)
		f.app.WriteAPIFile(t, devFile, []byte("name: Dev\ncolor: green\nagentReview:\n  write: review\nvariables:\n"+
			"  - name: base_url\n    value: "+srv.URL+"\n    agent: true\n"+
			"  - name: token\n    secret: ${secret:dev.token}\n    agent: true\n    agentHosts: [127.0.0.1]\n"))
		f.answerItems(t, true, req.Item.ID)
		h := held("setting")
		f.app.Contract(t, settingsExecKey, "ApprovalsService.List#step3held", []approvals.Item{h.Item}, opts...)
		f.answer(t, true, h.RequestID)
		if res := wait(t, pending); res.IsError {
			t.Fatalf("result = %q", text(res))
		}
	})

	t.Run("exec turned off while the card waits", func(t *testing.T) {
		sent := len(srv.Requests())
		pending, req := card("step4", post)
		patch := false
		f.setDbMcp(t, settingsExecKey, "toolOff", &model.DbMcpPatch{ExecTool: &patch})
		f.answerItems(t, true, req.Item.ID)
		res := wait(t, pending)
		const want = "exec is turned off in Kira Space's Studio MCP settings. Nothing ran."
		if !res.IsError || text(res) != want {
			t.Fatalf("result = %q, want %q", text(res), want)
		}
		if got := len(srv.Requests()); got != sent {
			t.Fatalf("server saw %d requests, want %d: the request was sent", got, sent)
		}
		f.app.Contract(t, settingsExecKey, "result#step4", text(res))
	})
}
