package ade

import (
	"context"
	"errors"
	"log/slog"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// A handover is the text a step agent leaves as a draft; finish forwarding sends it on.

const maxHandoverBytes = agentmcp.MaxHandoverBytes

const maxNoteBytes = 1 << 20

func noteTooLong() error {
	return invalid("%s", i18n.T("backend.space.ade.notesTooLong.body", nil))
}

func handoverTooLong() error {
	return invalid("%s", i18n.T("backend.space.ade.handoverTooLong.body", nil))
}

// ErrHandoverChanged refuses an edit begun on an older copy of the row.
var ErrHandoverChanged = errors.New("ade: handover changed since the edit began")

// ErrHandoverReadOnly refuses an edit of a row that copies another task's text.
var ErrHandoverReadOnly = errors.New("ade: handover is a copy of a child task's text")

// draftsText joins a step's non-empty drafts; "" when none has text.
func draftsText(tc *taskCtx, drafts []model.AdeHandover) string {
	var texts []model.AdeHandover
	for _, d := range drafts {
		if strings.TrimSpace(d.Body) != "" {
			texts = append(texts, d)
		}
	}
	if len(texts) == 0 {
		return ""
	}
	return tc.joinStepDrafts(texts)
}

// AddNote appends a user note to the task's chain, stamped with its stage; archived tasks refuse.
func (b *TaskBoard) AddNote(_ context.Context, taskID, body string) (adewire.Handover, error) {
	if strings.TrimSpace(body) == "" {
		return adewire.Handover{}, invalid("a note needs text")
	}
	if len(body) > maxNoteBytes {
		return adewire.Handover{}, noteTooLong()
	}
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	if _, err := b.loadTaskCtx(taskID); err != nil {
		return adewire.Handover{}, err
	}
	now := b.deps.Now().UnixMilli()
	n, err := b.deps.Tasks.AddNote(model.AdeHandover{ID: ids.NewID(), TaskID: taskID, Body: body, CreatedAt: now})
	if err != nil {
		return adewire.Handover{}, err
	}
	b.recordHandover(n, "", n.Body)
	b.mirrorTask(taskID, userMirror)
	b.notifyBoardWith(taskChanged(taskID))
	return toWireHandover(n, nil), nil
}

func (b *TaskBoard) userNotes(taskID string) string {
	rows, err := b.deps.Tasks.Notes(taskID)
	if err != nil {
		slog.Warn("ade: read notes", "scope", "ade", "task", taskID, "err", err)
		return ""
	}
	return joinNotes(rows)
}

func joinNotes(rows []model.AdeHandover) string {
	bodies := make([]string, len(rows))
	for i, n := range rows {
		bodies[i] = n.Body
	}
	return strings.Join(bodies, "\n\n")
}

// UpdateHandover replaces a row's body; an empty body deletes the row.
func (b *TaskBoard) UpdateHandover(_ context.Context, id, body string, seenAt int64) error {
	row, err := b.deps.Tasks.GetHandover(id)
	if err != nil {
		return err
	}
	if row == nil {
		return invalid("handover %s not found", id)
	}
	switch {
	case row.Source == model.AdeHandoverSourceChild:
		return ErrHandoverReadOnly
	case row.State == model.AdeHandoverNote && len(body) > maxNoteBytes:
		return noteTooLong()
	case row.State != model.AdeHandoverNote && len(body) > maxHandoverBytes:
		return handoverTooLong()
	}
	mu := b.taskMu(row.TaskID)
	mu.Lock()
	defer mu.Unlock()
	// Re-read under the lock: the baseline is checked against the row as it stands now.
	if row, err = b.deps.Tasks.GetHandover(id); err != nil {
		return err
	}
	if row == nil {
		return invalid("handover %s not found", id)
	}
	if t, err := b.deps.Tasks.GetTask(row.TaskID); err != nil {
		return err
	} else if t.ArchivedAt != nil {
		return invalid("task is archived: its handovers are read-only")
	}
	if seenAt != 0 && row.UpdatedAt != seenAt {
		return ErrHandoverChanged
	}
	if strings.TrimSpace(body) == "" {
		if err := b.deps.Tasks.DeleteHandover(id); err != nil {
			return err
		}
	} else if _, err := b.deps.Tasks.UpdateHandoverBody(id, body, b.deps.Now().UnixMilli()); err != nil {
		return err
	}
	after := body
	if strings.TrimSpace(body) == "" {
		after = ""
	}
	b.recordHandover(*row, row.Body, after)
	b.mirrorTask(row.TaskID, userEdit(false, id))
	b.notifyBoardWith(taskChanged(row.TaskID))
	return nil
}

func (b *TaskBoard) Handovers(_ context.Context, taskID string) ([]adewire.Handover, error) {
	if _, err := b.deps.Tasks.GetTask(taskID); err != nil {
		return nil, err
	}
	rows, err := b.deps.Tasks.Handovers(taskID)
	if err != nil {
		return nil, err
	}
	var label func(string) string
	if slices.ContainsFunc(rows, func(h model.AdeHandover) bool { return h.TargetBranchID != "" }) {
		if tc, err := b.loadTaskCtx(taskID); err == nil {
			label = b.branchLabeler(tc.branches)
		}
	}
	return toWireHandovers(rows, label), nil
}

// toWireHandover converts a row; label names a draft's target branch (nil when none can have one).
func toWireHandover(h model.AdeHandover, label func(branchID string) string) adewire.Handover {
	w := adewire.Handover{
		ID: h.ID, TaskID: h.TaskID, FromStepID: h.FromStepID, FromStepName: h.FromStepName, ToStepID: h.ToStepID,
		ToStepName: h.ToStepName, FromTaskID: h.FromTaskID, FromTaskTitle: h.FromTaskTitle, Body: h.Body, Source: h.Source, State: h.State, Finished: h.Finished,
		Dismissed: h.Dismissed, Edited: h.Edited, SessionID: h.SessionID, CreatedAt: h.CreatedAt, UpdatedAt: h.UpdatedAt,
	}
	if h.TargetBranchID != "" {
		w.TargetBranchID = h.TargetBranchID
		if label != nil {
			w.TargetLabel = label(h.TargetBranchID)
		}
	}
	return w
}

func toWireHandovers(rows []model.AdeHandover, label func(branchID string) string) []adewire.Handover {
	out := make([]adewire.Handover, len(rows))
	for i, h := range rows {
		out[i] = toWireHandover(h, label)
	}
	return out
}

// branchLabeler labels a run branch "<repo> · <branch>" from the task rows.
func (b *TaskBoard) branchLabeler(rows []model.AdeTaskBranch) func(branchID string) string {
	return func(id string) string {
		for _, sb := range rows {
			if sb.ID == id {
				return b.repoNickOf(sb.CodeRepoID) + " · " + sb.Name
			}
		}
		return ""
	}
}

func (b *TaskBoard) applyHandovers(t *adewire.Task, bh repos.BoardHandover, branches []model.AdeTaskBranch) {
	label := b.branchLabeler(branches)
	t.HandoverDrafts = toWireHandovers(bh.Drafts, label)
	t.Notes = joinNotes(bh.Notes)
}
