package ade

import (
	"context"
	"fmt"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/ids"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles"
)

// timelineactions.go: the state actions that write the timeline. Each takes the task mutex, records
// one event and answers with the canonical step list; none refuses a transition.

// recordStepEvent appends one step event and applies the default statuses.
func (b *TaskBoard) recordStepEvent(call agentmcp.SpaceCall, kind string, d eventData) (string, error) {
	mu := b.taskMu(call.TaskID)
	mu.Lock()
	defer mu.Unlock()
	if _, err := b.spaceCtx(call.TaskID); err != nil {
		return "", err
	}
	before, err := b.timelineOf(call.TaskID)
	if err != nil {
		return "", err
	}
	if kind == adewire.EventStepGoto {
		d.From = before.current
	}
	a := b.actorOf(call)
	if err := b.appendEvent(call.TaskID, kind, a, d); err != nil {
		return "", err
	}
	after, err := b.timelineOf(call.TaskID)
	if err != nil {
		return "", err
	}
	if a.role == model.AdeActorOrchestrator && !after.orchStatus {
		switch {
		case kind == adewire.EventStepEnter && before.enters == 0:
			err = b.defaultStatus(call.TaskID, func(d model.AdeStatusDefaults) string { return d.Step })
		case kind == adewire.EventStepFinish && after.inUse() && after.current == "" && !after.pending():
			err = b.defaultStatus(call.TaskID, func(d model.AdeStatusDefaults) string { return d.Finished })
		}
		if err != nil {
			return "", err
		}
	}
	return stepsReply(after), nil
}

func stepsReply(v timelineView) string {
	if len(v.steps) == 0 {
		return ""
	}
	return FormatSteps(v.steps)
}

// defaultStatus moves the task to a default status and logs it as Kira's; the task mutex is held.
func (b *TaskBoard) defaultStatus(taskID string, pick func(model.AdeStatusDefaults) string) error {
	cfg, err := b.loadStatusConfig()
	if err != nil {
		return err
	}
	target := pick(cfg.defaults)
	if target == "" || !slices.ContainsFunc(cfg.set, func(s model.AdeTaskStatus) bool { return s.ID == target }) {
		return nil
	}
	tc, err := b.loadTaskCtx(taskID)
	if err != nil || tc.task.StatusID == target {
		return err
	}
	if err := b.deps.Tasks.SetAutoStatus(taskID, target, tc.task.StatusStep); err != nil {
		return err
	}
	return b.appendEvent(taskID, adewire.EventStatusSet, kiraActor, eventData{Status: target, Reason: "default"})
}

// SetSteps implements agentmcp.SpaceTools.
func (b *TaskBoard) SetSteps(_ context.Context, call agentmcp.SpaceCall, steps []agentmcp.StepEntry) (string, error) {
	list := make([]adewire.StepListEntry, len(steps))
	for i, s := range steps {
		list[i] = adewire.StepListEntry{Name: s.Name, Goal: s.Goal, OnFail: s.OnFail}
	}
	return b.recordStepEvent(call, adewire.EventStepsSet, eventData{Steps: list})
}

// EnterStep implements agentmcp.SpaceTools.
func (b *TaskBoard) EnterStep(_ context.Context, call agentmcp.SpaceCall, name string) (string, error) {
	return b.recordStepEvent(call, adewire.EventStepEnter, eventData{Step: name})
}

// GotoStep implements agentmcp.SpaceTools.
func (b *TaskBoard) GotoStep(_ context.Context, call agentmcp.SpaceCall, to, reason string) (string, error) {
	return b.recordStepEvent(call, adewire.EventStepGoto, eventData{To: to, Reason: reason})
}

// PickWorkflow implements agentmcp.SpaceTools: the name is recorded as given.
func (b *TaskBoard) PickWorkflow(_ context.Context, call agentmcp.SpaceCall, workflow, reason string) error {
	mu := b.taskMu(call.TaskID)
	mu.Lock()
	defer mu.Unlock()
	if _, err := b.spaceCtx(call.TaskID); err != nil {
		return err
	}
	return b.appendEvent(call.TaskID, adewire.EventWorkflowPick, b.actorOf(call), eventData{Workflow: workflow, Reason: reason})
}

// resolveStatus matches ref to a status by id, else by exact name ignoring case.
func resolveStatus(set []model.AdeTaskStatus, ref string) (model.AdeTaskStatus, error) {
	if i := slices.IndexFunc(set, func(s model.AdeTaskStatus) bool { return s.ID == ref }); i >= 0 {
		return set[i], nil
	}
	var named []model.AdeTaskStatus
	for _, s := range set {
		if strings.EqualFold(s.Name, ref) {
			named = append(named, s)
		}
	}
	if len(named) == 1 {
		return named[0], nil
	}
	valid := make([]string, len(set))
	for i, s := range set {
		valid[i] = fmt.Sprintf("%s (%s)", s.ID, s.Name)
	}
	why := "unknown status"
	if len(named) > 1 {
		why = "ambiguous status"
	}
	return model.AdeTaskStatus{}, agentmcp.ToolError(fmt.Sprintf("%s %q. Valid: %s. Use an id.", why, ref, strings.Join(valid, ", ")))
}

