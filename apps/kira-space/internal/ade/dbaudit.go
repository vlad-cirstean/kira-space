package ade

import (
	"context"
	"encoding/json"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// DbAuditReader is the audit store as the board reads it.
type DbAuditReader interface {
	ListForTask(taskID string, limit int) ([]model.DbAuditCall, int, error)
}

// DbAuditPage is how many calls a task's trail lists when the caller names no limit.
const DbAuditPage = 200

// DbAudit lists a task's newest limit Kira Studio calls (DbAuditPage when 0), newest first, with
// their approvals; archived tasks too. total is every call the task holds.
func (b *TaskBoard) DbAudit(_ context.Context, taskID string, limit int) (out []adewire.DbAuditEntry, total int, err error) {
	task, err := b.deps.Tasks.GetTask(taskID)
	if err != nil {
		return nil, 0, err
	}
	out = []adewire.DbAuditEntry{}
	if b.deps.DbAudit == nil {
		return out, 0, nil
	}
	if limit <= 0 {
		limit = DbAuditPage
	}
	rows, total, err := b.deps.DbAudit.ListForTask(taskID, limit)
	if err != nil {
		return nil, 0, err
	}
	tc := &taskCtx{}
	if wf, ok := b.taskWorkflow(task); ok {
		tc.wf = &wf
	}
	for _, c := range rows {
		e := adewire.DbAuditEntry{
			ID: c.ID, SessionID: c.SessionID, StepID: c.StepID, StepName: stepName(tc, c.StepID), Tool: c.Tool,
			ConnectionName: c.ConnectionName, Mode: c.Mode, Target: c.Target, Statement: c.Statement,
			StatementLen: c.StatementLen, StatementWithheld: c.StatementWithheld, StatementTruncated: c.StatementTruncated,
			Summary: c.Summary, Status: c.Status, Error: c.Error, StartedAt: c.StartedMs,
			Approvals: make([]adewire.DbAuditApproval, 0, len(c.Approvals)),
		}
		if c.EndedMs != nil {
			d := *c.EndedMs - c.StartedMs
			e.DurationMs = &d
		}
		for _, a := range c.Approvals {
			wa := adewire.DbAuditApproval{
				ID: a.ID, Subject: a.Subject, Reason: a.Reason, Stage: a.Stage, Outcome: a.Outcome,
				RaisedAt: a.StartedMs, ResolvedAt: a.EndedMs, ExemptionLimits: []adewire.DbAuditLimit{},
			}
			if a.ExemptionJSON != "" {
				var ex struct {
					Limits []adewire.DbAuditLimit `json:"limits"`
					Reason string                 `json:"reason"`
				}
				if json.Unmarshal([]byte(a.ExemptionJSON), &ex) == nil {
					if ex.Limits != nil {
						wa.ExemptionLimits = ex.Limits
					}
					wa.ExemptionReason = ex.Reason
				}
			}
			e.Approvals = append(e.Approvals, wa)
		}
		out = append(out, e)
	}
	return out, total, nil
}
