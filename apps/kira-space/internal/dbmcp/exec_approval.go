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

// title is the router title: the command's own title, with the cluster or repository it targets.
func (e *ApprovalExec) title() string {
	if r := e.first(); !e.Plan.Outside && r.RuleTarget() != "" {
		return e.Plan.Title() + " (" + r.RuleTarget() + ")"
	}
	return e.Plan.Title()
}

// execCommandPayload is the one command a card shows. Raw is the command as one shell-quoted line and View
// its tokens; both are built from the argv that runs, with credential-shaped curl values masked. View is null
// when the walk refuses the argv.
type execCommandPayload struct {
	Binary string        `json:"binary"`
	Raw    string        `json:"raw"`
	View   *execcmd.View `json:"view"`
}

// commandView builds the raw line and view of a command's final argv and redirects. A curl command without a
// view has no raw line: its literal header values could be a token.
func commandView(res execcmd.Result) (string, *execcmd.View) {
	if v, ok := execcmd.ViewOf(res); ok {
		return v.Raw, &v
	}
	if res.Curl != nil {
		return "", nil
	}
	q := make([]string, len(res.Argv))
	for i, a := range res.Argv {
		q[i] = execcmd.ShellQuote(a)
	}
	return strings.Join(q, " "), nil
}

type execPayload struct {
	Effect   string `json:"effect"`
	Declared string `json:"declared"`
	Outside  bool   `json:"outside"`
	Raw      string `json:"raw"`
	// View is an outside command's argv formatted for the card; null otherwise. Raw stays the verbatim text.
	View *execcmd.View `json:"view"`
	// Notes are the consequence notes of an outside command, by lexical match.
	Notes []execcmd.Note `json:"notes"`
	// Facts are consequences derived from the command's inputs, such as the kinds an apply creates.
	Facts  []execcmd.Note `json:"facts"`
	Server string         `json:"server"`
	// Stage is the one command; null for an outside command. A curl card shows its raw line only: the request box is the typed view.
	Stage   *execCommandPayload `json:"stage"`
	Request *apiPayload         `json:"request"`
	Select  string              `json:"select,omitempty"`
	Keeps   []string            `json:"keeps,omitempty"`
	// ReviewOffered shows "review the result"; ReviewResult says the settings already do.
	ReviewOffered bool `json:"reviewOffered"`
	ReviewResult  bool `json:"reviewResult"`
}

// execResponsePayload is the review item's snapshot payload. It fans out to every Studio window, so it
// carries no output text, body or raw response.
type execResponsePayload struct {
	Tool   string `json:"tool"`
	Effect string `json:"effect"`
	Server string `json:"server"`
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
		Tool: res.Binary, Effect: string(e.Plan.Effect), Server: e.Server,
		Select: e.Select, Keeps: e.Keeps, IsError: held.IsError, Bytes: len(held.Text),
		Requested: held.Requested, Reason: meta.Reason, ExitCode: meta.ExitCode,
	}
	if e.API != nil {
		resp := apiResponsePayloadOf(e.API, held, meta.Status, meta.StatusText, e.Plan.Effect == execcmd.Read, meta.Reason)
		resp.Class = string(e.Plan.Effect)
		p.Response = &resp
	} else if res.Curl == nil {
		_, p.View = commandView(res)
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
		Effect: string(e.Plan.Effect), Declared: e.Declared,
		Outside: e.Plan.Outside, Raw: e.Plan.Raw, View: e.Plan.View, Server: e.Server, Select: e.Select, Keeps: e.Keeps,
		Notes: append([]execcmd.Note{}, e.Plan.Notes...), Facts: []execcmd.Note{},
	}
	p.ReviewOffered, p.ReviewResult = r.OfferReview, r.ReviewOn
	res := e.first()
	if !e.Plan.Outside {
		p.Facts = append(p.Facts, res.Facts...)
		sp := execCommandPayload{Binary: res.Binary}
		sp.Raw, sp.View = commandView(res)
		p.Stage = &sp
	}
	repo := strings.TrimPrefix(strings.TrimPrefix(res.Repo, e.Server), "/")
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
		target = approvals.Target{Name: cmp.Or(repo, res.Repo), Kind: "github", Location: e.Server}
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
