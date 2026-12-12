package ade

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/prompts"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// A handover is the text one stage leaves for the next: a draft that a stage move turns into a
// handed row.

const maxHandoverBytes = agentmcp.MaxHandoverBytes

const maxNoteBytes = 1 << 20

func noteTooLong() error {
	return invalid("%s", i18n.T("backend.space.ade.notesTooLong.body", nil))
}

func handoverTooLong() error {
	return invalid("%s", i18n.T("backend.space.ade.handoverTooLong.body", nil))
}

func stepName(tc *taskCtx, id string) string {
	if tc.wf == nil {
		return ""
	}
	for _, st := range tc.wf.Steps {
		if st.ID == id {
			return cmpNonEmpty(st.Name, st.ID)
		}
	}
	return ""
}

func handoverPromptID(taskID string) string { return prompts.ID(prompts.KindHandover, taskID) }

func (b *TaskBoard) openHandoverPrompt(tc *taskCtx) {
	if b.deps.PromptSink == nil {
		return
	}
	b.deps.PromptSink.Open(prompts.Prompt{
		ID: handoverPromptID(tc.task.ID), Kind: prompts.KindHandover, Ref: tc.task.ID,
		Title: i18n.T("backend.prompt.handover.title", map[string]string{"task": taskTitle(tc.task, tc.branches)}),
	})
}

func (b *TaskBoard) closeHandoverPrompt(taskID string) {
	if b.deps.PromptSink != nil {
		b.deps.PromptSink.Close(handoverPromptID(taskID))
	}
}

// ErrHandoverChanged refuses an edit begun on an older copy of the row.
var ErrHandoverChanged = errors.New("ade: handover changed since the edit began")

// ErrHandoverReadOnly refuses an edit of a row that copies another task's text.
var ErrHandoverReadOnly = errors.New("ade: handover is a copy of a child task's text")

func (b *TaskBoard) handoffFor(tc *taskCtx, from, to string, notes *string) *model.AdeHandoff {
	return &model.AdeHandoff{
		ID: ids.NewID(), FromStepID: from, FromStepName: stepName(tc, from), ToStepID: to, ToStepName: stepName(tc, to),
		Notes: notes, Source: model.AdeHandoverSourceUser, DraftLabels: tc.draftLabels(), Now: b.deps.Now().UnixMilli(),
	}
}

func checkNotes(notes *string) error {
	if notes != nil && len(*notes) > maxHandoverBytes {
		return handoverTooLong()
	}
	return nil
}

// recordRunHandoverLocked stores a finished step's summaries as a handed `run` row where the route
// path now ends; task mutex held.
func (b *TaskBoard) recordRunHandoverLocked(run model.AdeRun) {
	if run.Purpose != "" || run.State != model.AdeRunDone {
		return
	}
	tc, err := b.loadTaskCtx(run.TaskID)
	if err != nil || !tc.active() {
		return
	}
	plan, err := b.plan(tc)
	if err != nil {
		return
	}
	idx, entry := stepIndex(plan, run.StepID), tc.entryIndex(plan)
	if idx < 0 || entry < 0 || plan[idx].Def.manual() || plan[idx].state() != model.AdeRunDone {
		return
	}
	if path, _ := walkPath(plan, entry); !containsInt(path, idx) {
		return
	}
	to := entryDone
	if cur := currentStep(plan, entry); cur >= 0 {
		to = plan[cur].Def.ID
	}
	if to == run.StepID {
		return
	}
	drafts, err := b.deps.Tasks.StepDrafts(run.TaskID, run.StepID)
	if err != nil {
		slog.Warn("ade: read handover draft", "scope", "ade", "task", run.TaskID, "err", err)
		return
	}
	h := b.handoffFor(tc, run.StepID, to, nil)
	body, author := b.runSummaries(tc, plan[idx]), run.SessionID
	if text := draftsText(tc, drafts); text != "" {
		body = text // run summaries are the drafts' text
		author = cmpNonEmpty(newestDraftSession(drafts), author)
	}
	if body != "" {
		h.Notes, h.Source, h.SessionID = &body, model.AdeHandoverSourceRun, author
	} else if len(drafts) == 0 {
		if to == entryDone {
			if err := b.deps.Tasks.MirrorFinish(run.TaskID, stepName(tc, run.StepID), h.Now); err != nil {
				slog.Warn("ade: mirror finish", "scope", "ade", "task", run.TaskID, "err", err)
			}
			b.notifyBoardWith(finishChanged(tc.task, to))
		}
		return
	}
	if err := b.deps.Tasks.RecordRunHandover(run.TaskID, *h); err != nil {
		slog.Warn("ade: record run handover", "scope", "ade", "task", run.TaskID, "err", err)
		return
	}
	b.closeHandoverPrompt(run.TaskID)
	b.mirrorTask(run.TaskID, mirrorOpts{})
	b.notifyBoardWith(finishChanged(tc.task, to))
}

