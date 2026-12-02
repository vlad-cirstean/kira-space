package dbmcp

import (
	"cmp"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentapi"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/internal/approvals"
)

// ApprovalExec is what an exec.run item shows: the classified plan, what the agent declared, the
// kube server of the --context and, for a curl stage, the planned request (headers masked).
type ApprovalExec struct {
	Plan     execcmd.Plan
	Declared string
	Server   string
	API      *agentapi.Planned
	// Select is the jq filter the agent asked for, shown on the card.
	Select string
	// Keeps are the kept variable names the call stores; never their filters' values.
	Keeps []string
}

// first is the one stage a run executes; empty for a plan with none.
func (e *ApprovalExec) first() execcmd.Result {
	if len(e.Plan.Stages) == 0 || len(e.Plan.Stages[0]) == 0 {
		return execcmd.Result{}
	}
	return e.Plan.Stages[0][0]
}

// title is the router title: the renderer summary, with the cluster for kubectl.
func (e *ApprovalExec) title() string {
	if e.Plan.Outside {
		return e.Plan.Summary
	}
	if r := e.first(); r.RuleTarget() != "" {
		return r.Summary + " (" + r.RuleTarget() + ")"
	}
	return e.Plan.Summary
}

type execStagePayload struct {
	Binary  string           `json:"binary"`
	Effect  string           `json:"effect"`
	Summary string           `json:"summary"`
	Details []execcmd.Detail `json:"details"`
	// Raw is the command as one shell-quoted line and View its tokens; both are built from the argv that
	// runs, with credential-shaped curl values masked. View is null when the walk refuses the argv.
	Raw  string        `json:"raw"`
	View *execcmd.View `json:"view"`
}

// commandView builds the raw line and view of a stage's final argv. A curl command without a view has no
// raw line: its literal header values could be a token.
func commandView(argv []string, curl bool) (string, *execcmd.View) {
	if v, ok := execcmd.ViewOf(argv); ok {
		return v.Raw, &v
	}
	if curl {
		return "", nil
	}
	q := make([]string, len(argv))
	for i, a := range argv {
		q[i] = execcmd.ShellQuote(a)
	}
	return strings.Join(q, " "), nil
}

type execPayload struct {
	Effect   string `json:"effect"`
	Summary  string `json:"summary"`
	Declared string `json:"declared"`
	Outside  bool   `json:"outside"`
	Raw      string `json:"raw"`
	// Notes are the consequence notes of an outside command, by lexical match.
	Notes   []execcmd.Note       `json:"notes"`
	Context string               `json:"context"`
	Repo    string               `json:"repo"`
	Server  string               `json:"server"`
	Stages  [][]execStagePayload `json:"stages"`
	Request *apiPayload          `json:"request"`
	Select  string               `json:"select,omitempty"`
	Keeps   []string             `json:"keeps,omitempty"`
	// ReviewOffered shows "review the result"; ReviewResult says the settings already do.
	ReviewOffered bool `json:"reviewOffered"`
	ReviewResult  bool `json:"reviewResult"`
}

// execResponsePayload is the review item's snapshot payload. It fans out to every Studio window, so it
// carries no output text, body or raw response.
type execResponsePayload struct {
	Tool    string `json:"tool"`
	Summary string `json:"summary"`
	Effect  string `json:"effect"`
	Context string `json:"context"`
	Server  string `json:"server"`
	// View is the command as the card shows it; null for curl, whose request is in Response.
	View      *execcmd.View `json:"view"`
	Select    string        `json:"select,omitempty"`
	Keeps     []string      `json:"keeps,omitempty"`
	IsError   bool          `json:"isError"`
	Bytes     int           `json:"bytes"`
	Requested bool          `json:"requested"`
	Reason    string        `json:"reason"`
	ExitCode  *int          `json:"exitCode"`
	// Response is the HTTP response facts for curl, in the api.response shape.
	Response *apiResponsePayload `json:"response"`
}

