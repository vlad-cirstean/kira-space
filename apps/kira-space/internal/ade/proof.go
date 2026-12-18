package ade

import (
	"context"
	"log/slog"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/proof"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles/store"
)

// Proofs of tasks. A proof is a folder proofs/<slug>/ in the task folder; proof_* rows cache it.

// ProofLinks is the proof service the board reads and notifies.
type ProofLinks interface {
	TaskProofs(taskID string) ([]proof.TaskProof, error)
	Blobs() *store.Blobs
	PurgeTaskless()
	NotifyChanged(id string)
	SetOnDelete(fn func(taskID, slug string) error)
}

func (b *TaskBoard) proofLinks() ProofLinks { return b.deps.Proofs }

// TaskProofs lists a task's proofs, archived tasks too.
func (b *TaskBoard) TaskProofs(_ context.Context, taskID string) ([]adewire.TaskProof, error) {
	if _, err := b.deps.Tasks.GetTask(taskID); err != nil {
		return nil, err
	}
	links := b.proofLinks()
	if links == nil {
		return []adewire.TaskProof{}, nil
	}
	rows, err := links.TaskProofs(taskID)
	if err != nil {
		return nil, err
	}
	out := make([]adewire.TaskProof, len(rows))
	for i, r := range rows {
		steps := make([]adewire.TaskProofStep, len(r.Steps))
		for j, st := range r.Steps {
			steps[j] = adewire.TaskProofStep{Ordinal: st.Ordinal, ID: st.ID, Description: st.Description, View: st.View, Source: st.Source}
		}
		out[i] = adewire.TaskProof{ProofID: r.ID, Name: r.Name, Summary: r.Summary, ClosedAt: r.ClosedAt, LinkedAt: r.LinkedAt,
			Slug: r.Slug, SessionID: r.KiraSessionID, Rev: r.Rev, Steps: steps}
	}
	return out, nil
}

// proofIndex is the task's proofs as the README and prompt list them.
func (b *TaskBoard) proofIndex(taskID string) []taskfiles.ReadmeProof {
	links := b.proofLinks()
	if links == nil {
		return nil
	}
	rows, err := links.TaskProofs(taskID)
	if err != nil {
		slog.Warn("ade: list proofs for the index", "scope", "ade", "task", taskID, "err", err)
		return nil
	}
	out := make([]taskfiles.ReadmeProof, 0, len(rows))
	for _, r := range rows {
		if r.Slug == "" {
			continue
		}
		p := taskfiles.ReadmeProof{Slug: r.Slug, Name: r.Name}
		for _, st := range r.Steps {
			p.Steps = append(p.Steps, taskfiles.ReadmeStep{ID: st.ID, View: st.View})
		}
		out = append(out, p)
	}
	return out
}

type detailsEvents struct{ b *TaskBoard }

// ProofChanged tells proof windows a proof's content changed.
func (e detailsEvents) ProofChanged(_ context.Context, sessionID string) error {
	if links := e.b.proofLinks(); links != nil {
		links.NotifyChanged(sessionID)
	}
	return nil
}

// proofDelete is the user's delete of a proof: folder and rows.
func (b *TaskBoard) proofDelete(taskID, slug string) error {
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	if err := b.files.svc.DeleteProof(b.ctxWithTask(b.ctx, taskID), taskID, slug); err != nil {
		return err
	}
	b.mirrorTask(taskID, userMirror)
	b.notifyBoardNow(taskChanged(taskID))
	return nil
}
