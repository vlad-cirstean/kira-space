package appwire

import (
	"context"
	"log/slog"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/internal/approvals"
)

// approvalsDoor puts the block's approvals on the app's queue. It owns a kind from its first Put,
// so an in-process broker that registers itself keeps its own answers.
type approvalsDoor struct {
	w     *Wired
	mu    sync.Mutex
	owned map[string]bool
}

func (d *approvalsDoor) Put(a door.Approval) {
	d.own(a.Kind)
	d.w.Approvals.Put(approvals.Item{
		ID: a.ID, Kind: a.Kind, CreatedAt: a.CreatedAt, ExpiresAt: a.ExpiresAt, Origin: approvals.Origin(a.Origin),
		Target: approvals.Target(a.Target), Operation: approvals.Operation(a.Operation), Reason: a.Reason,
		AgentNote: a.AgentNote, Payload: a.Payload, Title: a.Title,
	})
}

func (d *approvalsDoor) own(kind string) {
	d.mu.Lock()
	defer d.mu.Unlock()
	if d.owned[kind] {
		return
	}
	if d.owned == nil {
		d.owned = map[string]bool{}
	}
	d.owned[kind] = true
	d.w.Approvals.Register(kind, blockOwner{d.w})
}

func (d *approvalsDoor) Remove(r door.ApprovalRef) { d.w.Approvals.Remove(r.ID) }

type blockOwner struct{ w *Wired }

func (o blockOwner) Answer(ref string, a approvals.Answer) error {
	_, err := o.w.blockIn.Approvals.Answer(context.Background(), door.ApprovalAnswer{Ref: ref, Approve: a.Approve, Options: a.Options})
	if err != nil {
		slog.Debug("answer a block approval", "scope", "approvals", "err", err)
	}
	return err
}
