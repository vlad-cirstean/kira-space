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
	v := llmprompts.ReminderVars{Folder: dir, Steps: b.stepsBlock(rec.TaskID)}
	if orchestratorSession(*rec) && b.deps.Workflows != nil {
		v.Orchestrator, v.Playbooks = true, b.deps.Workflows.Dir
	}
	return llmprompts.SpaceCompactReminder.Text(b.prompts(), v)
}

// OnStop is Tracker.OnStop's target. A step session that stops with its step open gets the gate
// text; once its step is closed, the stop forwards the step's finish to the orchestrator. The
// orchestrator gets the sync reminder when Kira's state shows work it has not recorded. "" lets
// the stop through; sessions of a task with no step list are never gated.
func (b *TaskBoard) OnStop(recordID string) string {
	rec, err := b.deps.Sessions.Get(recordID)
	if err != nil || rec == nil || rec.Mode != model.AdeSessionModeTUI || rec.TaskID == "" {
		return ""
	}
	v, err := b.timelineOf(rec.TaskID)
	if err != nil || !v.inUse() {
		return ""
	}
	if orchestratorSession(*rec) {
		return b.syncText(rec.TaskID, v)
	}
	own := b.ownStep(agentmcp.SpaceCall{TaskID: rec.TaskID, SessionID: rec.ID, Role: agentmcp.RoleStep}, v)
	if own == "" {
		return ""
	}
	if v.current == own {
		return b.gateText(*rec, v, own)
	}
	b.forwardFinish(rec.TaskID, rec.ID, own)
	return ""
}

// syncText reminds the orchestrator of a delivered finish nobody decided and of a status older
// than the current step. "" when neither holds or the task is done. Each clears with one state
// call.
func (b *TaskBoard) syncText(taskID string, v timelineView) string {
	vars := llmprompts.StopSyncVars{Undecided: v.undecided()}
	if v.current != "" && v.statusAt < v.currentAt {
		vars.Step = v.current
	}
	if len(vars.Undecided) == 0 && vars.Step == "" {
		return ""
	}
	if t, err := b.deps.Tasks.GetTask(taskID); err != nil || t.DoneAt != nil {
		return ""
	}
	return llmprompts.AdeStopSync.Text(b.prompts(), vars)
}

// gateText is the reminder of an open step: its goal, its playbook phase and open substeps, and
// where its handover goes.
func (b *TaskBoard) gateText(rec model.AdeSession, v timelineView, own string) string {
	vars := llmprompts.StopGateVars{Step: own, Steps: FormatStep(v.steps, own), Draft: draftRel(own)}
	for _, s := range v.steps {
		if s.Name == own {
			vars.Goal = s.Goal
		}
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
	if drafts, err := b.deps.Tasks.StepDrafts(taskID, stepName); err == nil {
		vars.Handover = draftText(drafts)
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
