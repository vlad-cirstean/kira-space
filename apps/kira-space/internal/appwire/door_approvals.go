package appwire

import (
	"context"
	"log/slog"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
	"github.com/kirathecat/kira-studio/internal/approvals"
)

// approvalsDoor puts the block's approvals on the app's queue.
type approvalsDoor struct{ w *Wired }

// newApprovalsDoor sends the answers of the block's kinds back to the block.
func newApprovalsDoor(w *Wired) approvalsDoor {
	for _, kind := range out.ApprovalKinds {
		w.Approvals.Register(kind, blockOwner{w})
	}
	return approvalsDoor{w}
}

func (d approvalsDoor) Put(a door.Approval) {
	d.w.Approvals.Put(approvals.Item{
		ID: a.ID, Kind: a.Kind, CreatedAt: a.CreatedAt, ExpiresAt: a.ExpiresAt, Origin: approvals.Origin(a.Origin),
		Target: approvals.Target(a.Target), Operation: approvals.Operation(a.Operation), Reason: a.Reason,
		AgentNote: a.AgentNote, Payload: a.Payload, Title: a.Title,
	})
}

func (d approvalsDoor) Remove(r door.ApprovalRef) { d.w.Approvals.Remove(r.ID) }

type blockOwner struct{ w *Wired }

func (o blockOwner) Answer(ref string, a approvals.Answer) error {
	_, err := o.w.blockIn.Approvals.Answer(context.Background(), door.ApprovalAnswer{Ref: ref, Approve: a.Approve, Options: a.Options})
	if err != nil {
		slog.Debug("answer a block approval", "scope", "approvals", "err", err)
	}
	return err
}
