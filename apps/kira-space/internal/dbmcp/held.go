package dbmcp

import (
	"context"
	"fmt"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// heldCall names a call held for review so tool families share one refusal template.
type heldCall struct {
	// noun is what the user withholds: "result" or "response".
	noun string
	// withheld and abandoned finish "the user withheld the <noun>" and "before the <noun> was
	// reviewed".
	withheld, abandoned string
	// ran is the call as subject and verb; bigRan is the too-large form.
	ran, bigRan string
	// deniedRan and abandonedRan say that the call already happened.
	deniedRan, abandonedRan string
	// none is what the agent does not get: "no rows", "no response", "no data".
	none string
	// redo is the verb the agent must not repeat: "rerun" or "resend".
	redo string
	// waiting names the queue that is full: "queries", "requests", "reads".
	waiting string
	// narrow is the too-large hint for a read.
	narrow string
	// stays says what a write leaves behind: "changes" or "effects".
	stays string
	// read marks a call with no lasting effect: it gets no "stays" suffix.
	read bool
}

// suffix tells the agent not to repeat a write; reads get none.
func (c heldCall) suffix(msg string) string {
	if c.read {
		return msg
	}
	msg += fmt.Sprintf(" Its %s stay.", c.stays)
	if !strings.Contains(msg, "not "+c.redo) {
		msg += fmt.Sprintf(" Do not %s it.", c.redo)
	}
	return msg
}

// holdResult waits on the response-stage review: "" means sent, else refusal text; held text never
// leaves the broker entry and this goroutine.
func (s *Server) holdResult(ctx context.Context, req ApprovalRequest, held ApprovalResponse, c heldCall, recheck func() string) string {
	req.Stage = ApprovalStageResponse
	req.Response = &held
	// The response stage reviews the result, not the agent's request for the call.
	req.AgentNote = ""
	if req.Reason == ApprovalReasonConfirm {
		req.Reason = ApprovalReasonPermission
	}
	outcome := s.cfg.Approvals.Request(ctx, req)
	if outcome == ApprovalApproved {
		if recheck == nil {
			return ""
		}
		return recheck()
	}
	return heldRefusalText(outcome, c, held.Bytes)
}

// heldRefusalText is app-authored text for an unsent result, never data; the call already happened.
func heldRefusalText(outcome ApprovalOutcome, c heldCall, size int) string {
	switch outcome {
	case ApprovalDenied:
		return c.suffix(fmt.Sprintf("the user withheld the %s %s; %s, but you get %s. Do not %s it to get the %s another way.", c.noun, c.withheld, c.deniedRan, c.none, c.redo, c.noun))
	case ApprovalTooLarge:
		msg := fmt.Sprintf("%s, but its %s is %.1f MB, over the %d MB review limit, so it was withheld unseen.", c.bigRan, c.noun, float64(size)/(1<<20), maxHeldResultBytes>>20)
		if c.read {
			return msg + " " + c.narrow
		}
		return c.suffix(msg)
	case ApprovalHeldFull:
		return c.suffix(fmt.Sprintf("%s, but too many results are waiting for the user's review, so its %s was withheld. Do not %s it.", c.ran, c.noun, c.redo))
	case ApprovalTimedOut:
		return c.suffix(fmt.Sprintf("%s, but its %s got no review within %s and was withheld.", c.ran, c.noun, approvalWindow()))
	case ApprovalAbandoned:
		return c.suffix(fmt.Sprintf("the Studio MCP server stopped before the %s %s was reviewed; %s and its %s was withheld.", c.noun, c.abandoned, c.abandonedRan, c.noun))
	case ApprovalQueueFull:
		return c.suffix(fmt.Sprintf("%s, but too many %s are waiting for approval, so its %s was withheld. Do not %s it.", c.ran, c.waiting, c.noun, c.redo))
	}
	return c.suffix(fmt.Sprintf("%s, but its %s was not approved.", c.ran, c.noun))
}

func dbHeldCall(rv queryResolution) heldCall {
	name := rv.summary.Name
	return heldCall{
		noun:     "result",
		withheld: fmt.Sprintf("of this query on %q", name), abandoned: fmt.Sprintf("of the query against %q", name),
		ran: fmt.Sprintf("query against %q ran", name), bigRan: fmt.Sprintf("the query on %q ran", name),
		deniedRan: "it ran", abandonedRan: "the query ran",
		none: "no rows", redo: "rerun", waiting: "queries",
		narrow: "Ask for fewer rows or columns.", stays: "changes",
		read: rv.class == adapters.ClassRead,
	}
}
