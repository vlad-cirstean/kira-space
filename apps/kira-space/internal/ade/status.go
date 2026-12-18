package ade

import (
	"fmt"
	"log/slog"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
)

// boundStatus trims a status and its waiting line, joins lines and cuts both to their limits; notes
// names each cut. Only an empty status is refused: a blank badge would erase the task's status.
func boundStatus(status, waitingOn string) (string, string, []string, error) {
	oneLine := func(v string) string { return strings.Join(strings.Fields(v), " ") }
	status, waitingOn = oneLine(status), oneLine(waitingOn)
	if status == "" {
		return "", "", nil, fmt.Errorf("status needs text")
	}
	var notes []string
	status, cutS := agentmcp.Clip(status, model.AdeStatusMax)
	waitingOn, cutW := agentmcp.Clip(waitingOn, model.AdeWaitingOnMax)
	if cutS {
		notes = append(notes, fmt.Sprintf("note: status cut to %d characters.", model.AdeStatusMax))
	}
	if cutW {
		notes = append(notes, fmt.Sprintf("note: waitingOn cut to %d characters.", model.AdeWaitingOnMax))
	}
	return status, waitingOn, notes, nil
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
		if st.ByRole != "" {
			tasks[i].StatusBy = &adewire.TimelineActor{Role: st.ByRole, SessionID: st.BySession, Name: st.ByName}
		}
	}
}

// sessionStatuses sets each session's own status text from its newest step-actor status event.
func (b *TaskBoard) sessionStatuses(out []adewire.Session) {
	ids := make([]string, len(out))
	for i, s := range out {
		ids[i] = s.ID
	}
	latest, err := b.deps.Tasks.LatestSessionStatuses(ids)
	if err != nil {
		slog.Warn("ade: session statuses", "scope", "ade", "err", err)
		return
	}
	for i := range out {
		if st, ok := latest[out[i].ID]; ok {
			out[i].Status, out[i].WaitingOn = st.Status, st.WaitingOn
		}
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
	text, wait, _, err := boundStatus(text, wait)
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
