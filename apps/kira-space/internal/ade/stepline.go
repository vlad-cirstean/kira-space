package ade

import (
	"fmt"
	"log/slog"
	"strings"
	"unicode/utf8"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
)

// checkStatusText is the one check for the agent's and the owner's status: it trims, and refuses
// text over the limit (the error gives the length, the limit and the text) or on several lines. ""
// clears the status.
func checkStatusText(text string) (string, error) {
	text = strings.TrimSpace(text)
	if strings.ContainsAny(text, "\r\n") {
		return "", fmt.Errorf("text is one line")
	}
	if n := utf8.RuneCountInString(text); n > agentmcp.MaxStatusRunes {
		return "", fmt.Errorf("text is %d characters, at most %d: %q", n, agentmcp.MaxStatusRunes, text)
	}
	return text, nil
}

// currentStepKinds are the only events that move a task's current step.
var currentStepKinds = []string{model.AdeEventStepEnter, model.AdeEventStepGoto, model.AdeEventStepFinish, adewire.EventDivergence}

// currentSteps is each task's current step name with one grouped query; a task with none is absent.
func (b *TaskBoard) currentSteps(taskIDs []string) (map[string]string, error) {
	events, err := b.deps.Tasks.EventsOf(taskIDs, currentStepKinds)
	if err != nil {
		return nil, err
	}
	out := make(map[string]string, len(taskIDs))
	for _, id := range taskIDs {
		if cur := deriveTimeline(events[id]).current; cur != "" {
			out[id] = cur
		}
	}
	return out, nil
}

// applyStepLine sets each task's current step and status.
func (b *TaskBoard) applyStepLine(tasks []adewire.Task) {
	if len(tasks) == 0 {
		return
	}
	taskIDs := make([]string, len(tasks))
	for i, t := range tasks {
		taskIDs[i] = t.ID
	}
	steps, err := b.currentSteps(taskIDs)
	if err != nil {
		slog.Warn("ade board: task steps", "scope", "ade", "err", err)
	}
	statuses, err := b.deps.Tasks.LatestStatuses(taskIDs)
	if err != nil {
		slog.Warn("ade board: task statuses", "scope", "ade", "err", err)
	}
	for i := range tasks {
		tasks[i].Step, tasks[i].Status = steps[tasks[i].ID], statuses[tasks[i].ID]
	}
}

// setStatusByHand appends the user's status; "" clears it.
func (b *TaskBoard) setStatusByHand(taskID, text string) error {
	text, err := checkStatusText(text)
	if err != nil {
		return invalid("%s", err.Error())
	}
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	return b.appendEvent(taskID, model.AdeEventStatusSet, eventActor{role: model.AdeActorUser}, eventData{Text: text})
}

// setDone sets or clears the done flag; a child going done tells its parent and wakes the parent's
// orchestrator. The task mutex is held.
func (b *TaskBoard) setDone(taskID string, done bool) error {
	var note *model.AdeTaskEvent
	if done {
		var err error
		if note, err = b.childFinished(taskID); err != nil {
			return err
		}
	}
	changed, err := b.deps.Tasks.SetDone(taskID, done, note)
	if err != nil {
		return err
	}
	if !changed {
		return nil
	}
	b.notifyBoardWith(taskChanged(taskID))
	if note != nil {
		b.notifyBoardWith(taskChanged(note.TaskID))
		b.wakeTask(note.TaskID, mailOrchestrator)
	}
	return nil
}

// setDoneByHand is the user's Mark done and Reopen.
func (b *TaskBoard) setDoneByHand(taskID string, done bool) error {
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	return b.setDone(taskID, done)
}
