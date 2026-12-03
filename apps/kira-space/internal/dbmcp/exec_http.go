package dbmcp

import (
	"context"
	"fmt"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentapi"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// curlNeedsApproval says whether a curl request waits for the user: an ask rule always, an allow rule never;
// otherwise always, unless the environment lets body-less reads through.
func curlNeedsApproval(p agentapi.Planned) bool {
	if p.AskByRule {
		return true
	}
	if p.AllowedByRule {
		return false
	}
	return !(p.Env.AutoApproveReads && isReadMethod(p.Method) && !p.HasBody())
}

// execKeptSource is where a value typed or kept by this curl request comes from.
func execKeptSource(ctx context.Context, plan agentapi.Planned) keptvars.Source {
	o := originFrom(ctx)
	req, _ := capUTF8(plan.Method+" "+plan.URL, 512)
	return keptvars.Source{
		Kind: keptvars.SourceScript, MCP: "exec", Tool: "exec", Request: req,
		Client: o.Client, TaskID: o.TaskID, SessionID: o.SessionID,
	}
}

// settleExecInputs stores what the user typed, then plans again so the plan binds the entries' ids. The
// refusal is non-empty when a value could not be kept or the request no longer plans.
func (s *Server) settleExecInputs(ctx context.Context, in *agentapi.Input, plan agentapi.Planned, supplied SuppliedInputs) ([]agentapi.InputStatus, agentapi.Planned, string) {
	if len(plan.Inputs) == 0 {
		supplied.Wipe()
		return nil, plan, ""
	}
	statuses, err := s.keepInputsFrom(ctx, execKeptSource(ctx, plan), plan, supplied)
	if err != nil {
		return nil, plan, err.Error()
	}
	next, err := s.cfg.API.Plan(*in)
	if err != nil {
		return nil, plan, err.Error()
	}
	s.fillReused(ctx, statuses)
	return statuses, next, ""
}

// curlInput maps a parsed curl command to the API service input.
func (r execRun) curlInput() agentapi.Input {
	cr := r.plan.Stages[0][0].Curl
	follow := cr.Follow
	in := agentapi.Input{
		EnvironmentID: r.environmentID, Method: cr.Method, URL: cr.URL, Body: cr.Body, Scope: keptScope(r.ctx),
		FollowRedirects: &follow, TimeoutSeconds: cr.TimeoutSeconds, MaxResponseBytes: cr.MaxResponseBytes,
		Inputs: inputDecls(r.inputs),
	}
	for _, f := range cr.Form {
		in.Form = append(in.Form, agentapi.NameValue{Name: f.Name, Value: f.Value})
	}
	hasType := false
	for _, h := range cr.Headers {
		in.Headers = append(in.Headers, agentapi.NameValue{Name: h.Name, Value: h.Value})
		hasType = hasType || strings.EqualFold(h.Name, "content-type")
	}
	if cr.Body != "" && !hasType {
		in.ContentType = "application/json"
	}
	if r.sel != nil || r.keeps != nil {
		in.ScriptBodyBytes, in.TailCap = agentapi.MaxScriptBodyBytes, true
	}
	return in
}

// curlApprove raises the card when the rules, a missing input or the agent's confirm ask for one. A non-nil
// result ends the call.
func (r execRun) curlApprove(ap agentapi.Planned) (supplied SuppliedInputs, requested bool, res *mcp.CallToolResult) {
	s := r.s
	requested = r.review
	// A missing input forces the card whatever the rules say: the card is the only place the value is typed.
	policyAsks := curlNeedsApproval(ap) || ap.MissingInputs() > 0
	if !policyAsks && r.confirm == "" {
		return supplied, requested, nil
	}
	req := r.request(ApprovalRequest{
		ConnectionName: ap.Host, Kind: "http", Statement: ap.Method + " " + ap.URL,
		Exec:        &ApprovalExec{Plan: r.plan, Declared: r.declared, API: &ap, Select: r.selectExpr, Keeps: r.keepNames()},
		OfferReview: true, ReviewOn: s.execReviewSetting("curl", r.plan.Effect, ap.Env),
		KeepMinutes: s.keepMinutes(), Inputs: approvalInputsOf(ap),
	})
	ans, refused := r.ask(req, policyAsks, ap.Kept)
	if refused != nil {
		return supplied, requested, withNoValueKept(refused, ap)
	}
	// The card may have waited a long time: the switch is read again before anything is sent.
	if !s.execEnabled() {
		ans.supplied.Wipe()
		off, _, _ := errResult(execOff + ". " + execNothingRan)
		return supplied, requested, withNoValueKept(off, ap)
	}
	// A deny rule added while the card waited wins over the approval.
	if _, perr := s.cfg.API.Plan(r.curlInput()); perr != nil {
		ans.supplied.Wipe()
		denied, _, _ := errResult(perr.Error())
		return supplied, requested, withNoValueKept(denied, ap)
	}
	return ans.supplied, requested || ans.requested, nil
}

func (r execRun) curl() (*mcp.CallToolResult, any, error) {
	s := r.s
	if s.cfg.API == nil {
		return errResult("curl needs the API service, which is not available here. " + execNothingRan)
	}
	in := r.curlInput()
	ap, err := s.cfg.API.Plan(in)
	if err != nil {
		return errResult(err.Error())
	}
	supplied, requested, refused := r.curlApprove(ap)
	if refused != nil {
		return refused, nil, nil
	}
	statuses, ap, refusal := s.settleExecInputs(r.ctx, &in, ap, supplied)
	if refusal != "" {
		return errResult(refusal)
	}
	in.Recorded = true
	note := execcmd.OpNote{
		Binary: "curl", Target: ap.Host, Command: ap.Method + " " + ap.URL, Source: "MCP exec", TaskID: r.origin.TaskID,
		Cap: s.execCap(r.cmd.Argv),
	}
	var raw agentapi.Result
	started := time.Now()
	err = s.cfg.Exec.Recorder.Record(r.ctx, note, func(ctx context.Context) error {
		var serr error
		if raw, serr = s.cfg.API.Send(ctx, in, &ap); serr != nil && ctx.Err() != nil {
			serr = fmt.Errorf("%w: %v", context.Cause(ctx), serr)
		}
		if serr != nil || len(r.cmd.Redirects) == 0 {
			return serr
		}
		// A `> FILE` takes the response body the same way every exec path does. A binary body is not text.
		if raw.Binary {
			return fmt.Errorf("the request was sent (HTTP %d), but its response is binary: %s is not written. Drop the redirect", raw.Status, r.cmd.Redirects[0].Path)
		}
		if cerr := execcmd.CheckRedirect(r.cmd, execcmd.Output{Truncated: raw.Truncated}); cerr != nil {
			return fmt.Errorf("the request was sent (HTTP %d), but its response was not written: %w", raw.Status, cerr)
		}
		return nil
	})
	if err != nil {
		// A cancelled request has no usable body, so a stop returns the sentence alone.
		if res, ok := r.stoppedResult(err, time.Since(started), note.Cap, execOutput{}); ok {
			return res, nil, nil
		}
		return errResult(err.Error())
	}
	// The environment's agentReview may have changed while the card waited or the request ran.
	if fresh, perr := s.cfg.API.Plan(in); perr == nil {
		ap.Env = fresh.Env
	}
	if (r.sel != nil || r.keeps != nil) && raw.Binary {
		return errResult(s.maskText(raw, fmt.Sprintf("select and keep need a text response; this one is binary. The request was sent (HTTP %d).", raw.Status)))
	}
	// A `> FILE` takes the response body, written only once the review lets the result go.
	var write func() error
	if len(r.cmd.Redirects) > 0 {
		taken := execcmd.Output{Stdout: raw.Body, Truncated: raw.Truncated}
		raw.Body = ""
		write = func() error { _, werr := execcmd.ApplyRedirect(r.cmd, taken); return werr }
	}
	d := r.curlDelivery(ap, raw, statuses)
	d.write = write
	d.held = curlHeldCall(ap, r.plan.Effect)
	d.review, d.reason = s.execReviewFor("curl", r.plan.Effect, ap.Env, requested)
	d.recheck = r.recheckExecHeld(d.held)
	return r.deliver(d)
}

// curlDelivery applies keep and select to a sent response and builds what the agent gets.
func (r execRun) curlDelivery(ap agentapi.Planned, raw agentapi.Result, statuses []agentapi.InputStatus) execDelivery {
	s := r.s
	kr := keepResult{mask: noMask}
	if r.keeps != nil {
		request, _ := capUTF8(ap.Method+" "+ap.URL, 512)
		kr = r.keep(raw.Body, request, ap.Origin, raw.Status >= 200 && raw.Status < 300, fmt.Sprintf("not kept: HTTP %d, keep needs a 2xx response", raw.Status))
	}
	mask := func(t string) string { return kr.mask(s.maskText(raw, t)) }
	var selected *execcmd.SelectResult
	var selErr error
	if r.sel != nil {
		var res execcmd.SelectResult
		if res, selErr = execcmd.Select(r.ctx, r.sel, raw.Body, raw.Truncated); selErr == nil {
			selected = &res
		}
	}
	return execDelivery{
		kept: kr.staged, failedKeeps: kr.failed, keepSrc: kr.src, keepOrigin: kr.origin, api: &ap,
		meta: execReviewMeta{Status: raw.Status, StatusText: raw.StatusText},
		build: func(saved []keptSummary, failed []keptFailure) (*mcp.CallToolResult, any, error) {
			switch {
			case selErr != nil:
				return errResult(mask(fmt.Sprintf("select failed: %s. The request was sent (HTTP %d); its response is not returned.", selErr, raw.Status)))
			case selected != nil:
				return selectResult(execSelected{SelectResult: *selected, Status: raw.Status, Inputs: statuses, TempSet: saved, TempNotSet: failed}, mask)
			}
			shown := raw
			if r.keeps != nil {
				shown = remask(raw, mask)
			}
			return apiAgentResult(nil, apiOutcome{Raw: shown, Inputs: statuses}, saved, failed, nil)
		},
	}
}

// apiResponsePayload is a curl review item's snapshot payload. It fans out to every Studio window, so it
// carries no body, text or raw response.
type apiResponsePayload struct {
	Method      string         `json:"method"`
	URL         string         `json:"url"`
	Host        string         `json:"host"`
	Environment *apiEnvPayload `json:"environment"`
	Status      int            `json:"status"`
	StatusText  string         `json:"statusText"`
	IsError     bool           `json:"isError"`
	Scripted    bool           `json:"scripted"`
	Bytes       int            `json:"bytes"`
	RawBytes    int            `json:"rawBytes"`
	Class       string         `json:"class"`
	Reason      string         `json:"reason"`
	// Masked names the secret variables the request masker hid in the held text; never a value.
	Masked []string `json:"masked"`
	// Request is the request as the prompt showed it, for the review's collapsed Request section.
	Request apiRequestView `json:"request"`
}

// apiRequestView is the part of the prompt's payload a review repeats: the headers and body the request
// carried, the variables it used and the kept values it read. The query rides in the URL.
type apiRequestView struct {
	Headers   []apiHeaderPayload `json:"headers"`
	Body      *apiBodyPayload    `json:"body"`
	Variables []agentapi.VarUse  `json:"variables"`
	Kept      []agentapi.KeptUse `json:"kept,omitempty"`
}

func apiResponsePayloadOf(p *agentapi.Planned, held *ApprovalResponse, status int, statusText string, read bool, reason string) apiResponsePayload {
	if p == nil {
		p = &agentapi.Planned{}
	}
	if held == nil {
		held = &ApprovalResponse{}
	}
	out := apiResponsePayload{
		Method: p.Method, URL: p.URL, Host: p.Host, Status: status, StatusText: statusText,
		IsError: held.IsError, Scripted: held.Script != nil, Bytes: len(held.Text), RawBytes: len(held.Raw),
		Class: "write", Reason: reason, Masked: maskedNames(p),
	}
	prompt := apiPayloadOf(p)
	out.Request = apiRequestView{Headers: prompt.Headers, Body: prompt.Body, Variables: prompt.Variables, Kept: prompt.Kept}
	if read {
		out.Class = "read"
	}
	if p.Env.ID != "" {
		out.Environment = &apiEnvPayload{ID: p.Env.ID, Name: p.Env.Name, Color: p.Env.Color}
	}
	return out
}
