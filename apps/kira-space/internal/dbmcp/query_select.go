package dbmcp

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"maps"
	"slices"
	"strconv"
	"strings"

	"github.com/itchyny/gojq"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// select and keep run after masking and column review and read only the masked rendered result,
// never changing the statement or verdict. The statement is literal agent text, so the user
// approves exactly what runs.
const queryNothingRan = "Nothing ran."

// queryFilters are the compiled select and keep of one run_query call.
type queryFilters struct {
	// Select and Keeps show on the approval card: the jq text and keep names.
	Select string
	Keeps  []string
	sel    *gojq.Code
	keeps  *execKeep
}

// openQueryFilters compiles select and keep before connecting; a non-nil result is the refusal.
func (s *Server) openQueryFilters(args runQueryArgs) (*queryFilters, *mcp.CallToolResult) {
	if args.Select == "" && len(args.Keep) == 0 {
		return nil, nil
	}
	sel, keeps, refused := s.compileFilters(args.Select, args.Keep, queryNothingRan)
	if refused != nil {
		return nil, refused
	}
	f := &queryFilters{Select: args.Select, sel: sel, keeps: keeps}
	if keeps != nil {
		f.Keeps = keeps.names
	}
	return f, nil
}

// queryOutcome holds the rendered result the filters read and what they made of it.
type queryOutcome struct {
	// Raw is the rendered result the filters read.
	Raw string
	// Selected is the select result; nil without select or on failure.
	Selected *execcmd.SelectResult
	Failure  string
	Input    queryInput
	// base is the unfiltered result, returned when only keep ran.
	base *mcp.CallToolResult
	// staged holds keep values until the result is final; failedKeeps lack a value.
	staged      *keptRun
	failedKeeps []keptFailure
}

// queryInput describes what select read: metadata only, never a cell.
type queryInput struct {
	RowCount  int  `json:"rowCount"`
	Truncated bool `json:"truncated,omitempty"`
}

// queryInputOf reads counts from the parsed envelope; zero for any other body.
func queryInputOf(input any) queryInput {
	var in queryInput
	if m, ok := input.(map[string]any); ok {
		if n, ok := m["rowCount"].(json.Number); ok {
			c, _ := strconv.Atoi(n.String())
			in.RowCount = c
		}
		in.Truncated, _ = m["truncated"].(bool)
	}
	return in
}

// selectQuery runs select and keep on the rendered result; the query ran either way.
func (s *Server) selectQuery(ctx context.Context, rv queryResolution, res *mcp.CallToolResult) *queryOutcome {
	f := rv.filters
	raw := resultText(res)
	o := &queryOutcome{Raw: raw, base: res}
	input, mode := execcmd.SelectInput(raw)
	o.Input = queryInputOf(input)
	if f.keeps != nil {
		o.staged, o.failedKeeps = stageKeeps(ctx, s.cfg.Kept, keptScope(ctx), f.keeps, input, false)
	}
	if f.sel != nil {
		sel, err := execcmd.SelectParsed(ctx, f.sel, input, mode, len(raw), false)
		if err != nil {
			o.Failure = ranSuffix(fmt.Sprintf("select failed: %s. The query ran; its result is not returned.", err), rv)
			o.staged.drop()
			o.staged = nil
			return o
		}
		o.Selected = &sel
	}
	return o
}

// querySelected is the agent's result when select ran: exec's keys plus the result's counts.
type querySelected struct {
	execcmd.SelectResult
	RowCount   int           `json:"rowCount"`
	Truncated  bool          `json:"truncated,omitempty"`
	TempSet    []keptSummary `json:"tempSet,omitempty"`
	TempNotSet []keptFailure `json:"tempNotSet,omitempty"`
}

