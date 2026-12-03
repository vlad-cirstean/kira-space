package dbmcp

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/queryplan"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// expensiveQueryLimit is the built-in PreLimit: the plan's estimated rows against the threshold.
type expensiveQueryLimit struct{}

func (expensiveQueryLimit) Name() string { return LimitExpensiveQuery }

// Check fails closed on c.PlanErr (a limit passed by failing EXPLAIN is no limit); no plan or
// estimate passes; at or above c.Threshold hits.
func (expensiveQueryLimit) Check(_ context.Context, c LimitCall) (*LimitHit, error) {
	if c.PlanErr != nil {
		return nil, c.PlanErr
	}
	if c.Plan == nil || c.Plan.EstimatedRowsRead == nil || *c.Plan.EstimatedRowsRead < float64(c.Threshold) {
		return nil, nil
	}
	return &LimitHit{
		Limit:    LimitExpensiveQuery,
		Measured: *c.Plan.EstimatedRowsRead,
		Max:      float64(c.Threshold),
		Unit:     UnitRows,
	}, nil
}

// thresholdFor is c's own row threshold, else the app default (advanced.expensiveQueryRows); read
// per call, never cached.
func (s *Server) thresholdFor(c model.ConnectionSummary) int {
	if c.ExplainThresholdRows > 0 {
		return c.ExplainThresholdRows
	}
	return s.cfg.ExplainThreshold()
}

// planCheckError is an app-authored check failure: no adapter text, safe on a masked connection.
type planCheckError struct{ msg string }

func (e *planCheckError) Error() string { return e.msg }

// Check states of list' expensiveQuery.check.
const (
	expensiveCheckPlan = "plan"
	ExpensiveCheckOff  = "off"
	expensiveCheckNone = "none"
)

// ExpensiveCheckOf is a connection's check state: none (no estimate), off or plan.
func ExpensiveCheckOf(c model.ConnectionSummary) string {
	switch {
	case !queryplan.HasRowEstimate(c.Kind):
		return expensiveCheckNone
	case !c.McpAutoExplain:
		return ExpensiveCheckOff
	}
	return expensiveCheckPlan
}
