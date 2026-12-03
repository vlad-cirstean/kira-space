package dbmcp

import (
	"context"
	"errors"
	"fmt"
	"sort"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/queryplan"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/ids"
)

// approvalPlanIssuesCap bounds ApprovalPlan.Issues on the wire: the dialog renders every issue, so an uncapped list
// is the unbounded-render hazard capApprovalStatement guards for statement text.
const approvalPlanIssuesCap = 10

// approvalPlanFrom projects plan into the dialog's evidence: warn-severity issues first, capped at approvalPlanIssuesCap
// with IssuesOmitted carrying the rest. nil in, nil out: a permission prompt with no plan carries none.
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

// planSummary is what an AI client gets beside a run_query result, and what the approval dialog
// renders: the numbers a decision turns on, never the whole tree (that is explain's job).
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

// maskPlanForMaskedConnection strips row data from an EXPLAIN plan under mask rules: MySQL/MariaDB attached_condition and
// index_condition and ClickHouse " condition" metrics inline evaluated values that name masking cannot see, so they are blanked.
func maskPlanForMaskedConnection(plan queryplan.Plan) queryplan.Plan {
	plan.Raw = ""
	plan.Root = maskPlanNode(plan.Root)
	return plan
}

// planMetricLabels are metric labels known to hold no evaluated row data.
var planMetricLabels = map[string]bool{
	"filtered": true, "key": true, "key_length": true, "used_key_parts": true, "access_type": true,
	"possible_keys": true, "used_columns": true,
	"Join Type": true, "Index Name": true, "Scan Direction": true, "Parallel Aware": true,
	"Async Capable": true, "Plan Width": true, "Strategy": true, "Parent Relationship": true,
	"Alias": true, "Schema": true,
}

func planMetricCarriesNoRowData(label string) bool {
	if planMetricLabels[label] || strings.HasPrefix(label, "cost_info.") ||
		strings.HasPrefix(label, "rows") || strings.HasPrefix(label, "using_") {
		return true
	}
	for _, suffix := range []string{" keys", " parts", " granules", " search"} {
		if strings.HasSuffix(label, suffix) {
			return true
		}
	}
	return false
}

func maskPlanNode(n queryplan.Node) queryplan.Node {
	n.Detail = ""
	if len(n.Metrics) > 0 {
		kept := make([]queryplan.Metric, 0, len(n.Metrics))
		for _, m := range n.Metrics {
			if planMetricCarriesNoRowData(m.Label) {
				kept = append(kept, m)
			}
		}
		n.Metrics = kept
	}
	if len(n.Children) > 0 {
		children := make([]queryplan.Node, len(n.Children))
		for i, c := range n.Children {
			children[i] = maskPlanNode(c)
		}
		n.Children = children
	}
	return n
}

// assertComposedStatementsAreReads is defense in depth: every statement of a composed EXPLAIN batch must classify as
// ClassRead, the property "EXPLAIN never bypasses the permission gate" rests on.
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

// planFor composes, verifies and runs the connection's EXPLAIN for sql and parses it against threshold. A failure is a
// refusal: a *planCheckError (app text, no adapter data) when the plan cannot be composed, trusted or read, else the wrapped adapter error.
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