func execResponseParts(r ApprovalRequest) (approvals.Target, approvals.Operation, []byte) {
	e := r.Exec
	if e == nil {
		e = &ApprovalExec{}
	}
	held, meta := r.Response, r.ExecReview
	if held == nil {
		held = &ApprovalResponse{}
	}
	if meta == nil {
		meta = &execReviewMeta{}
	}
	res := e.first()
	p := execResponsePayload{
		Tool: res.Binary, Summary: e.Plan.Summary, Effect: string(e.Plan.Effect), Context: res.Context, Server: e.Server,
		Select: e.Select, Keeps: e.Keeps, IsError: held.IsError, Bytes: len(held.Text),
		Requested: held.Requested, Reason: meta.Reason, ExitCode: meta.ExitCode,
	}
	if e.API != nil {
		resp := apiResponsePayloadOf(e.API, held, meta.Status, meta.StatusText, e.Plan.Effect == execcmd.Read, meta.Reason)
		resp.Class = string(e.Plan.Effect)
		p.Response = &resp
	} else if res.Curl == nil {
		_, p.View = commandView(res.Argv, false)
	}
	target, op, _ := execItemParts(ApprovalRequest{Exec: e})
	return target, op, mustJSON(p)
}

func execItemParts(r ApprovalRequest) (approvals.Target, approvals.Operation, []byte) {
	e := r.Exec
	if e == nil {
		e = &ApprovalExec{}
	}
	p := execPayload{
		Effect: string(e.Plan.Effect), Summary: e.Plan.Summary, Declared: e.Declared,
		Outside: e.Plan.Outside, Raw: e.Plan.Raw, Server: e.Server, Select: e.Select, Keeps: e.Keeps, Stages: [][]execStagePayload{},
		Notes: append([]execcmd.Note{}, e.Plan.Notes...),
	}
	for _, stage := range e.Plan.Stages {
		out := make([]execStagePayload, 0, len(stage))
		for _, res := range stage {
			sp := execStagePayload{Binary: res.Binary, Effect: string(res.Effect), Summary: res.Summary, Details: res.Details}
			sp.Raw, sp.View = commandView(res.Argv, res.Curl != nil)
			if sp.Details == nil {
				sp.Details = []execcmd.Detail{}
			}
			out = append(out, sp)
		}
		p.Stages = append(p.Stages, out)
	}
	p.ReviewOffered, p.ReviewResult = r.OfferReview, r.ReviewOn
	res := e.first()
	p.Context, p.Repo = res.Context, strings.TrimPrefix(strings.TrimPrefix(res.Repo, e.Server), "/")
	target := approvals.Target{Name: "Unclassified command", Kind: "exec", Location: ""}
	switch {
	case e.Plan.Outside:
	case res.Curl != nil && e.API != nil:
		target, _ = apiTargetOp(e.API)
		req := apiPayloadOf(e.API)
		req.Inputs = apiInputsPayload(e.API, r.KeepMinutes)
		if req.Inputs == nil {
			req.Inputs = []apiInputPayload{}
		}
		p.Request = &req
	case res.Binary == "docker" && res.Context != "":
		target = approvals.Target{Name: res.Context, Kind: "docker", Location: e.Server}
	case res.Binary == "git" && res.Repo != "":
		target = approvals.Target{Name: res.Repo, Kind: "git", Location: e.Server}
	case res.Binary == "gh" && res.Repo != "":
		target = approvals.Target{Name: cmp.Or(p.Repo, res.Repo), Kind: "github", Location: e.Server}
	case res.Context != "":
		target = approvals.Target{Name: res.Context, Kind: "kubernetes", Location: e.Server}
	case res.Binary == "kubectl":
		target = approvals.Target{Name: "kubectl", Kind: "kubernetes"}
	}
	return target, approvals.Operation{Class: string(e.Plan.Effect), Tone: execTone(e.Plan.Effect)}, mustJSON(p)
}

func execTone(e execcmd.Effect) string {
	switch e {
	case execcmd.Read:
		return "neutral"
	case execcmd.Write:
		return "caution"
	}
	return "danger"
}
