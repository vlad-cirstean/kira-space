package dbmcp

import (
	"context"
	"errors"
	"fmt"
	"sort"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/queryplan"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/ids"
)

// approvalPlanIssuesCap bounds ApprovalPlan.Issues: the dialog renders every issue, so uncapped is
// unbounded.
const approvalPlanIssuesCap = 10

// approvalPlanFrom projects plan into dialog evidence, warn issues first, capped with
// IssuesOmitted; nil in, nil out.
func approvalPlanFrom(plan *queryplan.Plan, thresholdRows int) *ApprovalPlan {
	if plan == nil {
		return nil
	}
	sorted := make([]queryplan.Issue, len(plan.Issues))
	copy(sorted, plan.Issues)
	sort.SliceStable(sorted, func(i, j int) bool {
		return sorted[i].Severity == "warn" && sorted[j].Severity != "warn"
	})
	omitted := 0
	if len(sorted) > approvalPlanIssuesCap {
		omitted = len(sorted) - approvalPlanIssuesCap
		sorted = sorted[:approvalPlanIssuesCap]
	}
	issues := make([]ApprovalPlanIssue, len(sorted))
	for i, iss := range sorted {
		issues[i] = ApprovalPlanIssue(iss)
	}
	return &ApprovalPlan{
		EstimatedRowsRead: plan.EstimatedRowsRead,
		ThresholdRows:     thresholdRows,
		OverThreshold:     plan.OverThreshold,
		Issues:            issues,
		IssuesOmitted:     omitted,
	}
}

// planSummary is the decision-relevant numbers beside a run_query result, never the whole tree.
type planSummary struct {
	EstimatedRowsRead *float64          `json:"estimatedRowsRead,omitempty"`
	ThresholdRows     int               `json:"thresholdRows"`
	OverThreshold     bool              `json:"overThreshold"`
	Issues            []queryplan.Issue `json:"issues"`
}

func summaryOf(plan *queryplan.Plan, thresholdRows int) *planSummary {
	if plan == nil {
		return nil
	}
	return &planSummary{
		EstimatedRowsRead: plan.EstimatedRowsRead,
		ThresholdRows:     thresholdRows,
		OverThreshold:     plan.OverThreshold,
		Issues:            plan.Issues,
	}
}

// assertComposedStatementsAreReads is defense in depth: composed EXPLAIN statements must all
// classify as ClassRead.
func (s *Server) assertComposedStatementsAreReads(ctx context.Context, connectionID string, statements []string) error {
	for _, stmt := range statements {
		class, err := s.cfg.Query.ClassifyStatement(ctx, connectionID, stmt)
		if err != nil {
			s.log.Warn("dbmcp: explain: classification of composed EXPLAIN failed", "connectionId", connectionID, "err", err)
			return fmt.Errorf("dbmcp: classify composed EXPLAIN statement: %w", err)
		}
		if class != adapters.ClassRead {
			s.log.Error("dbmcp: explain: composed EXPLAIN did not classify as a read", "connectionId", connectionID, "class", class, "statement", stmt)
			return fmt.Errorf("dbmcp: composed EXPLAIN statement classified as %s, not a read — refusing", class)
		}
	}
	return nil
}

// planFor composes, verifies and runs the EXPLAIN, parsing it against threshold; failure refuses
// with app text or the adapter error.
func (s *Server) planFor(ctx context.Context, summary model.ConnectionSummary, sql, path string, binds []model.BindParam, threshold int) (*queryplan.Plan, error) {
	if !queryplan.Supported(summary.Kind) || !queryplan.Explainable(sql) {
		return nil, nil
	}
	return s.planStatements(ctx, summary, queryplan.StatementsFor(summary.Kind, sql), path, binds, threshold)
}

func (s *Server) planStatements(ctx context.Context, summary model.ConnectionSummary, statements []string, path string, binds []model.BindParam, threshold int) (*queryplan.Plan, error) {
	if err := s.assertComposedStatementsAreReads(ctx, summary.ID, statements); err != nil {
		s.log.Warn("dbmcp: expensive_query: composed EXPLAIN refused", "connectionId", summary.ID, "err", err)
		return nil, &planCheckError{msg: fmt.Sprintf("expensive_query check could not plan this statement on %q; it did not run.", summary.Name)}
	}

	req := adapterhost.ExecuteRequestWire{
		OpID: ids.NewID(), ConnectionID: summary.ID, Path: path, Statements: statements, Params: binds,
	}
	applyStatementTimeout(&req, summary, modeRead)
	resp, err := s.cfg.Query.ExecuteRead(ctx, req)
	if err != nil {
		return nil, fmt.Errorf("expensive_query check: EXPLAIN failed: %w", err)
	}

	plan, err := queryplan.FromPages(summary.Kind, resp.Pages, threshold)
	if err != nil {
		why := "unreadable plan"
		if errors.Is(err, queryplan.ErrTruncated) {
			why = "plan too large to parse"
		}
		s.log.Warn("dbmcp: expensive_query: plan unreadable", "connectionId", summary.ID, "err", err)
		return nil, &planCheckError{msg: fmt.Sprintf("expensive_query check could not read the query plan's row estimate on %q (%s); it did not run. Simplify the statement. The user can turn the check off in the connection's MCP tab.", summary.Name, why)}
	}
	return &plan, nil
}
