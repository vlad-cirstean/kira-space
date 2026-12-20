package ade

import (
	"fmt"
	"log/slog"
	"strings"
	"unicode/utf8"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// checkWaitingText trims a waiting line and refuses text over the limit (the error gives the limit,
// the length and the text) or on several lines. "" clears the wait.
func checkWaitingText(waitingOn string) (string, error) {
	waitingOn = strings.TrimSpace(waitingOn)
	if n := utf8.RuneCountInString(waitingOn); n > model.AdeWaitingOnMax {
		return "", fmt.Errorf("waitingOn is %d characters, at most %d: %q", n, model.AdeWaitingOnMax, waitingOn)
	}
	if strings.ContainsAny(waitingOn, "\r\n") {
		return "", fmt.Errorf("waitingOn is one line")
	}
	return waitingOn, nil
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

// applyStepLine sets each task's current step and its newest waiting line.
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
	waits, err := b.deps.Tasks.LatestWaits(taskIDs)
	if err != nil {
		slog.Warn("ade board: task waits", "scope", "ade", "err", err)
	}
	for i := range tasks {
		tasks[i].Step, tasks[i].WaitingOn = steps[tasks[i].ID], waits[tasks[i].ID].WaitingOn
	}
}

// sessionWaits sets each session's own waiting line from its newest step-actor event.
func (b *TaskBoard) sessionWaits(out []adewire.Session) {
	ids := make([]string, len(out))
	for i, s := range out {
		ids[i] = s.ID
	}
	latest, err := b.deps.Tasks.LatestSessionWaits(ids)
	if err != nil {
		slog.Warn("ade: session waits", "scope", "ade", "err", err)
		return
	}
	for i := range out {
		if w, ok := latest[out[i].ID]; ok {
			out[i].WaitingOn = w.WaitingOn
		}
	}
}

// setWaitingByHand appends the user's waiting line; "" clears it.
func (b *TaskBoard) setWaitingByHand(taskID, waitingOn string) error {
	waitingOn, err := checkWaitingText(waitingOn)
	if err != nil {
		return invalid("%s", err.Error())
	}
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	return b.appendEvent(taskID, model.AdeEventWaitingSet, eventActor{role: model.AdeActorUser}, eventData{WaitingOn: waitingOn})
}

// setDone sets or clears the done flag; a child going done tells its parent. The task mutex is
// held.
func (b *TaskBoard) setDone(taskID string, done bool) error {
	changed, err := b.deps.Tasks.SetDone(taskID, done)
	if err != nil {
		return err
	}
	if changed {
		b.notifyBoardWith(taskChanged(taskID))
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
