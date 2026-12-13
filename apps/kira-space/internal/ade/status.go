package ade

import (
	"fmt"
	"log/slog"
	"strings"
	"unicode/utf8"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// checkStatusText trims a status and its waiting line and refuses text over the limits or on
// several lines.
func checkStatusText(status, waitingOn string) (string, string, error) {
	status, waitingOn = strings.TrimSpace(status), strings.TrimSpace(waitingOn)
	if n := utf8.RuneCountInString(status); n < 1 || n > model.AdeStatusMax {
		return "", "", fmt.Errorf("status needs 1 to %d characters", model.AdeStatusMax)
	}
	if n := utf8.RuneCountInString(waitingOn); n > model.AdeWaitingOnMax {
		return "", "", fmt.Errorf("waitingOn has at most %d characters", model.AdeWaitingOnMax)
	}
	if strings.ContainsAny(status+waitingOn, "\r\n") {
		return "", "", fmt.Errorf("status and waitingOn are one line")
	}
	return status, waitingOn, nil
}

// applyStatus sets each task's status text and waiting line from its newest status event.
func (b *TaskBoard) applyStatus(tasks []adewire.Task) {
	if len(tasks) == 0 {
		return
	}
	taskIDs := make([]string, len(tasks))
	for i, t := range tasks {
		taskIDs[i] = t.ID
	}
	latest, err := b.deps.Tasks.LatestStatuses(taskIDs)
	if err != nil {
		slog.Warn("ade board: task statuses", "scope", "ade", "err", err)
		return
	}
	for i := range tasks {
		st := latest[tasks[i].ID]
		tasks[i].Status, tasks[i].WaitingOn = st.Status, st.WaitingOn
	}
}

// setStatusByHand appends the user's status event; a nil status keeps the newest status text.
func (b *TaskBoard) setStatusByHand(taskID string, status, waitingOn *string) error {
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	text := ""
	if status != nil {
		text = *status
	} else {
		latest, err := b.deps.Tasks.LatestStatuses([]string{taskID})
		if err != nil {
			return err
		}
		text = latest[taskID].Status
	}
	wait := ""
	if waitingOn != nil {
		wait = *waitingOn
	}
	text, wait, err := checkStatusText(text, wait)
	if err != nil {
		return invalid("%s", err.Error())
	}
	return b.appendEvent(taskID, adewire.EventStatusSet, eventActor{role: model.AdeActorUser}, eventData{Status: text, WaitingOn: wait})
}

// statusTexts is each task's status text for files and prompts; a task with no status event is new.
func (b *TaskBoard) statusTexts(taskIDs []string) (map[string]string, error) {
	latest, err := b.deps.Tasks.LatestStatuses(taskIDs)
	if err != nil {
		return nil, err
	}
	out := make(map[string]string, len(taskIDs))
	for _, id := range taskIDs {
		out[id] = cmpNonEmpty(latest[id].Status, "new")
	}
	return out, nil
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