// agentResult is the failure text, select result, or rendered result with keep outcome.
func (o *queryOutcome) agentResult(saved []keptSummary, failed []keptFailure) (*mcp.CallToolResult, any, error) {
	if o.Failure != "" {
		return errResult(o.Failure)
	}
	failed = append(slices.Clone(o.failedKeeps), failed...)
	if o.Selected != nil {
		return selectResult(querySelected{SelectResult: *o.Selected, RowCount: o.Input.RowCount, Truncated: o.Input.Truncated, TempSet: saved, TempNotSet: failed}, noMask)
	}
	if len(saved)+len(failed) == 0 || !strings.HasSuffix(o.Raw, "}") {
		return o.base, nil, nil
	}
	tail := ""
	for _, f := range []struct {
		key string
		v   any
		n   int
	}{{"tempSet", saved, len(saved)}, {"tempNotSet", failed, len(failed)}} {
		if f.n == 0 {
			continue
		}
		b, err := json.Marshal(f.v)
		if err != nil {
			continue
		}
		tail += `,"` + f.key + `":` + string(b)
	}
	return textResult(o.Raw[:len(o.Raw)-1] + tail + "}")
}

// heldOf builds the review entry: Send text, rendered result, filters and keep values.
func (o *queryOutcome) heldOf(rv queryResolution, res *mcp.CallToolResult, err error) ApprovalResponse {
	held := ApprovalResponse{IsError: true, Requested: rv.reviewRequested}
	if res != nil {
		held.IsError = res.IsError
		held.Text = resultText(res)
	} else if err != nil {
		held.Text = err.Error()
	}
	held.Select, held.Keeps = rv.filters.Select, rv.filters.Keeps
	// Raw is held for keep-only too: the raw view shows the rows keep reads.
	held.Raw = o.Raw
	if o.Failure == "" {
		held.Keep = o.staged.stagedViews()
		held.staged = o.staged
	}
	held.Bytes = len(held.Text) + len(held.Raw) + len(held.Select)
	return held
}

// keptSourceOfQuery gives a kept value's origin; Request is the redacted statement, else its
// length.
func (s *Server) keptSourceOfQuery(ctx context.Context, args runQueryArgs, rv queryResolution) keptvars.Source {
	statement := ""
	if r, ok := s.cfg.Query.(interface {
		RedactStatement(connectionID, statement string) (string, bool)
	}); ok {
		statement, _ = r.RedactStatement(args.ConnectionID, args.SQL)
	}
	if statement == "" {
		statement = fmt.Sprintf("statement withheld (%d characters)", len([]rune(args.SQL)))
	}
	req, _ := capUTF8(rv.summary.Name+": "+statement, 512)
	o := originFrom(ctx)
	return keptvars.Source{
		Kind: keptvars.SourceScript, MCP: "db", Tool: "run_query", Request: req,
		Client: o.Client, TaskID: o.TaskID, SessionID: o.SessionID,
	}
}

// deliverQuery finalizes the agent result: review first, then store staged keeps; other exits drop
// them.
func (s *Server) deliverQuery(ctx context.Context, args runQueryArgs, rv queryResolution, rendered maskset, res *mcp.CallToolResult, out any, err error, o *queryOutcome) (*mcp.CallToolResult, any, error) {
	if o != nil {
		defer o.staged.drop()
	}
	// Read after the run: the user may change the setting meanwhile.
	if rv.reviewRequested || s.reviewFor(rv.summary, rv.mode, rv.class) {
		if o == nil {
			return s.reviewResponse(ctx, args, rv, rendered, res, out, err)
		}
		if refusal := s.holdResponse(ctx, args, rv, rendered, o.heldOf(rv, res, err)); refusal != "" {
			return errResult(refusal)
		}
	}
	if o != nil && o.Failure == "" && ctx.Err() == nil {
		if saved, failed := o.staged.commit(s.keptSourceOfQuery(ctx, args, rv), ""); len(saved)+len(failed)+len(o.failedKeeps) > 0 {
			return o.agentResult(saved, failed)
		}
	}
	return res, out, err
}

// filterHashOf is the hash an exemption binds: select plus sorted keep names and filters.
func filterHashOf(selectExpr string, keep map[string]string) string {
	if selectExpr == "" && len(keep) == 0 {
		return ""
	}
	h := sha256.New()
	h.Write([]byte(selectExpr))
	for _, name := range slices.Sorted(maps.Keys(keep)) {
		h.Write([]byte("\x00" + name + "=" + keep[name]))
	}
	return hex.EncodeToString(h.Sum(nil))
}
