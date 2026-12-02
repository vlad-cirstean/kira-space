package bridge

import (
	"context"
	"errors"
	"log/slog"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/queryplan"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// ConsoleService is the SQL console's own ops that are more than a data:execute passthrough.
type ConsoleService struct {
	Deps appcore.Deps
}

// ConsoleExplainArgs carries the source statements; Go composes the EXPLAIN text.
type ConsoleExplainArgs struct {
	OpID          string   `json:"opId"`
	TabID         *string  `json:"tabId"`
	ConnectionID  string   `json:"connectionId"`
	Path          string   `json:"path"`
	Statements    []string `json:"statements"`
	ThresholdRows int      `json:"thresholdRows"`
}

// ConsoleExplainResult holds one plan per statement, in order.
type ConsoleExplainResult struct {
	Plans []queryplan.Plan `json:"plans"`
	// Truncated: some plan was too large to parse; Plans is empty.
	Truncated bool `json:"truncated"`
}

// Explain composes, runs and parses EXPLAIN for the console's Explain and auto-explain. It runs
// through the same Router.Execute seam as data:execute (op log, throttling, Stop by opId).
func (s *ConsoleService) Explain(args ConsoleExplainArgs) (ConsoleExplainResult, error) {
	if args.OpID == "" {
		return ConsoleExplainResult{}, ipcerr.Required("opId")
	}
	if args.ConnectionID == "" {
		return ConsoleExplainResult{}, ipcerr.Required("connectionId")
	}
	if len(args.Statements) == 0 {
		return ConsoleExplainResult{}, ipcerr.Required("statements")
	}
	if args.ThresholdRows <= 0 {
		return ConsoleExplainResult{}, ipcerr.Contract("thresholdRows must be positive")
	}
	kind, err := s.kindOf(args.ConnectionID)
	if err != nil {
		return ConsoleExplainResult{}, err
	}
	if !queryplan.Supported(kind) {
		return ConsoleExplainResult{}, ipcerr.Contract("EXPLAIN is not supported for %s", kind)
	}
	per := make([][]string, len(args.Statements))
	var flat []string
	for i, stmt := range args.Statements {
		if !queryplan.Explainable(stmt) {
			return ConsoleExplainResult{}, ipcerr.Contract("statement %d is not explainable", i)
		}
		per[i] = queryplan.StatementsFor(kind, stmt)
		flat = append(flat, per[i]...)
	}

	resp, err := s.Deps.Router.Execute(context.Background(), adapterhost.ExecuteRequestWire{
		OpID: args.OpID, TabID: args.TabID, ConnectionID: args.ConnectionID, Path: args.Path, Statements: flat,
	})
	if err != nil {
		return ConsoleExplainResult{}, wrapAdapterErr(err)
	}
	if len(resp.Pages) != len(flat) {
		return ConsoleExplainResult{}, unreadablePlan(args.ConnectionID, errors.New("page count differs from statement count"))
	}

	plans := make([]queryplan.Plan, 0, len(per))
	next := 0
	for _, group := range per {
		pages := resp.Pages[next : next+len(group)]
		next += len(group)
		plan, err := queryplan.FromPages(kind, pages, args.ThresholdRows)
		if errors.Is(err, queryplan.ErrTruncated) {
			return ConsoleExplainResult{Plans: []queryplan.Plan{}, Truncated: true}, nil
		}
		if err != nil {
			return ConsoleExplainResult{}, unreadablePlan(args.ConnectionID, err)
		}
		plans = append(plans, plan)
	}
	return ConsoleExplainResult{Plans: plans}, nil
}

func (s *ConsoleService) kindOf(connectionID string) (string, error) {
	list, err := s.Deps.Connections.List()
	if err != nil {
		return "", ipcerr.Wrap(err)
	}
	for _, c := range list {
		if c.ID == connectionID {
			return c.Kind, nil
		}
	}
	return "", ipcerr.NotFoundNamed(connectionID)
}

func unreadablePlan(connectionID string, err error) error {
	slog.Warn("explain plan unreadable", "scope", "console", "connectionId", connectionID, "err", err)
	return ipcerr.T(ipcerr.CodeInternal, "backend.queryPlan.unreadable.error", nil)
}

// wrapAdapterErr keeps an engine error's code (E_CANCELLED, E_ENGINE_DOWN, E_QUERY): the renderer
// reads codes from ipcerr's JSON form only.
func wrapAdapterErr(err error) error {
	var ae *adapters.Error
	if errors.As(err, &ae) {
		return ipcerr.New(string(ae.Code), ae.Message)
	}
	return ipcerr.Wrap(err)
}
