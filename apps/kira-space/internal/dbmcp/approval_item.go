package dbmcp

import (
	"encoding/json"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentapi"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

type planIssuePayload struct {
	Severity string `json:"severity"`
	Code     string `json:"code"`
	Message  string `json:"message"`
}

type planPayload struct {
	EstimatedRowsRead *float64           `json:"estimatedRowsRead"`
	ThresholdRows     int                `json:"thresholdRows"`
	OverThreshold     bool               `json:"overThreshold"`
	Issues            []planIssuePayload `json:"issues"`
	IssuesOmitted     int                `json:"issuesOmitted"`
}

func planPayloadOf(p *ApprovalPlan) *planPayload {
	if p == nil {
		return nil
	}
	issues := make([]planIssuePayload, len(p.Issues))
	for i, iss := range p.Issues {
		issues[i] = planIssuePayload(iss)
	}
	return &planPayload{
		EstimatedRowsRead: p.EstimatedRowsRead, ThresholdRows: p.ThresholdRows,
		OverThreshold: p.OverThreshold, Issues: issues, IssuesOmitted: p.IssuesOmitted,
	}
}

// dbLocation splits a location for the card header: host, then database/schema path.
type dbLocation struct {
	Host string `json:"host"`
	Path string `json:"path"`
}

func dbLocationOf(t ApprovalTarget) dbLocation {
	loc := dbLocation{Host: t.Host, Path: t.Database}
	if len(t.Path) > 0 {
		segs := make([]string, len(t.Path))
		for i, s := range t.Path {
			segs[i] = s.Name
		}
		loc.Path = strings.Join(segs, " / ")
	}
	return loc
}

type queryPayload struct {
	dbLocation
	ConnectionID string `json:"connectionId"`
	Statement    string `json:"statement"`
	// Mode is declared; Detected is inferred; Enforcement is set on read items only.
	Mode        string       `json:"mode"`
	Detected    string       `json:"detected"`
	Enforcement string       `json:"enforcement"`
	Explain     bool         `json:"explain,omitempty"`
	Plan        *planPayload `json:"plan"`
	// ReviewOffered shows "review the result"; ReviewResult says settings already do.
	ReviewOffered bool `json:"reviewOffered"`
	ReviewResult  bool `json:"reviewResult"`
	// Params, Placeholders and Kept describe bound kept variables: names and previews only, never
	// values.
	Params       []string           `json:"params,omitempty"`
	Placeholders []string           `json:"placeholders,omitempty"`
	Kept         []agentapi.KeptUse `json:"kept,omitempty"`
	// Select and Keeps are the result filters: jq text and kept names.
	Select string   `json:"select,omitempty"`
	Keeps  []string `json:"keeps,omitempty"`
}

type limitHitPayload struct {
	Limit    string  `json:"limit"`
	Measured float64 `json:"measured"`
	Max      float64 `json:"max"`
	Unit     string  `json:"unit"`
}

type exemptionPayload struct {
	dbLocation
	ConnectionID  string             `json:"connectionId"`
	Statement     string             `json:"statement"`
	Mode          string             `json:"mode"`
	Detected      string             `json:"detected"`
	Enforcement   string             `json:"enforcement"`
	Reason        string             `json:"reason"`
	Limits        []limitHitPayload  `json:"limits"`
	Plan          *planPayload       `json:"plan"`
	ReviewOffered bool               `json:"reviewOffered"`
	ReviewResult  bool               `json:"reviewResult"`
	Params        []string           `json:"params,omitempty"`
	Placeholders  []string           `json:"placeholders,omitempty"`
	Kept          []agentapi.KeptUse `json:"kept,omitempty"`
	Select        string             `json:"select,omitempty"`
	Keeps         []string           `json:"keeps,omitempty"`
}

func exemptionPayloadOf(r ApprovalRequest) exemptionPayload {
	ex := r.Exemption
	if ex == nil {
		ex = &ApprovalExemption{}
	}
	limits := make([]limitHitPayload, len(ex.Hits))
	for i, h := range ex.Hits {
		limits[i] = limitHitPayload(h)
	}
	return exemptionPayload{
		dbLocation:   dbLocationOf(r.Target),
		ConnectionID: r.ConnectionID, Statement: r.Statement, Mode: r.Mode, Detected: string(r.Class),
		Enforcement: r.Enforcement, Reason: ex.Reason, Limits: limits, Plan: planPayloadOf(r.Plan),
		ReviewOffered: r.OfferReview, ReviewResult: r.ReviewOn,
		Params: r.Params, Placeholders: r.Placeholders, Kept: r.Kept, Select: r.QueryFilters.selectText(), Keeps: r.QueryFilters.keepNames(),
	}
}

// selectText and keepNames give a card's filters; empty on a nil receiver.
func (f *queryFilters) selectText() string {
	if f == nil {
		return ""
	}
	return f.Select
}

func (f *queryFilters) keepNames() []string {
	if f == nil {
		return nil
	}
	return f.Keeps
}

type responsePayload struct {
	dbLocation
	ConnectionID string `json:"connectionId"`
	Statement    string `json:"statement"`
	IsError      bool   `json:"isError"`
	Bytes        int    `json:"bytes"`
	// Filtered says select or keep ran; RawBytes sizes the raw result they read.
	Filtered   bool     `json:"filtered"`
	Select     string   `json:"select,omitempty"`
	Keeps      []string `json:"keeps,omitempty"`
	RawBytes   int      `json:"rawBytes"`
	AlreadyRan bool     `json:"alreadyRan"`
	// Requested says the approver asked for this review, not a setting.
	Mode      string `json:"mode"`
	Requested bool   `json:"requested"`
	// Params, Placeholders and Kept repeat what the prompt bound, for the review's Request section.
	Params       []string           `json:"params,omitempty"`
	Placeholders []string           `json:"placeholders,omitempty"`
	Kept         []agentapi.KeptUse `json:"kept,omitempty"`
}

type valuePayload struct {
	Name    string `json:"name"`
	Value   string `json:"value"`
	Secret  bool   `json:"secret"`
	Saved   bool   `json:"saved"`
	FromVar string `json:"fromVar"`
}

type scriptPayload struct {
	ScriptID    string         `json:"scriptId"`
	Description string         `json:"description"`
	Command     string         `json:"command"`
	Cwd         string         `json:"cwd"`
	Params      []valuePayload `json:"params"`
	Env         []valuePayload `json:"env"`
}

func valuePayloads(in []ApprovalValue) []valuePayload {
	out := make([]valuePayload, len(in))
	for i, v := range in {
		out[i] = valuePayload(v)
	}
	return out
}

// itemOf keeps statement text in full: an elided middle could hide a clause.
func itemOf(r ApprovalRequest) door.Approval {
	it := door.Approval{
		ID: r.itemID(), Kind: r.subject(),
		CreatedAt: r.EnqueuedAt.UnixMilli(), ExpiresAt: r.ExpiresAt.UnixMilli(),
		Origin: door.ApprovalOrigin{
			Client: r.Origin.Client, Cwd: r.Origin.Cwd, Session: r.Origin.SessionID,
			Task: r.Origin.TaskID, TaskID: r.Origin.TaskID, Step: r.Origin.StepID,
		},
		Reason: string(r.Reason), AgentNote: r.AgentNote, Title: promptTitle(r),
	}
	switch it.Kind {
	case door.ApprovalScriptRun:
		sc := r.Script
		if sc == nil {
			sc = &ApprovalScript{}
		}
		it.Target = door.ApprovalTarget{Name: sc.Name, Kind: "script", Location: sc.Cwd}
		it.Operation = door.ApprovalOperation{Class: "run", Tone: "caution"}
		it.Payload = mustJSON(scriptPayload{
			ScriptID: sc.ScriptID, Description: sc.Description, Command: sc.Command, Cwd: sc.Cwd,
			Params: valuePayloads(sc.Params), Env: valuePayloads(sc.Env),
		})
	case door.ApprovalExecRun:
		it.Target, it.Operation, it.Payload = execItemParts(r)
	case door.ApprovalExecResponse:
		it.Reason = "preview"
		it.Target, it.Operation, it.Payload = execResponseParts(r)
	case door.ApprovalDbExemption:
		it.Target, it.Operation = dbTarget(r)
		it.Payload = mustJSON(exemptionPayloadOf(r))
	case door.ApprovalDbResponse:
		it.Reason = "preview"
		it.Target, it.Operation = dbTarget(r)
		held := r.Response
		if held == nil {
			held = &ApprovalResponse{}
		}
		it.Payload = mustJSON(responsePayload{
			dbLocation:   dbLocationOf(r.Target),
			ConnectionID: r.ConnectionID, Statement: r.Statement,
			IsError: held.IsError, Bytes: len(held.Text), Filtered: held.Select != "" || len(held.Keeps) > 0, Select: held.Select, Keeps: held.Keeps, RawBytes: len(held.Raw),
			AlreadyRan: r.Class != adapters.ClassRead,
			Mode:       r.Mode, Requested: held.Requested,
			Params: r.Params, Placeholders: r.Placeholders, Kept: r.Kept,
		})
	default:
		it.Target, it.Operation = dbTarget(r)
		it.Payload = mustJSON(queryPayload{
			dbLocation:   dbLocationOf(r.Target),
			ConnectionID: r.ConnectionID, Statement: r.Statement, Mode: r.Mode, Detected: string(r.Class),
			Enforcement: r.Enforcement, Explain: r.Explain, Plan: planPayloadOf(r.Plan),
			ReviewOffered: r.OfferReview, ReviewResult: r.ReviewOn,
			Params: r.Params, Placeholders: r.Placeholders, Kept: r.Kept, Select: r.QueryFilters.selectText(), Keeps: r.QueryFilters.keepNames(),
		})
	}
	return it
}

func dbTarget(r ApprovalRequest) (door.ApprovalTarget, door.ApprovalOperation) {
	t := r.Target
	loc := dbLocationOf(t)
	parts := make([]string, 0, 2)
	if loc.Host != "" {
		parts = append(parts, loc.Host)
	}
	if loc.Path != "" {
		parts = append(parts, loc.Path)
	}
	return door.ApprovalTarget{
			Name: r.ConnectionName, Kind: r.Kind, Color: t.Color, ReadOnly: t.ReadOnly, Location: strings.Join(parts, " · "),
		},
		door.ApprovalOperation{Class: operationClass(r), Tone: toneOf(operationClass(r))}
}

// operationClass is the declared mode, else the detected class; a masked browse is a read.
func operationClass(r ApprovalRequest) string {
	if r.Mode != "" && r.Mode != modeMasked {
		return r.Mode
	}
	return string(r.Class)
}

func toneOf(class string) string {
	switch class {
	case string(adapters.ClassRead):
		return "neutral"
	case string(adapters.ClassWrite):
		return "caution"
	}
	return "danger"
}

func mustJSON(v any) json.RawMessage {
	b, err := json.Marshal(v)
	if err != nil {
		// Only plain strings, numbers and nil pointers go in; failure is a programming error.
		panic("dbmcp: approval payload: " + err.Error())
	}
	return b
}

// promptTitle is the router title. It never carries the statement.
func promptTitle(req ApprovalRequest) string {
	named := req.ConnectionName != ""
	response := req.Stage == ApprovalStageResponse
	switch {
	case req.Subject == door.ApprovalExecRun && req.Exec != nil:
		return i18n.T("backend.prompt.dbMcpExec.title", map[string]string{"title": req.Exec.title()})
	case req.Subject == door.ApprovalExecResponse && req.Exec != nil:
		return i18n.T("backend.prompt.dbMcpExecResponse.title", map[string]string{"title": req.Exec.title()})
	case req.Subject == door.ApprovalScriptRun:
		return i18n.T("backend.prompt.dbMcpScript.title", map[string]string{"name": req.ConnectionName})
	case req.Subject == door.ApprovalDbExemption:
		return i18n.T("backend.prompt.dbMcpExemption.title", map[string]string{"name": req.ConnectionName})
	case response && named:
		return i18n.T("backend.prompt.dbMcpResponseNamed.title", map[string]string{"name": req.ConnectionName})
	case response:
		return i18n.T("backend.prompt.dbMcpResponse.title", nil)
	case named:
		return i18n.T("backend.prompt.dbMcpNamed.title", map[string]string{"name": req.ConnectionName})
	}
	return i18n.T("backend.prompt.dbMcp.title", nil)
}
