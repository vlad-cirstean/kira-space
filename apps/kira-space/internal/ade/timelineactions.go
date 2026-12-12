package ade

import (
	"context"
	"fmt"
	"log/slog"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/llmprompts"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles"
)

// timelineactions.go: the state actions that write the timeline. Each takes the task mutex, records
// one event and answers with the canonical step list; none refuses a transition.

// recordStepEvent appends one step event and applies the default statuses; check, when set, runs
// against the timeline before the event and can refuse it.
func (b *TaskBoard) recordStepEvent(call agentmcp.SpaceCall, kind string, d eventData, check func(before timelineView) error) (string, error) {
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
	if check != nil {
		if err := check(before); err != nil {
			return "", err
		}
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

// SetSteps implements agentmcp.SpaceTools: the orchestrator replaces the step list, a step agent
// the substeps of its own step. Either list must keep every entry the list it replaces had.
func (b *TaskBoard) SetSteps(_ context.Context, call agentmcp.SpaceCall, steps []agentmcp.StepEntry) (string, error) {
	d := eventData{Steps: listEntries(steps)}
	if call.Role == agentmcp.RoleOrchestrator {
		return b.recordStepEvent(call, adewire.EventStepsSet, d, func(v timelineView) error {
			if err := keepsEntries("steps list", v.listed, steps); err != nil {
				return err
			}
			for _, e := range steps {
				if e.Steps == nil {
					continue
				}
				if err := keepsEntries("substeps list of "+e.Name, v.substepNames(e.Name), *e.Steps); err != nil {
					return err
				}
			}
			return nil
		})
	}
	v, err := b.timelineOf(call.TaskID)
	if err != nil {
		return "", err
	}
	own := b.ownStep(call, v)
	if own == "" {
		return "", agentmcp.ToolError("you have no step yet; ask the orchestrator with message.send.")
	}
	d.Step = own
	return b.recordStepEvent(call, adewire.EventStepsSet, d, func(v timelineView) error {
		return keepsEntries("substeps list of "+own, v.substepNames(own), steps)
	})
}

func listEntries(steps []agentmcp.StepEntry) []adewire.StepListEntry {
	out := make([]adewire.StepListEntry, len(steps))
	for i, s := range steps {
		out[i] = adewire.StepListEntry{Name: s.Name, Goal: s.Goal, OnFail: s.OnFail, State: s.State, Reason: s.Reason}
		if s.Steps != nil {
			sub := listEntries(*s.Steps)
			out[i].Steps = &sub
		}
	}
	return out
}

// keepsEntries is the list rule: a replacement names every entry the list had, nested lists too; a
// drop is the entry with state skipped and a reason, so it stays visible.
func keepsEntries(what string, had []string, steps []agentmcp.StepEntry) error {
	var missing []string
	for _, name := range had {
		if !slices.ContainsFunc(steps, func(e agentmcp.StepEntry) bool { return e.Name == name }) {
			missing = append(missing, name)
		}
	}
	if len(missing) > 0 {
		return agentmcp.ToolError(fmt.Sprintf("the new %s lacks %s. Send them again; to drop one, send it with state skipped and a reason.",
			what, strings.Join(missing, ", ")))
	}
	return nil
}

// EnterStep implements agentmcp.SpaceTools.
func (b *TaskBoard) EnterStep(_ context.Context, call agentmcp.SpaceCall, name string) (string, error) {
	return b.recordStepEvent(call, adewire.EventStepEnter, eventData{Step: name}, nil)
}

// GotoStep implements agentmcp.SpaceTools.
func (b *TaskBoard) GotoStep(_ context.Context, call agentmcp.SpaceCall, to, reason string) (string, error) {
	return b.recordStepEvent(call, adewire.EventStepGoto, eventData{To: to, Reason: reason}, nil)
}

// DecideStep implements agentmcp.SpaceTools: the orchestrator's answer to a finished step. Accept
// and skip close it, divergence closes it and keeps the reason on the rail, sendBack moves back
// into it and tells the session that finished it.
func (b *TaskBoard) DecideStep(_ context.Context, call agentmcp.SpaceCall, name, decision, reason string) (string, error) {
	fin := b.latestFinish(call.TaskID, name)
	d := eventData{Step: name, Reason: reason, Decision: decision, FinishOf: fin.ID}
	var kind string
	switch decision {
	case adewire.DecisionAccept:
		kind, d.Outcome = adewire.EventStepFinish, model.AdeOutcomeDone
	case adewire.DecisionSkip:
		kind, d.Outcome = adewire.EventStepFinish, model.AdeOutcomeSkipped
	case adewire.DecisionDivergence:
		kind = adewire.EventDivergence
	case adewire.DecisionSendBack:
		kind, d.Step, d.To = adewire.EventStepGoto, "", name
	default:
		return "", agentmcp.ToolError(fmt.Sprintf("decision %q is not accept, sendBack, skip or divergence.", decision))
	}
	block, err := b.recordStepEvent(call, kind, d, nil)
	if err != nil {
		return "", err
	}
	if decision == adewire.DecisionSendBack {
		b.tellSentBack(call, fin, name, reason)
	}
	return block, nil
}

// stepSession reports that the session record belongs to a step: a step TUI session reports with
// the orchestrator's grant, so the record, not the event's role, tells it from the orchestrator.
func (b *TaskBoard) stepSession(id string) bool {
	if id == "" {
		return false
	}
	rec, err := b.deps.Sessions.Get(id)
	return err == nil && rec != nil && rec.StepID != ""
}

// latestFinish is the newest step.finish of the step by a step session; zero when it has none.
func (b *TaskBoard) latestFinish(taskID, name string) adewire.TimelineEvent {
	v, err := b.timelineOf(taskID)
	if err != nil {
		return adewire.TimelineEvent{}
	}
	for i := len(v.events) - 1; i >= 0; i-- {
		if ev := v.events[i]; ev.Kind == adewire.EventStepFinish && ev.Step == name && ev.Decision == "" && b.stepSession(ev.Actor.SessionID) {
			return ev
		}
	}
	return adewire.TimelineEvent{}
}

// tellSentBack mails the reason to the session that finished the step, when it is still open.
func (b *TaskBoard) tellSentBack(call agentmcp.SpaceCall, fin adewire.TimelineEvent, name, reason string) {
	if fin.Actor.SessionID == "" {
		return
	}
	mu := b.taskMu(call.TaskID)
	mu.Lock()
	defer mu.Unlock()
	sessions, err := b.deps.Sessions.ListRunning(call.TaskID)
	if err != nil {
		return
	}
	var targets []model.AdeSession
	for _, rec := range sessions {
		if rec.ID == fin.Actor.SessionID {
			targets = append(targets, rec)
		}
	}
	if len(targets) == 0 {
		return
	}
	text := llmprompts.AdeStepSentBack.Text(b.prompts(), llmprompts.StepSentBackVars{Step: name, Reason: reason})
	if _, err := b.postMessage(call.TaskID, b.actorOf(call), sessionName(targets[0]), eventData{Text: text}, targets); err != nil {
		slog.Warn("ade: send back", "scope", "ade", "task", call.TaskID, "err", err)
	}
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
	block, err := b.recordStepEvent(call, adewire.EventStepFinish, eventData{Step: name, Outcome: a.Outcome, Reason: a.Reason}, nil)
	if err != nil {
		return "", err
	}
	// A TUI step session's finish forwards at its next stop, after it has written its handover.
	if call.Role != agentmcp.RoleOrchestrator && !b.tuiSession(call.SessionID) {
		b.forwardFinish(call.TaskID, call.SessionID, name)
	}
	return strings.TrimSpace(note + "\n" + block), nil
}

// tuiSession reports that the session record is a TUI session.
func (b *TaskBoard) tuiSession(id string) bool {
	rec, err := b.deps.Sessions.Get(id)
	return id != "" && err == nil && rec != nil && rec.Mode == model.AdeSessionModeTUI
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
	own := b.ownStep(call, v)
	if name != "" && name != own && name != v.current {
		return "", agentmcp.ToolError(fmt.Sprintf("name must be your own step (%s).", own))
	}
	return cmpNonEmpty(name, own), nil
}

// ownStep is the step a step agent works on: its run's or session's step by name, else the
// current one; "" when the task has none yet.
func (b *TaskBoard) ownStep(call agentmcp.SpaceCall, v timelineView) string {
	own := v.current
	if call.SessionID != "" {
		if rec, err := b.deps.Sessions.Get(call.SessionID); err == nil && rec != nil && rec.Name != "" {
			if named := railStepNamed(v, rec.Name); named != "" {
				return named
			}
		}
	}
	if tc, err := b.loadTaskCtx(call.TaskID); err == nil {
		own = cmpNonEmpty(stepName(tc, cmpNonEmpty(call.StepID, b.currentStepID(tc))), own)
	}
	return own
}

// railStepNamed is the rail step a spawned agent's name spells, "" for none: case folded, spaces as
// dashes.
func railStepNamed(v timelineView, name string) string {
	for _, s := range v.steps {
		if strings.EqualFold(strings.ReplaceAll(s.Name, " ", "-"), name) {
			return s.Name
		}
	}
	return ""
}