// draftsText joins a stage's non-empty drafts; "" when none has text.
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

// newestDraftSession is the session of the most recently written draft that has one.
func newestDraftSession(drafts []model.AdeHandover) string {
	var at int64 = -1
	session := ""
	for _, d := range drafts {
		if d.SessionID != "" && strings.TrimSpace(d.Body) != "" && d.UpdatedAt > at {
			at, session = d.UpdatedAt, d.SessionID
		}
	}
	return session
}

func finishChanged(t model.AdeTask, to string) adewire.BoardChangedEvent {
	if to == entryDone && t.ParentID != "" {
		return taskChanged(t.ID, t.ParentID)
	}
	return taskChanged(t.ID)
}

func containsInt(s []int, v int) bool {
	for _, x := range s {
		if x == v {
			return true
		}
	}
	return false
}

// runSummaries joins a step's latest run summaries: bare text for one branch, else one "- <repo> ·
// <branch>: <summary>" line each.
func (b *TaskBoard) runSummaries(tc *taskCtx, v stepView) string {
	var lines []string
	for _, id := range v.Targets {
		sum := strings.TrimSpace(v.Runs[id].Summary)
		if sum == "" {
			continue
		}
		if len(v.Targets) == 1 {
			return sum
		}
		sb, _ := tc.branch(id)
		lines = append(lines, fmt.Sprintf("- %s · %s: %s", tc.nick[sb.CodeRepoID], sb.Name, sum))
	}
	return strings.Join(lines, "\n")
}

type handoverText struct{ Body, From string }

func (b *TaskBoard) handoverFor(tc *taskCtx, stepID string) handoverText {
	h := b.handoverInto(tc.task.ID, stepID)
	if h == nil {
		return handoverText{}
	}
	body := h.Body
	if block := b.stepsBlock(tc.task.ID); block != "" {
		body += "\n\nSteps:\n" + block
	}
	return handoverText{Body: body, From: cmpNonEmpty(h.FromStepName, h.FromStepID)}
}

// handoverInto is the handover the task's latest stage move left for stepID; one rule for server
// prompts and the client preview.
func (b *TaskBoard) handoverInto(taskID, stepID string) *model.AdeHandover {
	h, err := b.deps.Tasks.LatestHandover(taskID)
	if err != nil {
		slog.Warn("ade: read handover", "scope", "ade", "task", taskID, "err", err)
		return nil
	}
	if h == nil || h.ToStepID != stepID {
		return nil
	}
	return h
}

// DismissHandover hides the "move to next stage" prompt of the current stage; the draft stays.
func (b *TaskBoard) DismissHandover(_ context.Context, taskID string) error {
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		return err
	}
	if _, err := b.deps.Tasks.DismissHandoverDraft(taskID, b.currentStepID(tc)); err != nil {
		return err
	}
	b.closeHandoverPrompt(taskID)
	b.mirrorTask(taskID, userEdit(false))
	b.notifyBoardWith(taskChanged(taskID))
	return nil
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
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		return adewire.Handover{}, err
	}
	cur := b.currentStepID(tc)
	now := b.deps.Now().UnixMilli()
	n, err := b.deps.Tasks.AddNote(model.AdeHandover{
		ID: ids.NewID(), TaskID: taskID, FromStepID: cur, FromStepName: stepName(tc, cur), Body: body, CreatedAt: now,
	})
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

// UpdateHandover replaces a row's body; an empty body deletes the row, and a draft's deletion
// closes its prompt.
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
		if row.State == model.AdeHandoverDraft {
			b.closeHandoverPrompt(row.TaskID)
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

// reopenHandoverPrompts raises the prompt again for every finished, undismissed draft of a live
// stage; prompts do not survive a restart.
func (b *TaskBoard) reopenHandoverPrompts() {
	drafts, err := b.deps.Tasks.FinishedDrafts()
	if err != nil {
		slog.Warn("ade: list finished handovers", "scope", "ade", "err", err)
		return
	}
	for _, d := range drafts {
		func() {
			mu := b.taskMu(d.TaskID)
			mu.Lock()
			defer mu.Unlock()
			tc, err := b.loadTaskCtx(d.TaskID)
			if err != nil || d.FromStepID == "" || b.currentStepID(tc) != d.FromStepID {
				return
			}
			b.openHandoverPrompt(tc)
		}()
	}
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
	if bh.In != nil {
		w := toWireHandover(*bh.In, label)
		t.HandoverIn = &w
	}
	t.HandoverDrafts = toWireHandovers(bh.Drafts, label)
	t.Notes = joinNotes(bh.Notes)
}