// SetStatus implements agentmcp.SpaceTools.
func (b *TaskBoard) SetStatus(_ context.Context, call agentmcp.SpaceCall, status, reason string) (agentmcp.StatusResult, error) {
	mu := b.taskMu(call.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.spaceCtx(call.TaskID)
	if err != nil {
		return agentmcp.StatusResult{}, err
	}
	cfg, err := b.loadStatusConfig()
	if err != nil {
		return agentmcp.StatusResult{}, err
	}
	st, err := resolveStatus(cfg.set, strings.TrimSpace(status))
	if err != nil {
		return agentmcp.StatusResult{}, err
	}
	if err := b.deps.Tasks.SetAutoStatus(call.TaskID, st.ID, tc.task.StatusStep); err != nil {
		return agentmcp.StatusResult{}, err
	}
	if err := b.appendEvent(call.TaskID, adewire.EventStatusSet, b.actorOf(call), eventData{Status: st.ID, Reason: reason}); err != nil {
		return agentmcp.StatusResult{}, err
	}
	return agentmcp.StatusResult{ID: st.ID, Name: st.Name}, nil
}

// RecordNote implements agentmcp.SpaceTools: the note is a task file written as the caller, the
// same row an agent's own notes/ file becomes.
func (b *TaskBoard) RecordNote(ctx context.Context, call agentmcp.SpaceCall, text string) error {
	mu := b.taskMu(call.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.spaceCtx(call.TaskID)
	if err != nil {
		return err
	}
	if b.files == nil {
		return agentmcp.ToolError("Task files are not available.")
	}
	s := submitSession(call)
	cur := b.currentStepID(tc)
	now := b.deps.Now().UnixMilli()
	n := model.AdeHandover{ID: ids.NewID(), TaskID: call.TaskID, Body: text, CreatedAt: now, UpdatedAt: now, SessionID: s.key,
		Source: model.AdeHandoverSourceAgent, State: model.AdeHandoverNote, FromStepID: cur, FromStepName: stepName(tc, cur)}
	n.RelPath = noteRel(n)
	err = b.files.svc.Write(ctx, call.TaskID, n.RelPath, []byte(text), string(s.role), func(tx taskfiles.Tx) error {
		return b.files.cache.InsertHandover(tx.Querier(), n)
	})
	if err != nil {
		return err
	}
	b.notifyBoardWith(taskChanged(call.TaskID))
	return nil
}

// FinishStep implements agentmcp.SpaceTools: it records the finish; an unnamed session finish on
// a task without a step list runs the old engine's stage finish first.
func (b *TaskBoard) FinishStep(ctx context.Context, call agentmcp.SpaceCall, a agentmcp.FinishStepArgs) (string, error) {
	var note string
	if !a.Run && a.Outcome == model.AdeOutcomeDone && a.Name == "" {
		if v, err := b.timelineOf(call.TaskID); err == nil && !v.inUse() {
			if note, err = b.FinishSession(ctx, call); err != nil {
				return "", err
			}
		}
	}
	name, err := b.finishName(call, a.Name)
	if err != nil {
		return "", err
	}
	block, err := b.recordStepEvent(call, adewire.EventStepFinish, eventData{Step: name, Outcome: a.Outcome, Reason: a.Reason})
	if err != nil {
		return "", err
	}
	return strings.TrimSpace(note + "\n" + block), nil
}

// finishName is the step a finish names: the orchestrator's default is its current step, a step
// agent's is its own; another step agent's name is refused.
func (b *TaskBoard) finishName(call agentmcp.SpaceCall, name string) (string, error) {
	v, err := b.timelineOf(call.TaskID)
	if err != nil {
		return "", err
	}
	if call.Role == agentmcp.RoleOrchestrator {
		return cmpNonEmpty(name, v.current), nil
	}
	own := v.current
	if tc, err := b.loadTaskCtx(call.TaskID); err == nil {
		own = cmpNonEmpty(stepName(tc, cmpNonEmpty(call.StepID, b.currentStepID(tc))), own)
	}
	if name != "" && name != own && name != v.current {
		return "", agentmcp.ToolError(fmt.Sprintf("name must be your own step (%s).", own))
	}
	return cmpNonEmpty(name, own), nil
}
