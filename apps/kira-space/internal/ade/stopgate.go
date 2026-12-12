package ade

import (
	"log/slog"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// stopgate.go: the text a session's hooks answer with, the Tracker's OnStop and OnCompact targets.

// OnCompact is Tracker.OnCompact's target: the task folder and the live steps, for any session of
// a task that has a folder. "" for a session with none.
func (b *TaskBoard) OnCompact(recordID string) string {
	rec, err := b.deps.Sessions.Get(recordID)
	if err != nil || rec == nil || rec.TaskID == "" {
		return ""
	}
	dir, err := b.filesDir(rec.TaskID)
	if err != nil || dir == "" {
		return ""
	}
	return llmprompts.SpaceCompactReminder.Text(b.prompts(), llmprompts.ReminderVars{Folder: dir, Steps: b.stepsBlock(rec.TaskID)})
}

// OnStop is Tracker.OnStop's target. A step session that stops with its step open gets the gate
// text; once its step is closed, the stop forwards the step's finish to the orchestrator. "" lets
// the stop through. The orchestrator and sessions of a task with no step list are never gated.
func (b *TaskBoard) OnStop(recordID string) string {
	rec, err := b.deps.Sessions.Get(recordID)
	if err != nil || rec == nil || rec.Mode != model.AdeSessionModeTUI || rec.Purpose != "" || (rec.StepID == "" && rec.Name == "") || rec.TaskID == "" {
		return ""
	}
	v, err := b.timelineOf(rec.TaskID)
	if err != nil || !v.inUse() {
		return ""
	}
	own := b.ownStep(agentmcp.SpaceCall{TaskID: rec.TaskID, SessionID: rec.ID, StepID: rec.StepID, Role: agentmcp.RoleStep}, v)
	if own == "" {
		return ""
	}
	if v.current == own {
		return b.gateText(*rec, v, own)
	}
	b.forwardFinish(rec.TaskID, rec.ID, own)
	return ""
}

// gateText is the reminder of an open step: its goal, its playbook phase and open substeps, and
// where its handover goes.
func (b *TaskBoard) gateText(rec model.AdeSession, v timelineView, own string) string {
	stepKey := cmpNonEmpty(rec.StepID, rec.Name)
	vars := llmprompts.StopGateVars{Step: own, Steps: FormatStep(v.steps, own), Draft: draftRel(stepKey, "")}
	for _, s := range v.steps {
		if s.Name == own {
			vars.Goal = s.Goal
		}
	}
	if tc, err := b.loadTaskCtx(rec.TaskID); err == nil {
		vars.Draft = draftRel(stepKey, tc.draftTargetOf(rec.StepID, rec.BranchID).Slug)
	}
	if pb, ok := b.pickedPlaybook(v.picked); ok {
		if ph, ok := pb.Phase(own); ok {
			vars.Phase, vars.DoneWhen = ph.Intro, ph.DoneWhen
		}
	}
	return llmprompts.AdeStopGate.Text(b.prompts(), vars)
}

// pickedPlaybook is the playbook the workflow.pick value names.
func (b *TaskBoard) pickedPlaybook(pick string) (adewire.Playbook, bool) {
	if pick == "" || b.deps.Workflows == nil {
		return adewire.Playbook{}, false
	}
	return b.deps.Workflows.Playbooks().Resolve(pick)
}

// forwardFinish sends the latest step.finish of stepName by the session to the orchestrator as one
// message with its handover, at most once per finish.
func (b *TaskBoard) forwardFinish(taskID, sessionID, stepName string) {
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	v, err := b.timelineOf(taskID)
	if err != nil || !v.inUse() {
		return
	}
	var fin *adewire.TimelineEvent
	forwarded := map[string]bool{}
	for i := range v.events {
		ev := &v.events[i]
		switch {
		case ev.Kind == adewire.EventMessage && ev.FinishOf != "":
			forwarded[ev.FinishOf] = true
		case ev.Kind == adewire.EventStepFinish && ev.Decision == "" && ev.Actor.SessionID == sessionID && ev.Step == stepName:
			fin = ev
		}
	}
	if fin == nil || forwarded[fin.ID] {
		return
	}
	vars := llmprompts.StepFinishedVars{Step: stepName, Outcome: fin.Outcome, Reason: fin.Reason}
	if tc, err := b.loadTaskCtx(taskID); err == nil {
		if rec, err := b.deps.Sessions.Get(sessionID); err == nil && rec != nil && rec.StepID != "" {
			if drafts, err := b.deps.Tasks.StepDrafts(taskID, rec.StepID); err == nil {
				vars.Handover = draftsText(tc, drafts)
			}
		}
	}
	sessions, err := b.deps.Sessions.ListRunning(taskID)
	if err != nil {
		slog.Warn("ade: forward finish", "scope", "ade", "task", taskID, "err", err)
		return
	}
	a := eventActor{role: model.AdeActorStep, session: sessionID, name: stepName}
	if rec, err := b.deps.Sessions.Get(sessionID); err == nil && rec != nil {
		a.name = sessionName(*rec)
	}
	text := llmprompts.AdeStepFinished.Text(b.prompts(), vars)
	if _, err := b.postMessage(taskID, a, mailOrchestrator, eventData{Text: text, FinishOf: fin.ID}, mailTargets(sessions, mailOrchestrator)); err != nil {
		slog.Warn("ade: forward finish", "scope", "ade", "task", taskID, "err", err)
	}
}
