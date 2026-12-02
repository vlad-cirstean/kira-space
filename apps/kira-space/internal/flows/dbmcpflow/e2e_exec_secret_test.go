package dbmcpflow

import (
	"encoding/hex"
	"encoding/json"
	"net/url"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apivars"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/approvals"
)

const (
	sessionToken = "tok-e2e-session-7Q2xK"
	loginJSON    = `{"token":"` + sessionToken + `","account":"acct_42","orders":[11,12]}`
	execSecret   = "e2e-exec-secret"
)

func loginURL(base string) string {
	return base + "/raw?ct=" + url.QueryEscape("application/json") + "&hex=" + hex.EncodeToString([]byte(loginJSON))
}

// Backend half of tests/ui/studio/e2e-exec-secret.spec.ts (contract e2e-exec-secret): a login call keeps a
// session token as a secret; the user reveals it behind the local-auth gate while the result is held, a
// follow-up request reads it while the agent never sees it, and another origin cannot.
func TestE2EExecSecret(t *testing.T) {
	captureLog(t)
	f := newFixture(t)
	srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
	f.allowCurl(t)
	f.setExecReview(t, "curl", execcmd.ReviewClasses{Read: true, Write: true, Destructive: true})
	opts := append(f.e2eOpts(srv.URL), urlMasks(srv.URL)[1])
	var agent []string
	remember := func(res string) { agent = append(agent, res) }
	reveal := func(t *testing.T, requestID, name string, confirmed bool) (bridge.KeptReveal, error) {
		t.Helper()
		return f.app.W.KeptVars.RevealStaged(bridge.KeptRevealStagedArgs{RequestID: requestID, Name: name, Confirmed: confirmed})
	}
	// A plain value the user keeps by hand, so the pane lists both kinds.
	f.keep(t, externalScope, "account_id", `"acct_42"`)

	t.Run("login keeps a secret behind the review", func(t *testing.T) {
		args := execCurlArgs(envID, curlCmd("GET", loginURL(srv.URL)))
		args["keep"] = map[string]string{"session_token": ".token"}
		h := f.startExecHeld(t, sess, args)
		keep := h.held.Keep
		if len(keep) != 1 || keep[0].Name != "session_token" || !keep[0].Secret || keep[0].Preview != "" {
			t.Fatalf("Will keep = %+v, want the secret without a preview", keep)
		}
		if strings.Contains(h.held.Text, sessionToken) {
			t.Fatalf("held text = %q, want no token", h.held.Text)
		}
		if _, ok := f.keptValue(t, "session_token"); ok {
			t.Fatal("the secret was stored before Send")
		}
		sized := slices.Concat(opts, []flowharness.ContractOption{flowharness.Mask("rawBytes", "bytes")})
		f.app.Contract(t, execSecret, "ApprovalsService.List#review", []approvals.Item{h.req.Item}, sized...)
		f.app.Contract(t, execSecret, "DbMcpService.PendingResponse#review", stableHeld(h.held), opts...)

		if _, err := reveal(t, h.req.RequestID, "account_id", true); err == nil {
			t.Fatal("revealing a value that is not staged succeeded, want a refusal")
		}
		first, err := reveal(t, h.req.RequestID, "session_token", false)
		if err != nil || first.Outcome != apivars.OutcomeConfirmationRequired || first.Value != nil {
			t.Fatalf("unconfirmed reveal = %+v (%v), want confirmation required and no value", first, err)
		}
		f.app.Contract(t, execSecret, "args:KeptVarsService.RevealStaged#review", bridge.KeptRevealStagedArgs{RequestID: "<request>", Name: "session_token"})
		f.app.Contract(t, execSecret, "KeptVarsService.RevealStaged#confirmation", first)
		shown, err := reveal(t, h.req.RequestID, "session_token", true)
		if err != nil || shown.Outcome != apivars.OutcomeRevealed || shown.Value == nil || *shown.Value != sessionToken {
			t.Fatalf("confirmed reveal = %+v (%v), want the token", shown, err)
		}
		f.app.Contract(t, execSecret, "KeptVarsService.RevealStaged#review", shown)

		res := f.finish(t, h, true)
		remember(text(res))
		if res.IsError || strings.Contains(text(res), sessionToken) || !strings.Contains(text(res), `"name":"session_token","type":"string","items":0,"secret":true`) {
			t.Fatalf("result = %q, want a kept summary and no token", text(res))
		}
		tok, ok := f.keptValue(t, "session_token")
		if !ok || !tok.Secret || tok.Origin != srv.URL || string(tok.Value) != `"`+sessionToken+`"` {
			t.Fatalf("session_token = %+v ok=%v, want a secret bound to %s", tok.Meta, ok, srv.URL)
		}
		if _, err := reveal(t, h.req.RequestID, "session_token", true); err == nil {
			t.Fatal("staged reveal after Send succeeded, want a refusal")
		}
		list := text(callTool(t, sess, "list", map[string]any{"what": []string{"temp"}}))
		remember(list)
		if !strings.Contains(list, `"name":"session_token","type":"string","items":0,"secret":true`) || strings.Contains(list, sessionToken) {
			t.Fatalf("list (what: temp) = %s, want the secret by name and kind only", list)
		}
	})

	t.Run("the follow-up request reads both", func(t *testing.T) {
		f.setExecReview(t, "curl", execcmd.ReviewClasses{})
		f.patchRules(t, []execrules.Rule{})
		args := execCurlArgs(envID, curlCmd("GET", srv.URL+"/echo?account={{plain.account_id}}", hdr("Authorization", "Bearer {{secret.session_token}}")))
		pending := callToolAsync(sess, "exec", args)
		req := f.pending(t)
		var card struct {
			Request struct {
				Kept []struct {
					Name, Preview string
					Secret        bool
				}
			}
		}
		if err := json.Unmarshal(req.Item.Payload, &card); err != nil {
			t.Fatal(err)
		}
		if len(card.Request.Kept) != 2 {
			t.Fatalf("kept = %+v, want both variables", card.Request.Kept)
		}
		for _, k := range card.Request.Kept {
			switch {
			case k.Name == "session_token" && (!k.Secret || k.Preview != ""):
				t.Fatalf("session_token use = %+v, want secret without preview", k)
			case k.Name == "account_id" && (k.Secret || k.Preview != `"acct_42"`):
				t.Fatalf("account_id use = %+v, want plain with preview", k)
			}
		}
		ro := slices.Concat(opts, []flowharness.ContractOption{flowharness.Replace(f.keptID(t, externalScope, "session_token"), "kv_session_token"), flowharness.Replace(f.keptID(t, externalScope, "account_id"), "kv_account_id")})
		f.app.Contract(t, execSecret, "ApprovalsService.List#followup", []approvals.Item{req.Item}, ro...)
		f.answerItems(t, true, req.Item.ID)
		res := wait(t, pending)
		remember(text(res))
		if res.IsError || strings.Contains(text(res), sessionToken) {
			t.Fatalf("result = %q, want the echo without the token", text(res))
		}
		seen := srv.Requests()
		last := seen[len(seen)-1]
		if last.Header.Get("Authorization") != "Bearer "+sessionToken || !strings.Contains(last.Query, "account=acct_42") {
			t.Fatalf("server saw %+v, want the token in the header and the account in the query", last)
		}
	})

	t.Run("the secret stays with the origin that made it", func(t *testing.T) {
		other := strings.Replace(srv.URL, "127.0.0.1", "localhost", 1)
		sent := len(srv.Requests())
		res := callTool(t, sess, "exec", execCurlArgs(envID, curlCmd("GET", other+"/echo", hdr("Authorization", "Bearer {{secret.session_token}}"))))
		remember(text(res))
		if !res.IsError || !strings.Contains(text(res), `the temporary secret "session_token" belongs to `+srv.URL) || f.queueLen(t) != 0 || len(srv.Requests()) != sent {
			t.Fatalf("result = %q, queue %d, want a refusal before any card", text(res), f.queueLen(t))
		}
	})

	t.Run("Settings lists the kinds", func(t *testing.T) {
		list, err := f.app.W.KeptVars.List()
		if err != nil {
			t.Fatal(err)
		}
		var secretRow, plainRow *bridge.KeptEntryView
		for i := range list.Entries {
			switch list.Entries[i].Name {
			case "session_token":
				secretRow = &list.Entries[i]
			case "account_id":
				plainRow = &list.Entries[i]
			}
		}
		if secretRow == nil || !secretRow.Secret || secretRow.Preview != "" || secretRow.Origin != srv.URL || plainRow == nil || plainRow.Secret || plainRow.Preview != `"acct_42"` {
			t.Fatalf("list = %+v, want the secret without preview and the plain value with one", list.Entries)
		}
		ro := slices.Concat(opts, []flowharness.ContractOption{flowharness.Replace(secretRow.ID, "kv_session_token"), flowharness.Replace(plainRow.ID, "kv_account_id")})
		f.app.Contract(t, execSecret, "KeptVarsService.List#kinds", list, ro...)
		f.app.Contract(t, execSecret, "args:KeptVarsService.Reveal#kinds", bridge.KeptRevealArgs{ID: "kv_session_token", Confirmed: true})
		got, err := f.app.W.KeptVars.Reveal(bridge.KeptRevealArgs{ID: secretRow.ID, Confirmed: true})
		if err != nil || got.Value == nil || *got.Value != sessionToken {
			t.Fatalf("Reveal = %+v (%v), want the token", got, err)
		}
		f.app.Contract(t, execSecret, "KeptVarsService.Reveal#kinds", got)
	})

	t.Run("the token is nowhere the agent or the app records", func(t *testing.T) {
		f.noLeak(t, sessionToken, agent...)
	})
}
