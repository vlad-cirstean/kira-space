package dbmcp

import (
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentapi"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

const (
	reviewBySetting   = "setting"
	reviewByRequested = "requested"
)

// execReviewMeta is what the review item shows beside the held output; never the output itself.
type execReviewMeta struct {
	// Status and StatusText are the HTTP response (curl); ExitCode the command's exit (kubectl).
	Status     int
	StatusText string
	ExitCode   *int
	Reason     string
}

// execReviewSetting says whether dbMcp.execReview holds a tool's result for the effect. A curl environment's
// agentReview overrides it per class: inherit reads the leaf.
func (s *Server) execReviewSetting(tool string, e execcmd.Effect, env agentapi.EnvInfo) bool {
	if tool == "curl" {
		v := env.Review.Write
		if e == execcmd.Read {
			v = env.Review.Read
		}
		switch v {
		case "review":
			return true
		case "send":
			return false
		}
	}
	if s.cfg.Exec == nil || s.cfg.Exec.Review == nil {
		return false
	}
	return s.cfg.Exec.Review()[tool].For(e)
}

// execReviewFor is the one place that decides whether an output is held; the setting wins over the
// approver's tick for the reason.
func (s *Server) execReviewFor(tool string, e execcmd.Effect, env agentapi.EnvInfo, requested bool) (on bool, reason string) {
	switch {
	case s.execReviewSetting(tool, e, env):
		return true, reviewBySetting
	case requested:
		return true, reviewByRequested
	}
	return false, ""
}

// execHeldCall words a held kubectl result.
func execHeldCall(res execcmd.Result, e execcmd.Effect) heldCall {
	what := res.Binary + " " + res.Verb
	return heldCall{
		noun:     "result",
		withheld: "of this " + what, abandoned: "of the " + what,
		ran: "the " + what + " command ran", bigRan: "the " + what + " command ran",
		deniedRan: "it ran", abandonedRan: "the command ran",
		none: "no output", redo: "rerun", waiting: "commands",
		narrow: "Ask for less: narrow the selector, add select, or shorten the tail.", stays: "changes",
		read: e == execcmd.Read,
	}
}

// curlHeldCall words a held curl response.
func curlHeldCall(p agentapi.Planned, e execcmd.Effect) heldCall {
	req := p.Method + " " + p.Host
	return heldCall{
		noun:     "response",
		withheld: "to " + req, abandoned: "to " + req,
		ran: fmt.Sprintf("the %s request was sent", req), bigRan: fmt.Sprintf("the %s request was sent", req),
		deniedRan: "the request was sent", abandonedRan: "the request was sent",
		none: "no response", redo: "resend", waiting: "requests",
		narrow: "Ask for less: narrow the request, add --max-filesize, or reduce the response with select.", stays: "effects",
		read: e == execcmd.Read,
	}
}

// execDelivery is a finished result on its way to the agent.
type execDelivery struct {
	// build renders the agent's result; saved and failed are the keep outcome known after the review.
	build func(saved []keptSummary, failed []keptFailure) (*mcp.CallToolResult, any, error)
	// kept holds the staged keep values until the result is final; nil without keep.
	kept *keptRun
	// failedKeeps are the names refused before anything was staged.
	failedKeeps []keptFailure
	// held words the refusal when the user withholds the result.
	held heldCall
	// review is the hold decision and why; meta is what the item shows.
	review     bool
	reason     string
	meta       execReviewMeta
	keepSrc    keptvars.Source
	keepOrigin string
	recheck    func() string
	// write puts the result in the command's redirect target; deliver calls it once the review lets the result go.
	write func() error
	api   *agentapi.Planned
}

// deliver holds the result for review when asked, then stores the staged keep values and returns it. The
// staged values are dropped on every way out but the final one.
func (r execRun) deliver(d execDelivery) (*mcp.CallToolResult, any, error) {
	defer d.kept.drop()
	res, out, err := d.build(nil, d.failedKeeps)
	if d.review {
		if refusal := r.hold(d, res, err); refusal != "" {
			return errResult(refusal)
		}
	}
	if d.write != nil {
		if werr := d.write(); werr != nil {
			return errResult("the command ran, but its output was not written: " + werr.Error())
		}
	}
	if d.kept != nil && r.ctx.Err() == nil {
		saved, failed, _ := d.kept.commit(d.keepSrc, d.keepOrigin)
		if len(saved)+len(failed) > 0 {
			return d.build(saved, append(append([]keptFailure{}, d.failedKeeps...), failed...))
		}
	}
	return res, out, err
}

// hold raises the response item and waits. A non-empty string is the refusal text. The text lives only in
// the broker entry and this goroutine, as for every held result.
func (r execRun) hold(d execDelivery, res *mcp.CallToolResult, err error) string {
	held := ApprovalResponse{IsError: true, Requested: d.reason == reviewByRequested}
	if res != nil {
		held.IsError = res.IsError
		held.Text = resultText(res)
	} else if err != nil {
		held.Text = err.Error()
	}
	held.Bytes = len(held.Text)
	if d.kept != nil {
		held.Keep = d.kept.stagedViews()
		held.staged = d.kept
	}
	meta := d.meta
	meta.Reason = d.reason
	req := r.request(ApprovalRequest{
		Exec: &ApprovalExec{Plan: r.plan, Declared: r.declared, API: d.api, Select: r.selectExpr, Keeps: r.keepNames()},
	})
	req.Subject, req.ExecReview = approvals.KindExecResponse, &meta
	if d.api != nil {
		req.ConnectionName, req.Kind, req.Statement = d.api.Host, "http", d.api.Method+" "+d.api.URL
	} else {
		req.Kind, req.Statement = "kubernetes", argvText(r.cmd.Argv)
		req.ConnectionName = r.plan.Stages[0][0].Context
		if res := r.plan.Stages[0][0]; !r.plan.Outside && res.Binary != "kubectl" {
			req.Kind, req.ConnectionName = res.Binary, res.RuleTarget()
			if req.ConnectionName == "" {
				req.ConnectionName = res.Binary
			}
		}
	}
	return r.s.holdResult(r.ctx, req, held, d.held, d.recheck)
}

// recheckExecHeld is why an approved output must still be withheld, "" when it may go: exec was turned off
// while the review waited. A rule that changed meanwhile refuses too.
func (r execRun) recheckExecHeld(c heldCall) func() string {
	return func() string {
		if !r.s.execEnabled() {
			return c.suffix(fmt.Sprintf("the %s command ran, but %s while its output was in review, so it was withheld.", r.plan.Stages[0][0].Binary, execOff))
		}
		if res := r.plan.Stages[0][0]; !r.plan.Outside && res.Binary != "curl" {
			if d, err := r.decide(res); err != nil || d.Action == execcmd.Deny {
				return c.suffix("the " + res.Binary + " command ran, but an exec rule denied it while its output was in review, so it was withheld.")
			}
		}
		return ""
	}
}
