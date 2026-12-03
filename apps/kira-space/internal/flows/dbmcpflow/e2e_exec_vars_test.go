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

// Backend half of tests/ui/studio/e2e-exec-vars.spec.ts (contract e2e-exec-vars): saved variables fill an exec
// curl request through {{plain.name}} and {{secret.name}}. The card shows the reference where a value is
// stored and its use in the request, never a secret; the send carries both values and the agent sees neither
// secret. kubectl arguments do not template: a reference there is a literal argument.

const execVarsKey = "e2e-exec-vars"

func TestE2EExecVars(t *testing.T) {
	captureLog(t)
	f := newFixture(t)
	srv, sess, envID := f.execSetup(t, "127.0.0.1", false)
	opts := append(f.e2eOpts(srv.URL), urlMasks(srv.URL)...)
	f.keep(t, externalScope, "region", `"eu"`)
	if _, err := f.app.W.Kept.Put(keptvars.Put{Scope: externalScope, Name: "sig", Value: json.RawMessage(`"sig-eu-7Q2"`), Secret: true, Origin: srv.URL, Source: keptSource}); err != nil {
		t.Fatal(err)
	}

	t.Run("plain and secret references fill the request", func(t *testing.T) {
		args := execCurlArgs(envID, curlCmd("GET", srv.URL+"/echo?r={{plain.region}}", hdr("X-Sig", "{{secret.sig}}")))
		pending := callToolAsync(sess, "exec", args)
		req := f.pending(t)
		var card struct {
			Request struct {
				URL  string
				Kept []struct {
					Name   string
					Secret bool
				}
			}
		}
		if err := json.Unmarshal(req.Item.Payload, &card); err != nil {
			t.Fatal(err)
		}
		names := []string{}
		for _, k := range card.Request.Kept {
			names = append(names, k.Name)
		}
		slices.Sort(names)
		if !slices.Equal(names, []string{"region", "sig"}) || !strings.Contains(card.Request.URL, "{{plain.region}}") || strings.Contains(string(req.Item.Payload), "sig-eu-7Q2") {
			t.Fatalf("card = %s, want both uses listed, the reference in the URL and no secret", req.Item.Payload)
		}
		ro := append(slices.Clip(opts), flowharness.Replace(f.keptID(t, externalScope, "region"), "kv_region"), flowharness.Replace(f.keptID(t, externalScope, "sig"), "kv_sig"))
		f.app.Contract(t, execVarsKey, "ApprovalsService.List#curl", []approvals.Item{req.Item}, ro...)
		f.answerItems(t, true, req.Item.ID)
		res := wait(t, pending)
		if res.IsError || strings.Contains(text(res), "sig-eu-7Q2") {
			t.Fatalf("result = %q, want the response without the secret", text(res))
		}
		seen := srv.Requests()
		last := seen[len(seen)-1]
		if last.Header.Get("X-Sig") != "sig-eu-7Q2" || last.Query != "r=eu" {
			t.Fatalf("server saw %+v, want both values sent", last)
		}
	})

	t.Run("a secret in the plain namespace is refused before any card", func(t *testing.T) {
		res := callTool(t, sess, "exec", execCurlArgs(envID, curlCmd("GET", srv.URL+"/echo", hdr("X-Sig", "{{plain.sig}}"))))
		if !res.IsError || !strings.Contains(text(res), "secret") || f.queueLen(t) != 0 || strings.Contains(text(res), "sig-eu-7Q2") {
			t.Fatalf("result = %q, queue %d, want a refusal naming the kind", text(res), f.queueLen(t))
		}
	})
}
